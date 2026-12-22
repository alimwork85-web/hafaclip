use crate::history::{
    add_item, assign_slot, clear_unpinned, extract_part, import_items, merge_items, pin_item, prune_items,
    rename_tag, set_tag, split_item, HISTORY_LIMIT,
};
use crate::backup::{adopt_images, Staged};
use crate::types::{HistoryItem, ItemData};
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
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
    dirty: bool,
    save_seq: u64,
    shutdown: bool,
}

pub struct HistoryStore {
    inner: Arc<(Mutex<StoreInner>, Condvar)>,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn remove_image_files(images_dir: &Path, item: &HistoryItem) {
    match &item.data {
        ItemData::Image { image, .. } => {
            let _ = fs::remove_file(images_dir.join(image));
        }
        ItemData::Group { parts, .. } => {
            for part in parts {
                remove_image_files(images_dir, part);
            }
        }
        _ => {}
    }
}

fn write_items_to_disk(data_dir: &Path, items: &[HistoryItem]) {
    let index_file = data_dir.join("items.json");
    let tmp_file = data_dir.join("items.json.tmp");
    let result = (|| -> std::io::Result<()> {
        let json = serde_json::to_vec(items)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        fs::write(&tmp_file, json)?;
        fs::rename(&tmp_file, &index_file)?;
        Ok(())
    })();
    if let Err(err) = result {
        eprintln!("[store] save failed: {err}");
        if let Ok(mut log) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(data_dir.join("save-errors.log"))
        {
            let _ = writeln!(log, "{} {err}", now_ms());
        }
    }
}

impl HistoryStore {
    pub fn open(data_dir: PathBuf) -> Self {
        let images_dir = data_dir.join("images");
        let _ = fs::create_dir_all(&images_dir);
        let index_file = data_dir.join("items.json");
        let items = match fs::read_to_string(&index_file) {
            Ok(raw) => match serde_json::from_str::<Vec<HistoryItem>>(&raw) {
                Ok(parsed) => parsed,
                Err(_) => {
                    let backup = data_dir.join(format!("items.json.corrupt-{}", now_ms()));
                    let _ = fs::rename(&index_file, backup);
                    Vec::new()
                }
            },
            Err(_) => Vec::new(),
        };

        let pair = Arc::new((
            Mutex::new(StoreInner {
                data_dir,
                items,
                rules: PruneRules::default(),
                dirty: false,
                save_seq: 0,
                shutdown: false,
            }),
            Condvar::new(),
        ));

        let bg = Arc::clone(&pair);
        std::thread::Builder::new()
            .name("hafaclip-store-saver".into())
            .spawn(move || {
                let (lock, cv) = &*bg;
                let mut guard = lock.lock().unwrap();
                loop {
                    while !guard.dirty && !guard.shutdown {
                        guard = cv.wait(guard).unwrap();
                    }
                    if guard.shutdown {
                        break;
                    }
                    let seq = guard.save_seq;
                    drop(guard);
                    std::thread::sleep(Duration::from_millis(300));
                    guard = lock.lock().unwrap();
                    if guard.dirty && guard.save_seq == seq {
                        let data_dir = guard.data_dir.clone();
                        let snapshot = guard.items.clone();
                        guard.dirty = false;
                        drop(guard);
                        write_items_to_disk(&data_dir, &snapshot);
                        guard = lock.lock().unwrap();
                    }
                }
            })
            .expect("failed to spawn store saver thread");

        Self { inner: pair }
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
        let images_dir = guard.data_dir.join("images");
        for item in &evicted {
            remove_image_files(&images_dir, item);
        }
        guard.items = next;
        guard.dirty = true;
        guard.save_seq = guard.save_seq.wrapping_add(1);
        self.inner.1.notify_one();
    }

    pub fn flush(&self) {
        let (lock, _) = &*self.inner;
        let mut guard = lock.lock().unwrap();
        if !guard.dirty {
            return;
        }
        let data_dir = guard.data_dir.clone();
        let snapshot = guard.items.clone();
        guard.dirty = false;
        drop(guard);
        write_items_to_disk(&data_dir, &snapshot);
    }

    pub fn shutdown(&self) {
        self.flush();
        let (lock, cv) = &*self.inner;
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
            remove_image_files(&guard.data_dir.join("images"), &item);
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
