use crate::history::{
    add_item, assign_slot, clear_unpinned, extract_part, import_items, merge_items, pin_item, prune_items,
    rename_tag, set_tag, split_item, HISTORY_LIMIT,
};
use crate::backup::{adopt_images, image_names, Staged};
use crate::types::{HistoryItem, ItemData};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

#[derive(Clone, Copy)]
pub struct PruneRules {
    pub limit: usize,
    pub max_age_days: u64,
}

impl Default for PruneRules {
    fn default() -> Self {
        Self {
            limit: HISTORY_LIMIT,
            max_age_days: 0,
        }
    }
}

struct StoreInner {
    data_dir: PathBuf,
    items: Vec<HistoryItem>,
    rules: PruneRules,
    /// Counts the changes; saved when the two are equal.
    save_seq: u64,
    saved_seq: u64,
    failing: bool,
    /// Image files no item uses any more. They go once the history without them is on the disk.
    doomed: Vec<String>,
    shutdown: bool,
    /// The history file is there but another program holds it: nothing may be written over it.
    unread: bool,
    notices: Vec<&'static str>,
}

/// The state, the saver thread's wake-up, who to tell when saving changes something,
/// and the lock that lets one save write at a time (taken before the state's).
struct Shared(Mutex<StoreInner>, Condvar, OnceLock<Box<dyn Fn() + Send + Sync>>, Mutex<()>);

pub struct HistoryStore {
    inner: Arc<Shared>,
}

// What the panel shows until it is dismissed; the Arabic text is in i18n.js.
const SALVAGED: &str = "The history file was damaged. Some text may be wrong; the damaged file is kept in the data folder";
const LOST: &str = "The history file was damaged and could not be read. It is kept in the data folder, and a new history has started";
const SKIPPED: &str = "Some items are of a kind this version does not know. They were left out, and are kept in the data folder";
const HELD: &str = "Another program is holding the history file. Your items come back once it lets go; until then nothing is saved";
const UNSAVED: &str = "The history could not be saved. HafaClip keeps trying; what you copy now is lost if it closes first";
const RESTORED: &str = "The history file was damaged and has been restored from its backup. The damaged file is kept in the data folder";

const RETRY: Duration = Duration::from_secs(2);

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn doom(item: &HistoryItem, doomed: &mut Vec<String>) {
    let mut names = Vec::new();
    image_names(item, &mut names);
    doomed.extend(names.into_iter().map(String::from));
}

/// Reads a file, waiting up to `tries` times 100ms for a program that holds it (a virus scan, a backup).
pub fn read_patiently(file: &Path, tries: u32) -> io::Result<Vec<u8>> {
    let mut result = fs::read(file);
    for _ in 1..tries {
        if !matches!(&result, Err(err) if err.kind() != io::ErrorKind::NotFound) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
        result = fs::read(file);
    }
    result
}

/// Keeps a damaged file under another name. Copied, so a crash before the next save changes nothing.
pub fn set_aside(file: &Path) -> io::Result<()> {
    let kept = PathBuf::from(format!("{}.corrupt-{}", file.display(), now_ms()));
    fs::copy(file, &kept).map(|_| ()).or_else(|_| fs::rename(file, &kept))
}

/// The items of an index, and as they were those this version cannot read. `None` when it is not a list.
fn parse_items(raw: &str) -> Option<(Vec<HistoryItem>, Vec<Value>)> {
    if let Ok(items) = serde_json::from_str(raw) {
        return Some((items, Vec::new()));
    }
    let (mut items, mut skipped) = (Vec::new(), Vec::new());
    for value in serde_json::from_str::<Vec<Value>>(raw).ok()? {
        match HistoryItem::deserialize(&value) {
            Ok(item) => items.push(item),
            Err(_) => skipped.push(value),
        }
    }
    Some((items, skipped))
}

#[derive(Default)]
struct Loaded {
    items: Vec<HistoryItem>,
    notices: Vec<&'static str>,
    /// The files need writing: they are being repaired, or have no backup yet.
    save_now: bool,
}

/// Reads the history. `None` when the file is there but could not be read, or what is wrong
/// with it could not be kept: it must not be written over.
fn load(data_dir: &Path, tries: u32) -> Option<Loaded> {
    let index_file = data_dir.join("items.json");
    let backup_file = data_dir.join("items.json.bak");
    let bytes = match read_patiently(&index_file, tries) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Some(Loaded::default()),
        Err(_) => return None,
    };
    let mut notices = Vec::new();
    let (items, skipped) = match std::str::from_utf8(&bytes).ok().and_then(parse_items) {
        Some(parsed) => parsed,
        None => {
            let backup = match read_patiently(&backup_file, tries) {
                Ok(bytes) => std::str::from_utf8(&bytes).ok().and_then(parse_items),
                Err(err) if err.kind() == io::ErrorKind::NotFound => None,
                Err(_) => return None,
            };
            set_aside(&index_file).ok()?;
            let salvaged = || parse_items(&String::from_utf8_lossy(&bytes));
            let (found, notice) = match backup {
                Some(found) => (found, RESTORED),
                None => salvaged().map_or((Default::default(), LOST), |found| (found, SALVAGED)),
            };
            notices.push(notice);
            found
        }
    };
    if !skipped.is_empty() {
        let kept = data_dir.join(format!("items.json.skipped-{}", now_ms()));
        fs::write(kept, serde_json::to_vec_pretty(&skipped).ok()?).ok()?;
        notices.push(SKIPPED);
    }
    let save_now = !notices.is_empty() || !backup_file.exists();
    Some(Loaded { items, notices, save_now })
}

impl StoreInner {
    /// Puts the history that was read under what was copied while its file could not be.
    fn take_in(&mut self, loaded: Loaded) {
        self.unread = false;
        self.notices.retain(|n| *n != HELD);
        let session = std::mem::replace(&mut self.items, loaded.items);
        if !session.is_empty() {
            let old = std::mem::take(&mut self.items);
            let (limit, days) = (self.rules.limit, self.rules.max_age_days);
            let (kept, evicted) = import_items(old, session.clone(), limit, days, now_ms());
            let ids: HashSet<&str> = kept.iter().map(|i| i.id.as_str()).collect();
            for item in session.iter().chain(&evicted).filter(|i| !ids.contains(i.id.as_str())) {
                doom(item, &mut self.doomed);
            }
            self.items = kept;
        }
        if loaded.save_now || !session.is_empty() {
            self.save_seq = self.save_seq.wrapping_add(1);
        }
        self.notices.extend(loaded.notices);
    }
}

/// Replaces a file in one step, so a crash or a power cut leaves the old one or the new one, whole.
pub fn write_whole(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = PathBuf::from(format!("{}.tmp", file.display()));
    let mut out = fs::File::create(&tmp)?;
    out.write_all(bytes)?;
    out.sync_all()?;
    drop(out);
    fs::rename(&tmp, file)
}

/// Writes the history, then the same again as its backup: a copy no older than the history
/// brings back nothing that was deleted.
fn write_items(data_dir: &Path, items: &[HistoryItem]) -> io::Result<()> {
    let json = serde_json::to_vec(items)?;
    write_whole(&data_dir.join("items.json"), &json)?;
    write_whole(&data_dir.join("items.json.bak"), &json)
}

/// Saves what changed. False when it could not: the change stays waiting for the next try.
fn save(shared: &Shared) -> bool {
    let _one_at_a_time = shared.3.lock().unwrap();
    if !read_late(shared) {
        return false;
    }
    let mut guard = shared.0.lock().unwrap();
    if guard.saved_seq == guard.save_seq {
        return true;
    }
    let (data_dir, items, seq) = (guard.data_dir.clone(), guard.items.clone(), guard.save_seq);
    let doomed = std::mem::take(&mut guard.doomed);
    drop(guard);

    let result = write_items(&data_dir, &items);
    let ok = result.is_ok();
    let mut guard = shared.0.lock().unwrap();
    let changed = guard.failing == ok;
    guard.failing = !ok;
    match result {
        Ok(()) => {
            guard.saved_seq = seq;
            guard.notices.retain(|n| *n != UNSAVED);
            for name in doomed {
                let _ = fs::remove_file(data_dir.join("images").join(name));
            }
        }
        Err(err) => {
            guard.doomed.extend(doomed);
            if changed {
                guard.notices.push(UNSAVED);
            }
            eprintln!("[store] save failed: {err}");
            if let Ok(mut log) = OpenOptions::new().create(true).append(true).open(data_dir.join("save-errors.log")) {
                let _ = writeln!(log, "{} {err}", now_ms());
            }
        }
    }
    drop(guard);
    if changed {
        if let Some(tell) = shared.2.get() {
            tell();
        }
    }
    ok
}

/// Tries again to read a history that was held when the app started. False while it still is.
fn read_late(shared: &Shared) -> bool {
    let mut guard = shared.0.lock().unwrap();
    if !guard.unread {
        return true;
    }
    // Under the lock, so nothing is copied or deleted between the reading and the joining.
    let Some(loaded) = load(&guard.data_dir, 1) else {
        return false;
    };
    guard.take_in(loaded);
    drop(guard);
    if let Some(tell) = shared.2.get() {
        tell();
    }
    true
}

impl HistoryStore {
    pub fn open(data_dir: PathBuf) -> Self {
        let images_dir = data_dir.join("images");
        let _ = fs::create_dir_all(&images_dir);
        let loaded = load(&data_dir, 20);
        let mut state = StoreInner {
            data_dir,
            items: Vec::new(),
            rules: PruneRules::default(),
            save_seq: 0,
            saved_seq: 0,
            failing: false,
            doomed: Vec::new(),
            shutdown: false,
            unread: true,
            notices: vec![HELD],
        };
        if let Some(loaded) = loaded {
            state.take_in(loaded);
        }
        let pair = Arc::new(Shared(Mutex::new(state), Condvar::new(), OnceLock::new(), Mutex::new(())));

        let bg = Arc::clone(&pair);
        std::thread::Builder::new()
            .name("hafaclip-store-saver".into())
            .spawn(move || {
                let Shared(lock, cv, ..) = &*bg;
                let mut guard = lock.lock().unwrap();
                loop {
                    if guard.shutdown {
                        break;
                    }
                    if guard.saved_seq == guard.save_seq && !guard.unread {
                        guard = cv.wait(guard).unwrap();
                        continue;
                    }
                    let seq = guard.save_seq;
                    let pause = if guard.failing || guard.unread { RETRY } else { Duration::from_millis(300) };
                    drop(guard);
                    std::thread::sleep(pause);
                    guard = lock.lock().unwrap();
                    if !guard.shutdown && guard.save_seq == seq {
                        drop(guard);
                        save(&bg);
                        guard = lock.lock().unwrap();
                    }
                }
            })
            .expect("failed to spawn store saver thread");

        Self { inner: pair }
    }

    /// `tell` runs when the saver thread changed the items or the notices.
    pub fn on_change(&self, tell: impl Fn() + Send + Sync + 'static) {
        let _ = self.inner.2.set(Box::new(tell));
    }

    pub fn notices(&self) -> Vec<&'static str> {
        self.inner.0.lock().unwrap().notices.clone()
    }

    pub fn add_notice(&self, notice: &'static str) {
        self.inner.0.lock().unwrap().notices.push(notice);
    }

    pub fn dismiss_notice(&self, notice: &str) {
        self.inner.0.lock().unwrap().notices.retain(|n| *n != notice);
    }

    pub fn images_dir(&self) -> PathBuf {
        self.inner.0.lock().unwrap().data_dir.join("images")
    }

    pub fn data_dir(&self) -> PathBuf {
        self.inner.0.lock().unwrap().data_dir.clone()
    }

    pub fn get_items(&self) -> Vec<HistoryItem> {
        self.inner.0.lock().unwrap().items.clone()
    }

    pub fn find_item(&self, id: &str) -> Option<HistoryItem> {
        self.inner
            .0
            .lock()
            .unwrap()
            .items
            .iter()
            .find(|i| i.id == id)
            .cloned()
    }

    fn commit(&self, guard: &mut StoreInner, next: Vec<HistoryItem>, evicted: Vec<HistoryItem>) {
        for item in &evicted {
            doom(item, &mut guard.doomed);
        }
        guard.items = next;
        guard.save_seq = guard.save_seq.wrapping_add(1);
        self.inner.1.notify_one();
    }

    pub fn flush(&self) -> bool {
        save(&self.inner)
    }

    pub fn shutdown(&self) {
        // A file held for a moment must not cost the last change.
        for _ in 0..5 {
            if self.flush() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let Shared(lock, cv, ..) = &*self.inner;
        lock.lock().unwrap().shutdown = true;
        cv.notify_all();
    }

    pub fn add(&self, item: HistoryItem) -> Vec<HistoryItem> {
        let mut guard = self.inner.0.lock().unwrap();
        let item_id = item.id.clone();
        let limit = guard.rules.limit;
        let old = std::mem::take(&mut guard.items);
        let (next, evicted) = add_item(old, item.clone(), limit);
        if !next.iter().any(|i| i.id == item_id) {
            doom(&item, &mut guard.doomed);
        }
        self.commit(&mut guard, next, evicted);
        guard.items.clone()
    }

    pub fn touch(&self, id: &str) -> Vec<HistoryItem> {
        let mut guard = self.inner.0.lock().unwrap();
        if let Some(pos) = guard.items.iter().position(|i| i.id == id) {
            let mut item = guard.items.remove(pos);
            item.created_at = now_ms();
            let mut next = Vec::with_capacity(guard.items.len() + 1);
            next.push(item);
            next.extend(std::mem::take(&mut guard.items));
            self.commit(&mut guard, next, Vec::new());
        }
        guard.items.clone()
    }

    pub fn set_pinned(&self, id: &str, pinned: bool) -> Vec<HistoryItem> {
        let mut guard = self.inner.0.lock().unwrap();
        let old = std::mem::take(&mut guard.items);
        let next = pin_item(old, id, pinned);
        self.commit(&mut guard, next, Vec::new());
        guard.items.clone()
    }

    pub fn set_slot(&self, id: &str, slot: Option<u8>) -> Vec<HistoryItem> {
        let mut guard = self.inner.0.lock().unwrap();
        let old = std::mem::take(&mut guard.items);
        let next = assign_slot(old, id, slot);
        self.commit(&mut guard, next, Vec::new());
        guard.items.clone()
    }

    pub fn set_tag(&self, id: &str, tag: &str) -> Vec<HistoryItem> {
        let mut guard = self.inner.0.lock().unwrap();
        let old = std::mem::take(&mut guard.items);
        let next = set_tag(old, id, tag);
        self.commit(&mut guard, next, Vec::new());
        guard.items.clone()
    }

    pub fn rename_tag(&self, from: &str, to: &str) -> Vec<HistoryItem> {
        let mut guard = self.inner.0.lock().unwrap();
        let old = std::mem::take(&mut guard.items);
        let next = rename_tag(old, from, to);
        self.commit(&mut guard, next, Vec::new());
        guard.items.clone()
    }

    pub fn remove(&self, id: &str) -> Vec<HistoryItem> {
        let mut guard = self.inner.0.lock().unwrap();
        let old = std::mem::take(&mut guard.items);
        let (evicted, next): (Vec<_>, Vec<_>) = old.into_iter().partition(|i| i.id == id);
        self.commit(&mut guard, next, evicted);
        guard.items.clone()
    }

    pub fn set_image_text(&self, image: &str, text: &str) -> bool {
        fn patch_item(item: &mut HistoryItem, image: &str, text: &str) -> bool {
            match &mut item.data {
                ItemData::Image {
                    image: img,
                    ocr_text,
                    ..
                } if img == image => {
                    *ocr_text = Some(text.to_string());
                    true
                }
                ItemData::Group { parts, .. } => {
                    let mut any = false;
                    for p in parts {
                        if patch_item(p, image, text) {
                            any = true;
                        }
                    }
                    any
                }
                _ => false,
            }
        }
        let mut guard = self.inner.0.lock().unwrap();
        let mut changed = false;
        let mut next = std::mem::take(&mut guard.items);
        for item in &mut next {
            if patch_item(item, image, text) {
                changed = true;
            }
        }
        if changed {
            self.commit(&mut guard, next, Vec::new());
        } else {
            guard.items = next;
        }
        changed
    }

    pub fn rename_group(&self, id: &str, name: &str) -> Vec<HistoryItem> {
        let clean: String = name.trim().chars().take(60).collect();
        let mut guard = self.inner.0.lock().unwrap();
        let mut next = std::mem::take(&mut guard.items);
        for item in &mut next {
            if item.id == id {
                if let ItemData::Group { name: gname, .. } = &mut item.data {
                    *gname = if clean.is_empty() {
                        None
                    } else {
                        Some(clean.clone())
                    };
                }
            }
        }
        self.commit(&mut guard, next, Vec::new());
        guard.items.clone()
    }

    pub fn merge(&self, ids: &[String]) -> Vec<HistoryItem> {
        let mut guard = self.inner.0.lock().unwrap();
        let old = std::mem::take(&mut guard.items);
        let next = merge_items(old, ids, Uuid::new_v4().to_string(), now_ms());
        self.commit(&mut guard, next, Vec::new());
        guard.items.clone()
    }

    pub fn split(&self, id: &str) -> Vec<HistoryItem> {
        let mut guard = self.inner.0.lock().unwrap();
        let old = std::mem::take(&mut guard.items);
        let next = split_item(old, id);
        self.commit(&mut guard, next, Vec::new());
        guard.items.clone()
    }

    pub fn extract(&self, id: &str, part_id: &str) -> Vec<HistoryItem> {
        let mut guard = self.inner.0.lock().unwrap();
        let old = std::mem::take(&mut guard.items);
        let next = extract_part(old, id, part_id);
        self.commit(&mut guard, next, Vec::new());
        guard.items.clone()
    }

    pub fn prune(&self, next_rules: Option<PruneRules>) -> bool {
        let mut guard = self.inner.0.lock().unwrap();
        if let Some(r) = next_rules {
            guard.rules = r;
        }
        let rules = guard.rules;
        let old = std::mem::take(&mut guard.items);
        let (kept, evicted) = prune_items(old, rules.limit, rules.max_age_days, now_ms());
        let dropped = !evicted.is_empty();
        if dropped {
            self.commit(&mut guard, kept, evicted);
        } else {
            guard.items = kept;
        }
        dropped
    }

    /// What merging would do: how many items it adds, how many of the present ones it drops,
    /// and how many of the file's new ones the user's own limits keep out.
    pub fn preview_import(&self, incoming: &[HistoryItem]) -> (usize, usize, usize) {
        let guard = self.inner.0.lock().unwrap();
        let here: HashSet<&str> = guard.items.iter().map(|i| i.id.as_str()).collect();
        let (limit, days) = (guard.rules.limit, guard.rules.max_age_days);
        let (kept, evicted) = import_items(guard.items.clone(), incoming.to_vec(), limit, days, now_ms());
        let dropped = evicted.iter().filter(|i| here.contains(i.id.as_str())).count();
        (kept.iter().filter(|i| !here.contains(i.id.as_str())).count(), dropped, evicted.len() - dropped)
    }

    /// Merges a checked backup into the history, or puts it in the history's place, and saves at once.
    /// On an error nothing has changed.
    pub fn import(&self, staged: &Staged, replace: bool) -> std::io::Result<Vec<HistoryItem>> {
        let mut guard = self.inner.0.lock().unwrap();
        let (mut kept, evicted) = if replace {
            // Not pruned here: the backup's own limits come with its settings.
            (staged.items.clone(), guard.items.clone())
        } else {
            let (limit, days) = (guard.rules.limit, guard.rules.max_age_days);
            import_items(guard.items.clone(), staged.items.clone(), limit, days, now_ms())
        };
        let new: HashSet<&str> = staged.items.iter().map(|i| i.id.as_str()).collect();
        let images_dir = guard.data_dir.join("images");
        let mut copied = Vec::new();
        for item in kept.iter_mut().filter(|i| new.contains(i.id.as_str())) {
            if let Err(err) = adopt_images(item, &staged.dir, &images_dir, &mut copied) {
                copied.iter().for_each(|f| drop(fs::remove_file(f)));
                return Err(err);
            }
        }
        let gone = evicted.into_iter().filter(|i| !new.contains(i.id.as_str())).collect();
        self.commit(&mut guard, kept, gone);
        let items = guard.items.clone();
        drop(guard);
        self.flush();
        Ok(items)
    }

    pub fn clear_history(&self) -> Vec<HistoryItem> {
        let mut guard = self.inner.0.lock().unwrap();
        let old = std::mem::take(&mut guard.items);
        let (kept, evicted) = clear_unpinned(old);
        self.commit(&mut guard, kept, evicted);
        guard.items.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn dir() -> Dir {
        let d = std::env::temp_dir().join(format!("hafaclip-store-{}", Uuid::new_v4()));
        fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
    fn text(t: &str) -> HistoryItem {
        HistoryItem {
            id: Uuid::new_v4().to_string(),
            created_at: now_ms(),
            pinned: false,
            slot: None,
            app: None,
            tag: None,
            data: ItemData::Text { text: t.into() },
        }
    }
    fn texts(items: &[HistoryItem]) -> Vec<String> {
        items.iter().map(|i| crate::history::signature_of(i).replacen("text:", "", 1)).collect()
    }
    /// A closed history of two items: "one" (pinned) under "two".
    fn saved(d: &Dir) -> PathBuf {
        let store = HistoryStore::open(d.0.clone());
        store.add(HistoryItem { pinned: true, ..text("one") });
        store.add(text("two"));
        store.shutdown();
        d.0.join("items.json")
    }
    fn beside(d: &Dir, start: &str) -> Vec<PathBuf> {
        let files = fs::read_dir(&d.0).unwrap().map(|f| f.unwrap().path());
        files.filter(|p| p.file_name().unwrap().to_string_lossy().starts_with(start)).collect()
    }
    fn reopened(d: &Dir) -> Vec<String> {
        texts(&HistoryStore::open(d.0.clone()).get_items())
    }

    #[test]
    fn a_bad_byte_does_not_empty_the_history() {
        let d = dir();
        let file = saved(&d);
        let mut bytes = fs::read(&file).unwrap();
        let at = bytes.windows(3).position(|w| w == b"two").unwrap();
        bytes[at] = 0xFF;
        fs::write(&file, &bytes).unwrap();
        let _ = fs::remove_file(d.0.join("items.json.bak"));

        let store = HistoryStore::open(d.0.clone());
        store.add(text("three"));
        store.shutdown();
        let now = reopened(&d);
        assert_eq!((now.len(), now[0].as_str(), now[2].as_str()), (3, "three", "one"));
        assert_eq!(fs::read(&beside(&d, "items.json.corrupt-")[0]).unwrap(), bytes);
    }

    #[test]
    fn an_item_of_an_unknown_kind_is_left_out_alone_and_kept() {
        let d = dir();
        let file = saved(&d);
        let raw = fs::read_to_string(&file).unwrap();
        fs::write(&file, raw.replacen('[', r#"[{"id":"v","createdAt":9,"kind":"video","video":"clip"},"#, 1)).unwrap();
        assert_eq!(reopened(&d), ["two", "one"]);
        let kept = fs::read_to_string(&beside(&d, "items.json.skipped-")[0]).unwrap();
        assert!(kept.contains("clip") && !kept.contains("one"), "{kept}");
    }

    #[cfg(windows)]
    #[test]
    fn a_file_held_by_another_program_is_waited_for_and_never_written_over() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = dir();
        let file = saved(&d);
        let before = fs::read(&file).unwrap();
        let hold = || OpenOptions::new().read(true).share_mode(0).open(&file).unwrap();

        // Let go while the app starts.
        let held = hold();
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            drop(held);
        });
        assert_eq!(reopened(&d), ["two", "one"]);
        release.join().unwrap();

        // Held for longer than the start waits: the history joins what was copied meanwhile.
        let held = hold();
        let store = HistoryStore::open(d.0.clone());
        store.add(text("three"));
        store.flush();
        drop(held);
        assert_eq!(fs::read(&file).unwrap(), before);
        store.shutdown();
        assert_eq!(texts(&store.get_items()), ["three", "two", "one"]);
        assert_eq!(reopened(&d), ["three", "two", "one"]);
    }

    #[test]
    fn a_first_start_is_empty_and_quiet() {
        let d = dir();
        assert!(reopened(&d).is_empty());
        assert!(beside(&d, "items.json").is_empty());
    }

    /// Saving cannot work while a folder has the name of the temporary file.
    fn block_saving(d: &Dir) -> PathBuf {
        let tmp = d.0.join("items.json.tmp");
        fs::create_dir(&tmp).unwrap();
        tmp
    }

    #[test]
    fn a_failed_save_is_told_and_tried_again() {
        let d = dir();
        saved(&d);
        let store = HistoryStore::open(d.0.clone());
        let tmp = block_saving(&d);
        store.add(HistoryItem { pinned: true, ..text("three") });
        store.flush();
        assert_eq!(store.notices(), [UNSAVED]);
        fs::remove_dir(&tmp).unwrap();
        store.shutdown();
        assert!(store.notices().is_empty());
        assert_eq!(reopened(&d), ["three", "two", "one"]);
    }

    #[test]
    fn a_damaged_history_comes_back_from_its_backup() {
        for damage in [&b""[..], b"[{\"id\":\"x\",", b"\0\0\0\0"] {
            let d = dir();
            let file = saved(&d);
            fs::write(&file, damage).unwrap();
            let store = HistoryStore::open(d.0.clone());
            assert_eq!(texts(&store.get_items()), ["two", "one"]);
            assert_eq!(store.notices(), [RESTORED]);
            store.shutdown();
            assert_eq!(fs::read(&beside(&d, "items.json.corrupt-")[0]).unwrap(), damage);
            // Repaired: the next start has nothing to tell.
            let store = HistoryStore::open(d.0.clone());
            assert!(store.notices().is_empty() && store.get_items().len() == 2);
        }
    }

    #[test]
    fn the_backup_does_not_bring_back_what_was_deleted() {
        let d = dir();
        let file = saved(&d);
        let store = HistoryStore::open(d.0.clone());
        store.remove(&store.get_items()[0].id);
        store.shutdown();
        fs::write(&file, b"").unwrap();
        assert_eq!(reopened(&d), ["one"]);
    }

    #[test]
    fn an_image_goes_only_after_the_history_without_it_is_saved() {
        let d = dir();
        let store = HistoryStore::open(d.0.clone());
        let image = store.images_dir().join("a.png");
        fs::write(&image, b"png").unwrap();
        let data = ItemData::Image { image: "a.png".into(), width: 1, height: 1, hash: "a".into(), ocr_text: None };
        store.add(HistoryItem { data, ..text("") });
        store.flush();
        let tmp = block_saving(&d);
        store.prune(Some(PruneRules { limit: 0, max_age_days: 0 }));
        store.flush();
        assert!(image.exists());
        fs::remove_dir(&tmp).unwrap();
        store.flush();
        assert!(!image.exists());
    }

    #[test]
    fn saves_from_many_threads_do_not_collide() {
        let d = dir();
        let store = HistoryStore::open(d.0.clone());
        std::thread::scope(|s| {
            for n in 0..8 {
                let store = &store;
                s.spawn(move || {
                    for m in 0..10 {
                        store.add(text(&format!("{n} {m} {}", "x".repeat(20_000))));
                        store.flush();
                    }
                });
            }
        });
        store.shutdown();
        assert!(!d.0.join("save-errors.log").exists());
        assert_eq!(reopened(&d).len(), 80);
    }
}
