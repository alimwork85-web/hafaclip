/** The edge handle's options and its hot zone (shared by main and renderer). */

/** Handle length as a fraction of the screen height. */
export const HANDLE_LENGTHS = { short: 0.2, medium: 0.4, long: 0.7 }
/** Handle thickness in px. */
export const HANDLE_THICKNESS = { thin: 3, medium: 5, thick: 9 }
/** Space kept between a top or bottom handle and the corner, in % of the screen height. */
const HANDLE_MARGIN = 5
/** Handle gradients, top to bottom. */
/** Panel widths in CSS px; the window is 20px wider to leave room for the shadow. */
export const PANEL_WIDTHS = { narrow: 320, medium: 360, wide: 420 }
// While an image preview is open the window grows by this much toward the screen centre, to hold it beside the panel.
export const PREVIEW_SPACE = 500
// Panel height: the space left above and below it, so medium (~70%) and small (~50%) stay centred on the handle.
export const PANEL_GAPS = { large: '12px', medium: '15vh', small: '25vh' }

/** The panel-height gap; "match" follows the handle's length but never drops below half the screen. */
export function panelGap(height, handleLength) {
  if (height !== 'match') return PANEL_GAPS[height] ?? PANEL_GAPS.large
  const share = Math.max(0.5, HANDLE_LENGTHS[handleLength] ?? HANDLE_LENGTHS.medium)
  return `${Math.round(((1 - share) / 2) * 1000) / 10}vh`
}

/** How far the panel moves up (positive) or down to sit level with a top or bottom handle. */
export function panelShift(gap, position) {
  if (!gap.endsWith('vh') || (position !== 'top' && position !== 'bottom')) return '0px'
  const by = Math.round((parseFloat(gap) - HANDLE_MARGIN) * 10) / 10
  return `${position === 'top' ? by : -by}vh`
}

/** The handle's top, as a fraction of the screen height. */
export function handleTop(length, position) {
  const len = HANDLE_LENGTHS[length] ?? HANDLE_LENGTHS.medium
  if (position === 'top') return HANDLE_MARGIN / 100
  if (position === 'bottom') return 1 - HANDLE_MARGIN / 100 - len
  return (1 - len) / 2
}

export const HANDLE_COLORS = {
  theme: ['var(--accent)', 'color-mix(in srgb, var(--accent) 70%, black)'], // follows the theme's accent
  purple: ['#7c8cff', '#b07cff'],
  blue: ['#3b9eff', '#5b6cf0'],
  green: ['#34d399', '#10b981'],
  yellow: ['#fde047', '#f59e0b'],
  orange: ['#fdba74', '#f97316'],
  red: ['#fb7185', '#e11d48'],
  pink: ['#f9a8d4', '#ec4899'],
  black: ['#4b5563', '#111827'],
  white: ['#ffffff', '#cbd5e1'],
  teal: ['#2dd4bf', '#0f766e'],
  cyan: ['#22d3ee', '#0284c7'],
  gold: ['#fcd34d', '#b45309'],
  crimson: ['#f43f5e', '#881337']
}

/**
 * The handle's CSS background: the colour's own gradient, or, when an ends colour is chosen,
 * that colour at the top and bottom with the main colour in the middle.
 */
export function handleBackground(color, ends) {
  const [a, b] = HANDLE_COLORS[color] ?? HANDLE_COLORS.purple
  const edge = HANDLE_COLORS[ends]?.[0]
  return edge ? `linear-gradient(${edge}, ${a} 35%, ${b} 65%, ${edge})` : `linear-gradient(${a}, ${b})`
}

/** The hot zone matches the handle: its length, and at least 4px wide so a thin handle is still easy to hit. */
export function isInHotZone(x, y, width, height, edge = 'left', length = 'medium', thickness = 'medium', position = 'middle') {
  const fromEdge = edge === 'right' ? width - 1 - x : x
  const top = handleTop(length, position)
  const bottom = top + (HANDLE_LENGTHS[length] ?? HANDLE_LENGTHS.medium)
  return fromEdge <= Math.max(4, HANDLE_THICKNESS[thickness] ?? 0) && y >= height * top && y <= height * bottom
}
