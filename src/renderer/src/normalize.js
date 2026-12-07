/** Drops Arabic tashkeel, superscript alef and tatweel. */
export const removeDiacritics = (s) => s.replace(/[ً-ٰٟـ]/g, '') // stops before the digits at U+0660

/** Turns Arabic-Indic (٠-٩) and Persian (۰-۹) digits into 0-9. */
export const westernDigits = (s) => s.replace(/[٠-٩۰-۹]/g, (d) => String(d.charCodeAt(0) & 0xf)) // both ranges end in 0-9 (U+0660, U+06F0)

/**
 * Search-only normalization, so typing without diacritics or hamza still finds Arabic text.
 * Stored text is never changed; both sides of a comparison go through this.
 */
export function normalize(s) {
  return removeDiacritics(s.toLowerCase())
    .replace(/[أإآٱ]/g, 'ا')
    .replace(/ى/g, 'ي')
    .replace(/ة/g, 'ه')
}

const TRACKING_PARAMS = new Set([
  'fbclid',
  'gclid',
  'dclid',
  'gbraid',
  'wbraid',
  'msclkid',
  'igshid',
  'igsh',
  'mc_cid',
  'mc_eid',
  'si',
  'ref',
  'ref_src',
  'ref_url',
  'spm',
  'yclid',
  '_hsenc',
  '_hsmi',
  'mkt_tok',
  'srsltid',
  'vero_id',
  'share_id',
  'tt_from',
  'is_from_webapp',
  'sender_device'
])

/** Strips common tracking parameters from a URL; returns the original string if not a URL or nothing changed. */
export function cleanUrl(s) {
  const trimmed = s.trim()
  if (!/^(https?:\/\/|www\.)\S+$/i.test(trimmed)) return s
  const bareWww = /^www\./i.test(trimmed)
  try {
    const u = new URL(bareWww ? `https://${trimmed}` : trimmed)
    let removed = false
    for (const key of [...u.searchParams.keys()]) {
      const lower = key.toLowerCase()
      if (lower.startsWith('utm_') || TRACKING_PARAMS.has(lower)) {
        u.searchParams.delete(key)
        removed = true
      }
    }
    if (!removed) return s
    const out = u.toString()
    return bareWww ? out.replace(/^https:\/\//i, '') : out
  } catch {
    return s
  }
}

/** Trims and collapses repeated whitespace/newlines into single spaces. */
export const cleanWhitespace = (s) => s.trim().replace(/\s+/g, ' ')
