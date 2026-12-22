// The panel runs in WebView2, which keeps a browser's own shortcuts and right-click menu:
// print, save, find and reload windows, or going "back" to an empty page. None belong here.
const CTRL_CODES = new Set(['KeyP', 'KeyS', 'KeyF', 'KeyG', 'KeyH', 'KeyJ', 'KeyO', 'KeyR', 'KeyU'])
const KEYS = new Set(['F3', 'F5', 'F7', 'BrowserBack', 'BrowserForward', 'BrowserRefresh', 'BrowserSearch'])

/** Whether a key press is one of WebView2's browser shortcuts. Codes, so any keyboard layout matches. */
export const isBrowserKey = (e) =>
  KEYS.has(e.key) ||
  (e.ctrlKey && CTRL_CODES.has(e.code)) ||
  (e.altKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight'))

export function blockBrowserBehavior(win = window) {
  win.addEventListener('keydown', (e) => isBrowserKey(e) && e.preventDefault(), true)
  // Text fields keep their menu (cut, copy, paste); everywhere else it is the browser's.
  win.addEventListener('contextmenu', (e) => e.target.closest?.('input, textarea') || e.preventDefault())
}
