//! One file with the history, its images and the settings: a ZIP that Explorer can open too.
//!
//! An imported file is not trusted: it is read and checked in full, into the temp folder, before the
//! history is touched, and nothing in it chooses where a file is written.

use crate::types::{HistoryItem, ItemData, Settings};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const FORMAT: u32 = 1;
const MAX_JSON: u64 = 512 << 20;
const MAX_IMAGE: u64 = 256 << 20;
const MAX_TOTAL: u64 = 8 << 30;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

pub const NOT_A_BACKUP: &str = "This file is not a HafaClip backup";
pub const DAMAGED: &str = "The backup file is damaged; nothing was changed";
pub const NEWER: &str = "This backup is from a newer HafaClip; update first";

#[derive(Serialize, Deserialize)]
struct Manifest {
    app: String,
    format: u32,
    version: String,
}

/// A checked backup waiting for the user's choice. Its folder goes away with it.
pub struct Staged {
    pub dir: PathBuf,
    pub items: Vec<HistoryItem>,
    pub settings: serde_json::Value,
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Every image file name an item uses, its parts included.
pub fn image_names<'a>(item: &'a HistoryItem, out: &mut Vec<&'a str>) {
    match &item.data {
        ItemData::Image { image, .. } => out.push(image),
        ItemData::Group { parts, .. } => parts.iter().for_each(|p| image_names(p, out)),
        _ => {}
    }
}

pub fn is_plain_name(name: &str) -> bool {
    name.len() <= 100
        && name.ends_with(".png")
        && !name.starts_with('.')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// Writes the backup beside `dest` first, so a failure never leaves half a file or spoils an older one.
/// Returns how many items it holds; an item whose image is already gone from the disk is left out.
pub fn export(items: &[HistoryItem], settings: &Settings, images_dir: &Path, dest: &Path) -> io::Result<usize> {
    let mut names = HashSet::new();
    let items: Vec<&HistoryItem> = items
        .iter()
        .filter(|item| {
            let mut used = Vec::new();
            image_names(item, &mut used);
            let whole = used.iter().all(|n| images_dir.join(n).is_file());
            if whole {
                names.extend(used);
            }
            whole
        })
        .collect();

    let part = dest.with_extension(format!("{}.part", Uuid::new_v4()));
    let write = || -> io::Result<()> {
        let mut zip = ZipWriter::new(File::create(&part)?);
        let packed = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let manifest = Manifest {
            app: "HafaClip".into(),
            format: FORMAT,
            version: env!("CARGO_PKG_VERSION").into(),
        };
        zip.start_file("manifest.json", packed)?;
        zip.write_all(&serde_json::to_vec(&manifest)?)?;
        zip.start_file("settings.json", packed)?;
        zip.write_all(&serde_json::to_vec_pretty(settings)?)?;
        zip.start_file("items.json", packed)?;
        zip.write_all(&serde_json::to_vec(&items)?)?;
        for name in &names {
            zip.start_file(format!("images/{name}"), stored)?;
            io::copy(&mut File::open(images_dir.join(name))?, &mut zip)?;
        }
        zip.finish()?.sync_all()?;
        fs::rename(&part, dest)
    };
    write().inspect_err(|_| {
        let _ = fs::remove_file(&part);
    })?;
    Ok(items.len())
}

fn read_json<T: for<'de> Deserialize<'de>>(zip: &mut ZipArchive<File>, name: &str) -> Option<T> {
    let mut raw = Vec::new();
    zip.by_name(name).ok()?.take(MAX_JSON).read_to_end(&mut raw).ok()?;
    serde_json::from_slice(&raw).ok()
}

/// New ids, so nothing in the file can clash with the history, or be a date still to come.
fn renew(item: &mut HistoryItem, now_ms: i64) {
    item.id = Uuid::new_v4().to_string();
    item.created_at = item.created_at.min(now_ms);
    item.slot = item.slot.filter(|s| (1..=9).contains(s));
    if let ItemData::Group { parts, .. } = &mut item.data {
        parts.iter_mut().for_each(|p| renew(p, now_ms));
    }
}

/// Reads and checks a whole backup, unpacking its images into a new folder under `temp`.
pub fn open(file: &Path, temp: &Path, now_ms: i64) -> Result<Staged, &'static str> {
    let mut zip = File::open(file)
        .ok()
        .and_then(|f| ZipArchive::new(f).ok())
        .ok_or(NOT_A_BACKUP)?;
    let manifest: Manifest = read_json(&mut zip, "manifest.json").ok_or(NOT_A_BACKUP)?;
    if manifest.app != "HafaClip" {
        return Err(NOT_A_BACKUP);
    }
    if manifest.format > FORMAT {
        return Err(NEWER);
    }
    let items: Vec<HistoryItem> = read_json(&mut zip, "items.json").ok_or(DAMAGED)?;
    let settings: serde_json::Value = read_json(&mut zip, "settings.json").ok_or(DAMAGED)?;

    let dir = temp.join(format!("import-{}", Uuid::new_v4()));
    fs::create_dir_all(&dir).map_err(|_| DAMAGED)?;
    let mut staged = Staged { dir, items, settings }; // from here on, an early return cleans the folder

    let mut names = Vec::new();
    staged.items.iter().for_each(|i| image_names(i, &mut names));
    let mut total = 0;
    for name in names.into_iter().collect::<HashSet<_>>() {
        if !is_plain_name(name) {
            return Err(DAMAGED);
        }
        // Reading to the end is also what checks the file's CRC.
        let entry = zip.by_name(&format!("images/{name}")).map_err(|_| DAMAGED)?;
        let mut bytes = Vec::new();
        entry.take(MAX_IMAGE + 1).read_to_end(&mut bytes).map_err(|_| DAMAGED)?;
        total += bytes.len() as u64;
        if bytes.len() as u64 > MAX_IMAGE || total > MAX_TOTAL || !bytes.starts_with(PNG) {
            return Err(DAMAGED);
        }
        fs::write(staged.dir.join(name), bytes).map_err(|_| "Could not import the backup; nothing was changed")?;
    }
    staged.items.iter_mut().for_each(|i| renew(i, now_ms));
    Ok(staged)
}

/// Copies an item's images into the history under new names, noting each in `copied`.
pub fn adopt_images(item: &mut HistoryItem, from: &Path, images_dir: &Path, copied: &mut Vec<PathBuf>) -> io::Result<()> {
    match &mut item.data {
        ItemData::Image { image, .. } => {
            let name = format!("{}.png", Uuid::new_v4());
            let to = images_dir.join(&name);
            copied.push(to.clone());
            fs::copy(from.join(&*image), to)?;
            *image = name;
        }
        ItemData::Group { parts, .. } => {
            for part in parts {
                adopt_images(part, from, images_dir, copied)?;
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{HistoryStore, PruneRules};

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn dir() -> Dir {
        let d = std::env::temp_dir().join(format!("hafaclip-backup-{}", Uuid::new_v4()));
        fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
    fn text(t: &str, at: i64) -> HistoryItem {
        HistoryItem {
            id: Uuid::new_v4().to_string(),
            created_at: at,
            pinned: false,
            slot: None,
            app: None,
            tag: None,
            data: ItemData::Text { text: t.into(), html: None, rtf: None },
        }
    }
    fn image(store: &HistoryStore, hash: &str, at: i64) -> HistoryItem {
        let name = format!("{hash}.png");
        fs::write(store.images_dir().join(&name), [PNG, hash.as_bytes()].concat()).unwrap();
        HistoryItem {
            data: ItemData::Image { image: name, width: 1, height: 1, hash: hash.into(), ocr_text: Some("فاتورة".into()) },
            ..text("", at)
        }
    }
    fn texts(items: &[HistoryItem]) -> Vec<String> {
        items.iter().map(crate::history::signature_of).collect()
    }
    fn image_files(store: &HistoryStore) -> usize {
        fs::read_dir(store.images_dir()).unwrap().count()
    }
    fn files_exist(store: &HistoryStore) -> bool {
        store.get_items().iter().all(|i| {
            let mut n = Vec::new();
            image_names(i, &mut n);
            n.iter().all(|n| store.images_dir().join(n).is_file())
        })
    }
    fn sample(root: &Path) -> (HistoryStore, PathBuf) {
        let store = HistoryStore::open(root.join("a"));
        store.add(text("old", 1));
        store.add(HistoryItem { tag: Some("عمل".into()), pinned: true, slot: Some(2), ..text("مرحبا", 2) });
        let group = HistoryItem {
            data: ItemData::Group { parts: vec![text("part", 3), image(&store, "bb", 3)], name: Some("g".into()) },
            ..text("", 3)
        };
        store.add(group);
        store.add(image(&store, "aa", 4));
        let file = root.join("b.zip");
        assert_eq!(export(&store.get_items(), &Settings::default(), &store.images_dir(), &file).unwrap(), 4);
        (store, file)
    }

    #[test]
    fn a_backup_restores_everything_into_an_empty_history() {
        let d = dir();
        let (a, file) = sample(&d.0);
        let b = HistoryStore::open(d.0.join("other"));
        let staged = open(&file, &d.0, 100).unwrap();
        assert_eq!(staged.settings["shortcut"], "Control+Alt+E");
        assert_eq!(b.preview_import(&staged.items), (4, 0, 0));
        b.import(&staged, false).unwrap();
        assert_eq!(texts(&b.get_items()), texts(&a.get_items()));
        let hello = &b.get_items()[2];
        assert_eq!((hello.pinned, hello.slot, hello.tag.as_deref()), (true, Some(2), Some("عمل")));
        assert!(files_exist(&b) && image_files(&b) == 2);
        let staging = staged.dir.clone();
        drop(staged);
        assert!(!staging.exists());
        // Saved at once, not only in memory.
        assert_eq!(HistoryStore::open(d.0.join("other")).get_items().len(), 4);
    }

    #[test]
    fn merging_adds_only_what_is_new_and_keeps_what_is_there() {
        let d = dir();
        let (a, file) = sample(&d.0);
        a.import(&open(&file, &d.0, 100).unwrap(), false).unwrap();
        assert_eq!((a.get_items().len(), image_files(&a)), (4, 2)); // nothing twice, no stray images

        let b = HistoryStore::open(d.0.join("other"));
        b.add(HistoryItem { pinned: true, slot: Some(2), ..text("mine", 50) });
        b.add(text("old", 60));
        let staged = open(&file, &d.0, 100).unwrap();
        assert_eq!(b.preview_import(&staged.items), (3, 0, 0));
        b.import(&staged, false).unwrap();
        assert_eq!(texts(&b.get_items())[..2], ["text:old", "text:mine"]);
        let slots: Vec<_> = b.get_items().iter().filter(|i| i.slot == Some(2)).map(crate::history::signature_of).collect();
        assert_eq!(slots, ["text:mine"]); // the number stays with its owner
    }

    #[test]
    fn merging_past_the_limit_drops_the_oldest_and_says_so_first() {
        let d = dir();
        let (_, file) = sample(&d.0); // 3 unpinned, from times 1, 3 and 4
        let b = HistoryStore::open(d.0.join("other"));
        b.prune(Some(PruneRules { limit: 2, max_age_days: 0 }));
        b.add(image(&b, "cc", 2));
        b.add(text("new", 50));
        let staged = open(&file, &d.0, 100).unwrap();
        assert_eq!(b.preview_import(&staged.items), (2, 1, 2)); // the pinned one and "aa"; "cc" goes, two do not fit
        b.import(&staged, false).unwrap();
        assert_eq!(texts(&b.get_items()), ["text:new", "image:aa", "text:مرحبا"]);
        assert!(files_exist(&b) && image_files(&b) == 1);
    }

    #[test]
    fn replacing_swaps_the_history_and_its_images() {
        let d = dir();
        let (a, file) = sample(&d.0);
        let b = HistoryStore::open(d.0.join("other"));
        b.add(image(&b, "cc", 50));
        b.import(&open(&file, &d.0, 100).unwrap(), true).unwrap();
        assert_eq!(texts(&b.get_items()), texts(&a.get_items()));
        assert!(files_exist(&b) && image_files(&b) == 2);
    }

    #[test]
    fn a_bad_file_is_refused_and_leaves_nothing_behind() {
        let d = dir();
        let (_, good) = sample(&d.0);
        let temp = d.0.join("temp");
        fs::create_dir_all(&temp).unwrap();
        let refuse = |bytes: &[u8]| {
            let f = d.0.join("bad.zip");
            fs::write(&f, bytes).unwrap();
            let e = open(&f, &temp, 100).err();
            assert_eq!(fs::read_dir(&temp).unwrap().count(), 0);
            e
        };
        let bytes = fs::read(&good).unwrap();
        assert_eq!(refuse(b"hello"), Some(NOT_A_BACKUP));
        assert_eq!(refuse(&bytes[..bytes.len() / 2]), Some(NOT_A_BACKUP));
        // One changed byte inside a stored image.
        let mut flipped = bytes.clone();
        let at = bytes.windows(10).position(|w| w == [PNG, b"aa"].concat()).unwrap();
        flipped[at + 9] ^= 1;
        assert_eq!(refuse(&flipped), Some(DAMAGED));

        let zip_of = |files: &[(&str, String)]| {
            let mut z = ZipWriter::new(io::Cursor::new(Vec::new()));
            for (n, c) in files {
                z.start_file(*n, SimpleFileOptions::default()).unwrap();
                z.write_all(c.as_bytes()).unwrap();
            }
            z.finish().unwrap().into_inner()
        };
        let manifest = |f: u32| ("manifest.json", format!(r#"{{"app":"HafaClip","format":{f},"version":"9"}}"#));
        let evil = r#"[{"id":"x","createdAt":1,"kind":"image","image":"../../evil.png","width":1,"height":1,"hash":"h"}]"#;
        let settings = ("settings.json", "{}".to_string());
        assert_eq!(refuse(&zip_of(&[("a.txt", "hi".into())])), Some(NOT_A_BACKUP));
        assert_eq!(refuse(&zip_of(&[manifest(2)])), Some(NEWER));
        assert_eq!(refuse(&zip_of(&[manifest(1)])), Some(DAMAGED));
        assert_eq!(
            refuse(&zip_of(&[manifest(1), settings, ("items.json", evil.into()), ("images/../../evil.png", "x".into())])),
            Some(DAMAGED)
        );
    }

    #[test]
    fn a_failed_export_keeps_the_older_file() {
        let d = dir();
        let (a, _) = sample(&d.0);
        let dest = d.0.join("no-such-folder").join("b.zip");
        assert!(export(&a.get_items(), &Settings::default(), &a.images_dir(), &dest).is_err());
        assert!(!dest.exists());
    }
}
