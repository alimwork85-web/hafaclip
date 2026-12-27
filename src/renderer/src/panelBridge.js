import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'

function subscribe(event, cb) {
  let active = true
  let unlisten = null
  listen(event, (e) => cb(e.payload)).then((fn) => {
    if (active) unlisten = fn
    else fn()
  })
  return () => {
    active = false
    unlisten?.()
  }
}

function applyAccentShades(shades) {
  const root = document.documentElement
  if (shades?.light && shades?.dark) {
    root.style.setProperty('--win-accent-light', shades.light)
    root.style.setProperty('--win-accent-dark', shades.dark)
  } else {
    root.style.removeProperty('--win-accent-light')
    root.style.removeProperty('--win-accent-dark')
  }
}

invoke('accent_get').then(applyAccentShades).catch(() => {})
listen('accent:changed', (e) => applyAccentShades(e.payload)).catch(() => {})

if (!window.panel) {
  window.panel = {
    setInteractive: (on) => {
      invoke('panel_set_interactive', { on: !!on }).catch(() => {})
    },
    setPreview: (on) => {
      invoke('panel_set_preview', { on: !!on }).catch(() => {})
    },
    setStayOpen: (on) => {
      invoke('panel_set_stay_open', { on: !!on }).catch(() => {})
    },
    getSettings: () => invoke('settings_get'),
    updateSettings: (patch) => invoke('settings_set', { patch }),
    setShortcut: (accelerator) => invoke('shortcut_set', { accelerator }),
    onSettings: (cb) => subscribe('settings:changed', cb),
    getItems: () => invoke('items_get'),
    getNotices: () => invoke('notices_get'),
    onNotices: (cb) => subscribe('notices:changed', cb),
    dismissNotice: (notice) => invoke('notice_dismiss', { notice }),
    ocrLanguages: () => invoke('ocr_languages'),
    systemFonts: () => invoke('system_fonts'),
    getUpdate: () => invoke('update_get'),
    openReleases: () => invoke('update_open'),
    openDataFolder: () => invoke('data_open'),
    exportBackup: () => invoke('backup_export'),
    openBackup: () => invoke('backup_open'),
    applyBackup: (replace) => invoke('backup_apply', { replace }),
    cancelBackup: () => invoke('backup_cancel'),
    copyDiagnostics: () => invoke('app_diagnostics'),
    onSlot: (cb) => subscribe('slot:paste', cb),
    onUpdate: (cb) => subscribe('update:available', cb),
    copyItem: (id) => invoke('items_copy', { id }),
    pasteItem: (id) => invoke('items_paste', { id }),
    pinItem: (id, pinned) => invoke('items_pin', { id, pinned }),
    setSlot: (id, slot) => invoke('items_slot', { id, slot }),
    setTag: (id, tag) => invoke('items_tag', { id, tag }),
    renameTag: (from, to) => invoke('items_rename_tag', { from, to }),
    pastePart: (id, partId) => invoke('items_paste_part', { id, partId }),
    renameGroup: (id, name) => invoke('items_rename', { id, name }),
    extractPart: (id, partId) => invoke('items_extract', { id, partId }),
    deleteItem: (id) => invoke('items_delete', { id }),
    undoDelete: () => invoke('items_undo'),
    clearHistory: () => invoke('items_clear'),
    mergeItems: (ids) => invoke('items_merge', { ids }),
    startQueue: (ids) => invoke('queue_start', { ids }),
    cancelQueue: () => invoke('queue_cancel'),
    getQueue: () => invoke('queue_get'),
    onQueue: (cb) => subscribe('queue:changed', cb),
    pasteEmoji: (text) => invoke('emoji_paste', { text }),
    pasteText: (text) => invoke('text_paste', { text }),
    pasteOcr: (id) => invoke('items_paste_ocr', { id }),
    qrSvg: (text) => invoke('qr_svg', { text }),
    pasteConverted: (id, mode) => invoke('items_paste_converted', { id, mode }),
    fileAction: (id, action) => invoke('files_action', { id, action }),
    splitItem: (id) => invoke('items_split', { id }),
    startDrag: (id, asFile) => {
      invoke('items_drag', { id, asFile: asFile === true }).catch(() => {})
    },
    drop: (files, text) =>
      invoke('items_drop', {
        paths: Array.isArray(files) ? files.filter((f) => typeof f === 'string') : [],
        text: typeof text === 'string' ? text : null
      }),
    onCursor: (cb) => {
      const offEdge = subscribe('cursor:edge', () => cb('edge'))
      const offAway = subscribe('cursor:away', () => cb('away'))
      return () => {
        offEdge()
        offAway()
      }
    },
    onNear: (cb) => subscribe('cursor:near', cb),
    onItems: (cb) => subscribe('items:changed', cb),
    onDragEnd: (cb) => subscribe('drag:ended', cb),
    onDragDrop: (cb) => {
      let active = true
      let unlisten = null
      getCurrentWebview()
        .onDragDropEvent((event) => cb(event.payload))
        .then((fn) => {
          if (active) unlisten = fn
          else fn()
        })
        .catch(() => {})
      return () => {
        active = false
        unlisten?.()
      }
    },
    imageUrl: (name) => `http://clip.localhost/image/${name}`
  }
}
