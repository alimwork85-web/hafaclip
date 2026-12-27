use crate::types::{HistoryItem, ItemData};
use std::collections::{HashMap, HashSet};

pub const HISTORY_LIMIT: usize = 1000;

pub fn signature_of(item: &HistoryItem) -> String {
    match &item.data {
        ItemData::Text { text, .. } => format!("text:{text}"),
        ItemData::Files { files } => format!("files:{}", files.join("|")),
        ItemData::Group { parts, .. } => {
            let joined = parts.iter().map(signature_of).collect::<Vec<_>>().join("\u{0001}");
            format!("group:{joined}")
        }
        ItemData::Image { hash, .. } => format!("image:{hash}"),
    }
}

/// Inserts a new item (or bumps an existing matching item to the top) and returns `(kept, evicted)`.
pub fn add_item(
    items: Vec<HistoryItem>,
    item: HistoryItem,
    limit: usize,
) -> (Vec<HistoryItem>, Vec<HistoryItem>) {
    let sig = signature_of(&item);
    let mut existing = None;
    let mut rest = Vec::with_capacity(items.len());
    for i in items {
        if existing.is_none() && signature_of(&i) == sig {
            existing = Some(i);
        } else {
            rest.push(i);
        }
    }
    let fresh = match existing {
        Some(mut prev) => {
            prev.created_at = item.created_at;
            // The same text copied again keeps the formatting of its newest copy.
            if let ItemData::Text { .. } = item.data {
                prev.data = item.data;
            }
            prev
        }
        None => item,
    };
    let mut next = Vec::with_capacity(rest.len() + 1);
    next.push(fresh);
    next.extend(rest);
    prune_items(next, limit, 0, i64::MAX)
}

/// Keeps all pinned items, plus the newest `limit` unpinned ones under `max_age_days` old (0 = no limit).
pub fn prune_items(
    items: Vec<HistoryItem>,
    limit: usize,
    max_age_days: u64,
    now_ms: i64,
) -> (Vec<HistoryItem>, Vec<HistoryItem>) {
    let cutoff = if max_age_days > 0 {
        now_ms.saturating_sub((max_age_days as i64).saturating_mul(86_400_000))
    } else {
        i64::MIN
    };
    let mut unpinned = 0usize;
    let mut kept = Vec::with_capacity(items.len());
    let mut evicted = Vec::new();
    for item in items {
        if item.pinned || (item.created_at >= cutoff && unpinned < limit) {
            if !item.pinned {
                unpinned += 1;
            }
            kept.push(item);
        } else {
            evicted.push(item);
        }
    }
    (kept, evicted)
}

/// Adds the `incoming` items whose content is not in the history yet, newest first, within the limits.
/// Returns `(kept, evicted)`; an Alt+N number already in use stays with its owner.
pub fn import_items(
    items: Vec<HistoryItem>,
    incoming: Vec<HistoryItem>,
    limit: usize,
    max_age_days: u64,
    now_ms: i64,
) -> (Vec<HistoryItem>, Vec<HistoryItem>) {
    let mut seen: HashSet<String> = items.iter().map(signature_of).collect();
    let mut slots: HashSet<u8> = items.iter().filter_map(|i| i.slot).collect();
    let mut next = items;
    for mut item in incoming {
        if seen.insert(signature_of(&item)) {
            item.slot = item.slot.filter(|s| slots.insert(*s));
            next.push(item);
        }
    }
    next.sort_by_key(|i| std::cmp::Reverse(i.created_at));
    prune_items(next, limit, max_age_days, now_ms)
}

/// Drops all unpinned items and returns `(kept, evicted)`.
pub fn clear_unpinned(items: Vec<HistoryItem>) -> (Vec<HistoryItem>, Vec<HistoryItem>) {
    items.into_iter().partition(|i| i.pinned)
}

/// Puts removed items back where they were: each before the item that followed it in `order` (the ids and
/// times of the whole list then). An item that moved since is no guide. An Alt+N number given away stays given.
pub fn restore_items(mut items: Vec<HistoryItem>, removed: Vec<HistoryItem>, order: &[(String, i64)]) -> Vec<HistoryItem> {
    let mut removed: HashMap<String, HistoryItem> = removed.into_iter().map(|i| (i.id.clone(), i)).collect();
    let mut follower: Option<&str> = None;
    for (id, at) in order.iter().rev() {
        if let Some(mut item) = removed.remove(id) {
            item.slot = item.slot.filter(|_| !items.iter().any(|i| i.slot == item.slot));
            let place = follower.and_then(|f| items.iter().position(|i| i.id == f)).unwrap_or(items.len());
            items.insert(place, item);
        } else if !items.iter().any(|i| i.id == *id && i.created_at == *at) {
            continue;
        }
        follower = Some(id);
    }
    items
}

/// Merges selected items into one group (oldest first). Nested groups are flattened.
pub fn merge_items(
    items: Vec<HistoryItem>,
    ids: &[String],
    group_id: String,
    now_ms: i64,
) -> Vec<HistoryItem> {
    let mut any_pinned = false;
    let mut parts = Vec::new();
    let mut remaining = Vec::with_capacity(items.len());

    for item in &items {
        if ids.contains(&item.id) {
            if item.pinned {
                any_pinned = true;
            }
            match &item.data {
                ItemData::Group { parts: gparts, .. } => {
                    for p in gparts {
                        let mut clean = p.clone();
                        clean.slot = None;
                        parts.push(clean);
                    }
                }
                _ => {
                    let mut clean = item.clone();
                    clean.slot = None;
                    parts.push(clean);
                }
            }
        } else {
            remaining.push(item.clone());
        }
    }

    if parts.len() < 2 {
        return items;
    }

    parts.sort_by_key(|p| p.created_at);
    let group = HistoryItem {
        id: group_id,
        created_at: now_ms,
        pinned: any_pinned,
        slot: None,
        app: None,
        tag: None,
        data: ItemData::Group { parts, name: None },
    };

    let mut out = Vec::with_capacity(remaining.len() + 1);
    out.push(group);
    out.extend(remaining);
    out
}

/// Takes one part out of a group and returns it to the list ordered by `created_at`.
/// A group left with one part dissolves into that item.
pub fn extract_part(items: Vec<HistoryItem>, group_id: &str, part_id: &str) -> Vec<HistoryItem> {
    let Some(group_idx) = items
        .iter()
        .position(|i| i.id == group_id && matches!(i.data, ItemData::Group { .. }))
    else {
        return items;
    };

    let group = &items[group_idx];
    let ItemData::Group { parts, name } = &group.data else {
        return items;
    };
    let Some(part_idx) = parts.iter().position(|p| p.id == part_id) else {
        return items;
    };

    let group_pinned = group.pinned;
    let keep_pin = |mut p: HistoryItem| {
        p.pinned = group_pinned && p.pinned;
        p
    };

    let extracted = keep_pin(parts[part_idx].clone());
    let rest: Vec<HistoryItem> = parts
        .iter()
        .enumerate()
        .filter(|&(idx, _)| idx != part_idx)
        .map(|(_, p)| p.clone())
        .collect();

    let mut next: Vec<HistoryItem> = items
        .iter()
        .enumerate()
        .map(|(idx, item)| {
            if idx != group_idx {
                return item.clone();
            }
            if rest.len() > 1 {
                HistoryItem {
                    id: group.id.clone(),
                    created_at: group.created_at,
                    pinned: group.pinned,
                    slot: group.slot,
                    app: group.app.clone(),
                    tag: group.tag.clone(),
                    data: ItemData::Group {
                        parts: rest.clone(),
                        name: name.clone(),
                    },
                }
            } else {
                keep_pin(rest[0].clone())
            }
        })
        .collect();

    let pos = next
        .iter()
        .position(|i| i.created_at < extracted.created_at)
        .unwrap_or(next.len());
    next.insert(pos, extracted);
    next
}

/// Replaces a group with its original items at the top of the list.
pub fn split_item(items: Vec<HistoryItem>, group_id: &str) -> Vec<HistoryItem> {
    let Some(group_idx) = items
        .iter()
        .position(|i| i.id == group_id && matches!(i.data, ItemData::Group { .. }))
    else {
        return items;
    };

    let group = &items[group_idx];
    let ItemData::Group { parts, .. } = &group.data else {
        return items;
    };

    let mut out = Vec::with_capacity(items.len() + parts.len() - 1);
    for p in parts {
        let mut restored = p.clone();
        restored.pinned = group.pinned && restored.pinned;
        out.push(restored);
    }
    for (idx, item) in items.into_iter().enumerate() {
        if idx != group_idx {
            out.push(item);
        }
    }
    out
}

/// Gives an item the Alt+`slot` number (1-9), or removes it when `slot` is `None`.
pub fn assign_slot(items: Vec<HistoryItem>, id: &str, slot: Option<u8>) -> Vec<HistoryItem> {
    items
        .into_iter()
        .map(|mut item| {
            if item.id == id {
                item.slot = slot;
                if slot.is_some() {
                    item.pinned = true;
                }
            } else if slot.is_some() && item.slot == slot {
                item.slot = None;
            }
            item
        })
        .collect()
}

/// Pins or unpins an item; unpinning also frees its Alt+N number.
pub fn pin_item(items: Vec<HistoryItem>, id: &str, pinned: bool) -> Vec<HistoryItem> {
    items
        .into_iter()
        .map(|mut item| {
            if item.id == id {
                item.pinned = pinned;
                if !pinned {
                    item.slot = None;
                }
            }
            item
        })
        .collect()
}

/// Sets or clears a quick tag on an item; setting a tag also pins the item.
/// A tag as stored: no surrounding spaces or leading '#', at most 24 characters.
fn clean_tag(tag: &str) -> String {
    tag.trim().trim_start_matches('#').trim().chars().take(24).collect()
}

/// Renames a tag on every item that has it; an empty name removes it. Pins stay as they are,
/// so items a tag pinned are not left to the history limit.
pub fn rename_tag(items: Vec<HistoryItem>, from: &str, to: &str) -> Vec<HistoryItem> {
    let clean = clean_tag(to);
    items
        .into_iter()
        .map(|mut item| {
            if item.tag.as_deref() == Some(from) {
                item.tag = (!clean.is_empty()).then(|| clean.clone());
            }
            item
        })
        .collect()
}

pub fn set_tag(items: Vec<HistoryItem>, id: &str, tag: &str) -> Vec<HistoryItem> {
    let clean = clean_tag(tag);
    items
        .into_iter()
        .map(|mut item| {
            if item.id == id {
                if clean.is_empty() {
                    item.tag = None;
                } else {
                    item.tag = Some(clean.clone());
                    item.pinned = true;
                }
            }
            item
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &str, created_at: i64, pinned: bool) -> HistoryItem {
        HistoryItem {
            id: t.into(),
            created_at,
            pinned,
            slot: None,
            app: None,
            tag: None,
            data: ItemData::Text { text: t.into(), html: None, rtf: None },
        }
    }

    #[test]
    fn renaming_or_removing_a_tag_reaches_every_item_and_keeps_pins() {
        let tagged = |id: &str, tag: Option<&str>| {
            let mut i = text(id, 0, true);
            i.tag = tag.map(Into::into);
            i
        };
        let items = vec![tagged("a", Some("ااا")), tagged("b", Some("ااا")), tagged("c", Some("work"))];
        let renamed = rename_tag(items, "ااا", " #عمل ");
        let tags: Vec<_> = renamed.iter().map(|i| i.tag.as_deref()).collect();
        assert_eq!(tags, vec![Some("عمل"), Some("عمل"), Some("work")]);
        let removed = rename_tag(renamed, "عمل", "");
        assert_eq!(removed.iter().map(|i| i.tag.as_deref()).collect::<Vec<_>>(), vec![None, None, Some("work")]);
        assert!(removed.iter().all(|i| i.pinned));
    }

    #[test]
    fn new_items_go_on_top_and_duplicates_move_keeping_id() {
        let (items, _) = add_item(vec![text("a", 0, false)], text("b", 0, false), HISTORY_LIMIT);
        assert_eq!(items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["b", "a"]);

        let mut dup = text("b", 5, false);
        dup.id = "new".into();
        let (items, _) = add_item(vec![text("a", 0, false), text("b", 0, false)], dup, HISTORY_LIMIT);
        assert_eq!(items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["b", "a"]);
        assert_eq!(items[0].created_at, 5);
    }

    #[test]
    fn the_same_text_copied_again_keeps_its_newest_formatting() {
        let mut first = text("b", 0, true);
        first.data = ItemData::Text { text: "b".into(), html: Some("old".into()), rtf: None };
        let mut again = text("b", 5, false);
        again.id = "new".into();
        again.data = ItemData::Text { text: "b".into(), html: None, rtf: Some("{\\rtf1 b}".into()) };
        let (items, _) = add_item(vec![first], again, HISTORY_LIMIT);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "b");
        assert!(items[0].pinned);
        let ItemData::Text { html, rtf, .. } = &items[0].data else { panic!() };
        assert_eq!(html, &None);
        assert_eq!(rtf.as_deref(), Some("{\\rtf1 b}"));
    }

    #[test]
    fn text_saved_before_formatting_was_kept_still_loads_and_saves_the_same() {
        let old = r#"{"id":"a","createdAt":1,"kind":"text","text":"hi"}"#;
        let item: HistoryItem = serde_json::from_str(old).unwrap();
        assert!(matches!(&item.data, ItemData::Text { html: None, rtf: None, .. }));
        assert_eq!(serde_json::to_value(&item).unwrap(), serde_json::from_str::<serde_json::Value>(r#"{"id":"a","createdAt":1,"pinned":false,"kind":"text","text":"hi"}"#).unwrap());
    }

    #[test]
    fn unpinned_items_capped_and_pinned_kept() {
        let start = vec![text("p", 0, true), text("x", 0, false), text("y", 0, false)];
        let (items, evicted) = add_item(start, text("z", 0, false), 2);
        assert_eq!(items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["z", "p", "x"]);
        assert_eq!(evicted.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["y"]);
    }

    #[test]
    fn clear_keeps_pinned() {
        let (items, evicted) = clear_unpinned(vec![text("a", 0, true), text("b", 0, false), text("c", 0, false)]);
        assert_eq!(items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["a"]);
        assert_eq!(evicted.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["b", "c"]);
    }

    #[test]
    fn merge_and_split_preserve_order_and_pins() {
        let start = vec![text("c", 3, false), text("b", 2, true), text("a", 1, false)];
        let ids = vec!["c".into(), "a".into(), "b".into()];
        let merged = merge_items(start, &ids, "g".into(), 9);
        assert_eq!(merged.len(), 1);
        assert!(merged[0].pinned);
        let ItemData::Group { parts, .. } = &merged[0].data else { panic!() };
        assert_eq!(parts.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec!["a", "b", "c"]);

        let split = split_item(merged.clone(), "g");
        assert_eq!(split.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["a", "b", "c"]);
        assert_eq!(split.iter().map(|i| i.pinned).collect::<Vec<_>>(), vec![false, true, false]);

        let mut unpinned_group = merged[0].clone();
        unpinned_group.pinned = false;
        let unpinned = split_item(vec![unpinned_group], "g");
        assert!(unpinned.iter().all(|i| !i.pinned));
    }

    #[test]
    fn extract_part_places_by_time_and_dissolves_single() {
        let g = HistoryItem {
            id: "g".into(),
            created_at: 9,
            pinned: false,
            slot: None,
            app: None,
            tag: None,
            data: ItemData::Group {
                name: Some("Trip".into()),
                parts: vec![text("a", 1, false), text("b", 4, false), text("c", 6, false)],
            },
        };
        let list = vec![g, text("x", 5, false), text("y", 2, false)];
        let out = extract_part(list.clone(), "g", "b");
        assert_eq!(out.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["g", "x", "b", "y"]);
        let ItemData::Group { parts, name } = &out[0].data else { panic!() };
        assert_eq!(parts.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec!["a", "c"]);
        assert_eq!(name.as_deref(), Some("Trip"));
        assert_eq!(extract_part(list.clone(), "g", "nope"), list);

        let g2 = HistoryItem {
            id: "g".into(),
            created_at: 9,
            pinned: true,
            slot: None,
            app: None,
            tag: None,
            data: ItemData::Group {
                name: None,
                parts: vec![text("a", 1, true), text("b", 4, false)],
            },
        };
        let out2 = extract_part(vec![g2, text("x", 3, false)], "g", "b");
        assert_eq!(out2.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["b", "a", "x"]);
        assert_eq!(out2.iter().map(|i| i.pinned).collect::<Vec<_>>(), vec![false, true, false]);
    }

    #[test]
    fn prune_age_and_slots() {
        let day = 86_400_000i64;
        let now = 100 * day;
        let items = vec![
            text("new", now, false),
            text("old pin", 0, true),
            text("mid", now - 10 * day, false),
            text("old", now - 40 * day, false),
        ];
        assert_eq!(
            prune_items(items.clone(), 2, 0, now).0.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            vec!["new", "old pin", "mid"]
        );
        let (kept, evicted) = prune_items(items.clone(), 1000, 30, now);
        assert_eq!(kept.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["new", "old pin", "mid"]);
        assert_eq!(evicted.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["old"]);
        assert!(prune_items(items, 1000, 0, now).1.is_empty());

        let mut a = text("a", 1, false);
        let mut b = text("b", 2, true);
        b.slot = Some(3);
        let items = assign_slot(vec![a.clone(), b], "a", Some(3));
        assert_eq!(items[0].slot, Some(3));
        assert!(items[0].pinned);
        assert_eq!(items[1].slot, None);
        assert!(items[1].pinned);

        let items = assign_slot(items, "a", None);
        assert_eq!(items[0].slot, None);
        assert!(items[0].pinned);

        let items = assign_slot(items, "b", Some(5));
        assert_eq!(pin_item(items.clone(), "b", true)[1].slot, Some(5));
        assert_eq!(pin_item(items.clone(), "b", false)[1].slot, None);

        a.id = "a".into();
        let merged = merge_items(items, &["a".into(), "b".into()], "g".into(), 10);
        let ItemData::Group { parts, .. } = &merged[0].data else { panic!() };
        assert!(parts.iter().all(|p| p.slot.is_none()));
    }

    #[test]
    fn set_tag_pins_trims_and_clears() {
        let items = vec![text("a", 1, false), text("b", 2, false)];
        let items = set_tag(items, "a", "  ##iban_main  ");
        assert_eq!(items[0].tag.as_deref(), Some("iban_main"));
        assert!(items[0].pinned);
        assert_eq!(items[1].tag, None);

        let long_tag = "x".repeat(40);
        let items = set_tag(items, "a", &long_tag);
        assert_eq!(items[0].tag.as_ref().map(|t| t.chars().count()), Some(24));

        let items = set_tag(items, "a", "   #  ");
        assert_eq!(items[0].tag, None);
        assert!(items[0].pinned);
    }
}
