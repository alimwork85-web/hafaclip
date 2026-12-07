/** Keeps pinned items, plus the newest `limit` unpinned ones under `maxAgeDays` old (0 = no age limit). */
export function pruneItems(items, limit = 1000, maxAgeDays = 0, now = Date.now()) {
  const cutoff = maxAgeDays ? now - maxAgeDays * 86400000 : -Infinity
  let unpinned = 0
  const kept = []
  const evicted = []
  for (const i of items) {
    if (i.pinned || (i.createdAt >= cutoff && ++unpinned <= limit)) kept.push(i)
    else evicted.push(i)
  }
  return { items: kept, evicted }
}
