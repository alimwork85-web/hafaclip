import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { AnimatePresence, motion } from 'motion/react'
import { handleBackground, HANDLE_LENGTHS, HANDLE_THICKNESS, handleTop, isInHotZone, panelGap, panelShift, PANEL_WIDTHS } from './hotZone'
import ItemCard from './ItemCard'
import EmojiPanel from './EmojiPanel'
import SettingsPanel, { FONTS, TEXT_FONTS } from './SettingsPanel'
import TabStrip from './TabStrip'
import { CATEGORIES, FILE_SUBCATEGORIES, inCategory } from './categories'
import { normalize } from './normalize'
import { resolveLang, t } from './i18n'
import { fixLayout } from './layout'

// How long "Undo" stays after a deletion; the store waits a little longer (UNDO_FOR in store.rs).
const UNDO_MS = 8000

// Cards drawn at first; the rest come as the list scrolls. More than a tall screen of compact cards.
const FIRST_CARDS = 40

// `q` arrives already normalized.
const matches = (item, q) => {
  if (item.tag && normalize(item.tag).includes(q)) return true
  if (item.kind === 'text') return normalize(item.text).includes(q)
  if (item.kind === 'files') return item.files.some((f) => normalize(f).includes(q))
  if (item.kind === 'group') return normalize(item.name ?? '').includes(q) || item.parts.some((p) => matches(p, q))
  return 'image'.includes(q) || normalize(item.ocrText ?? '').includes(q)
}

export default function App() {
  const [expanded, setExpanded] = useState(false)
  const [settings, setSettings] = useState({ edge: 'left', handleLength: 'medium', handleThickness: 'medium', handleColor: 'theme' })
  const edge = settings.edge
  // navigator.language is Electron's app locale, the same one the main process uses for the tray.
  const lang = resolveLang(settings.language, navigator.language)
  const trRef = useRef(null)
  const tr = (key, ...args) => t(lang, key, ...args)
  trRef.current = tr
  const [items, setItems] = useState([])
  // The image shown large beside the panel (magnifier button or Space); the window widens to hold it.
  const [previewId, setPreviewId] = useState(null)
  const [qrState, setQrState] = useState(null)
  // Only a just-copied item plays the entry animation, not cards remounted by a tab switch or a search.
  const [freshIds, setFreshIds] = useState(() => new Set())
  const newestSeen = useRef(Infinity) // Infinity until the first load, so nothing animates on start
  // A new copy sends one band of light down the handle while the panel is closed; the key restarts it on each copy.
  const [sweep, setSweep] = useState(0)
  const closedNow = useRef(true)
  const [query, setQuery] = useState('')
  const [toast, setToast] = useState(null)
  const toastRef = useRef(null)
  const [update, setUpdate] = useState(null) // newer release found on GitHub; null after "Later"
  const [notices, setNotices] = useState([]) // trouble with the saved files; each stays until dismissed
  const [confirmClear, setConfirmClear] = useState(false)
  const [dropping, setDropping] = useState(false)
  const [selected, setSelected] = useState([])
  // Items left in the paste stack: each Alt+0 pastes the next one, in the order they were picked.
  const [queueLeft, setQueueLeft] = useState(0)
  const [tab, setTab] = useState('all')
  const [fileFilter, setFileFilter] = useState(null)
  const [activeTag, setActiveTag] = useState(null)
  // Back to top: a round button that shows while the list scrolls down past 300px and hides 1.2s after scrolling
  // stops (not while the cursor is on it).
  const listRef = useRef(null)
  const [toTop, setToTop] = useState(false)
  const toTopTimer = useRef(null)
  const lastTop = useRef(0)
  const overToTop = useRef(false)
  const hideToTopSoon = () => {
    clearTimeout(toTopTimer.current)
    toTopTimer.current = setTimeout(() => overToTop.current || setToTop(false), 1200)
  }
  const onListScroll = (e) => {
    const y = e.currentTarget.scrollTop
    if (y > lastTop.current && y > 300) setToTop(true)
    else if (y < 50) setToTop(false)
    lastTop.current = y
    hideToTopSoon()
  }
  useEffect(() => {
    setToTop(false)
    setFileFilter(null)
    setActiveTag(null)
  }, [tab])
  // Only one card is opened with "More" at a time; opening another closes it.
  const [expandedId, setExpandedId] = useState(null)
  // Collapsing pinned items is a per-device view preference; storage may be unavailable, so default to open.
  const [pinnedOpen, setPinnedOpen] = useState(() => {
    try {
      return localStorage.getItem('pinnedOpen') !== 'false'
    } catch {
      return true
    }
  })
  // What the list is doing right now, so only pinning and folding move its cards (deleting has its own fold)
  // (searching or switching tabs swaps them at once). Cleared after the motion.
  const [listMotion, setListMotion] = useState(null)
  const listMotionTimer = useRef(0)
  const moveList = (m) => {
    setListMotion(m)
    clearTimeout(listMotionTimer.current)
    listMotionTimer.current = setTimeout(() => setListMotion(null), 700)
  }
  // A search, tag or file filter: the cards that stay glide to their new places.
  const refilter = (set, v) => (moveList({ filter: true }), set(v))
  // Group headers move with the cards around them.
  const glide = listMotion && (listMotion.pin || listMotion.filter)
  const headMove = { layout: glide ? { duration: 0.28, ease: [0.23, 1, 0.32, 1] } : { duration: 0 } }
  // Another tab: what is under the strip comes in from that tab's side (mirrored in Arabic).
  const lastTab = useRef(tab)
  useLayoutEffect(() => {
    const order = [...CATEGORIES.map((c) => c.id), 'settings']
    const step = Math.sign(order.indexOf(tab) - order.indexOf(lastTab.current))
    lastTab.current = tab
    if (!step) return
    const x = step * (document.documentElement.dir === 'rtl' ? -16 : 16)
    for (let el = document.querySelector('.panel .tabs')?.nextElementSibling; el; el = el.nextElementSibling)
      if (!el.matches('.update-bar, .to-top, .toast'))
        el.animate([{ transform: `translateX(${x}px)`, opacity: 0 }, { transform: 'none', opacity: 1 }], { duration: 200, easing: 'cubic-bezier(0.23, 1, 0.32, 1)' })
  }, [tab])
  const togglePinned = () => {
    const open = !pinnedOpen
    moveList(open ? { unfold: true } : { fold: true })
    // Next frame: the cards first render knowing how to fold or unfold, then the group changes.
    requestAnimationFrame(() => setPinnedOpen(open))
    try {
      localStorage.setItem('pinnedOpen', String(open))
    } catch {
      /* ignore */
    }
  }
  // Set while one of our own cards is dragged, so dropping it back on the panel adds nothing.
  const draggingOut = useRef(false)
  const settingsRef = useRef(settings)
  settingsRef.current = settings

  useEffect(() => {
    const offCursor = window.panel.onCursor((where) => {
      setExpanded(where === 'edge')
      if (where === 'away') setDropping(false)
    })
    const offDragEnd = window.panel.onDragEnd?.(() => {
      draggingOut.current = false
      draggedId.current = null
      setDropTarget(null)
    })
    return () => {
      offCursor()
      offDragEnd?.()
    }
  }, [])

  // The card being dragged from this panel; dropping it on another card merges the two.
  const draggedId = useRef(null)
  const [dropTarget, setDropTarget] = useState(null)
  const groupsOn = settings.groups !== false
  // Turning groups off drops a selection that could only have been merged.
  useEffect(() => {
    if (!groupsOn) setSelected([])
  }, [groupsOn])

  useEffect(() => {
    if (!window.panel.onDragDrop) return
    return window.panel.onDragDrop(async (ev) => {
      if (ev.type === 'leave') {
        setDropping(false)
        setDropTarget(null)
        return
      }
      const dpr = window.devicePixelRatio || 1
      const x = (ev.position?.x ?? 0) / dpr
      const y = (ev.position?.y ?? 0) / dpr
      const hoveredId = document.elementFromPoint(x, y)?.closest?.('.card')?.dataset.id
      const target = settingsRef.current.groups !== false && draggedId.current && hoveredId && hoveredId !== draggedId.current ? hoveredId : null

      if (ev.type === 'enter' || ev.type === 'over') {
        setDropTarget(target)
        if (target) return setDropping(false)
        if (draggingOut.current || draggedId.current) return setDropping(false)
        setDropping(true)
        return
      }

      if (ev.type === 'drop') {
        setDropping(false)
        const dragged = draggedId.current
        draggedId.current = null
        setDropTarget(null)
        if (target) {
          moveList({ merge: [target, dragged] })
          await window.panel.mergeItems([target, dragged])
          return setToast({ text: trRef.current('merged'), tone: 'ok' })
        }
        if (draggingOut.current || dragged) return
        const r = await window.panel.drop(ev.paths ?? [], null)
        setToast(r.ok ? { text: trRef.current('added'), tone: 'ok' } : { text: trRef.current(r.error), tone: 'error' })
      }
    })
  }, [])
  const cardUnder = (e) => {
    const id = e.target.closest?.('.card')?.dataset.id
    return groupsOn && draggedId.current && id && id !== draggedId.current ? id : null
  }

  const onDragOver = (e) => {
    const target = cardUnder(e)
    setDropTarget(target)
    if (target) {
      e.preventDefault()
      e.dataTransfer.dropEffect = 'move'
      return setDropping(false)
    }
    if (draggingOut.current || draggedId.current) return
    e.preventDefault()
    e.dataTransfer.dropEffect = 'copy'
    setDropping(true)
  }

  const onDrop = async (e) => {
    e.preventDefault()
    setDropping(false)
    const target = cardUnder(e)
    const dragged = draggedId.current
    draggedId.current = null
    setDropTarget(null)
    if (target) {
      moveList({ merge: [target, dragged] })
      await window.panel.mergeItems([target, dragged])
      return setToast({ text: tr('merged'), tone: 'ok' })
    }
    // A card dropped back on the panel (not on another card) is not a new item.
    if (draggingOut.current || dragged) return
    // A FileList cannot cross the context bridge; an array of File objects can.
    const r = await window.panel.drop(Array.from(e.dataTransfer.files), e.dataTransfer.getData('text/plain'))
    setToast(r.ok ? { text: tr('added'), tone: 'ok' } : { text: tr(r.error), tone: 'error' })
  }

  useEffect(() => {
    window.panel.getSettings().then(setSettings)
    window.panel.getItems().then((list) => {
      newestSeen.current = Math.max(0, ...list.map((i) => i.createdAt))
      setItems(list)
    })
    const offSettings = window.panel.onSettings(setSettings)
    const offItems = window.panel.onItems((next) => {
      // A copy adds an item, or moves an existing one to the top with a newer createdAt.
      const newer = next.filter((i) => i.createdAt > newestSeen.current)
      if (newer.length) {
        newestSeen.current = Math.max(...newer.map((i) => i.createdAt))
        setFreshIds(new Set(newer.map((i) => i.id)))
        if (closedNow.current && settingsRef.current.handleSweep !== false) setSweep((n) => n + 1)
      }
      setItems(next)
    })
    window.panel.getNotices().then(setNotices)
    const offNotices = window.panel.onNotices(setNotices)
    window.panel.getUpdate().then(setUpdate)
    const offUpdate = window.panel.onUpdate(setUpdate)
    window.panel.getQueue().then(setQueueLeft)
    const offQueue = window.panel.onQueue(setQueueLeft)
    return () => {
      offSettings()
      offItems()
      offNotices()
      offUpdate()
      offQueue()
    }
  }, [])

  // Leaving the panel for the preview (or back) keeps it open. A leave reported outside the window is a stale one
  // Chromium sends when the window shrinks on the right edge; a real exit is caught by the main process's cursor check.
  const leaveTo = (other) => (e) => e.relatedTarget?.closest?.(other) || e.clientX < 0 || e.clientX >= innerWidth || collapse()
  const previewItem = expanded ? items.find((i) => i.id === previewId && i.kind === 'image') : undefined
  const sideOpen = !!previewItem || !!qrState
  useEffect(() => window.panel.setInteractive(expanded), [expanded])
  // Any box that scrolls gets .scrolling until 800ms after its last scroll, which is when its scrollbar shows.
  useEffect(() => {
    const timers = new WeakMap()
    const onScroll = (e) => {
      const el = e.target
      if (!(el instanceof Element)) return
      el.classList.add('scrolling')
      clearTimeout(timers.get(el))
      timers.set(el, setTimeout(() => el.classList.remove('scrolling'), 800))
    }
    document.addEventListener('scroll', onScroll, true)
    return () => document.removeEventListener('scroll', onScroll, true)
  }, [])
  closedNow.current = !expanded
  useEffect(() => {
    if (!expanded) {
      setPreviewId(null)
      setQrState(null)
      if (!listRef.current?.scrollTop) setDrawn({}) // closed at the top: the next copies redraw only the first cards
    } else setSweep(0)
  }, [expanded])
  useEffect(() => window.panel.setPreview(sideOpen), [sideOpen])

  // Pinned: the panel stays open until the pin is clicked again; any real close (Esc, shortcut, edge change) unpins it.
  // Not saved, so every start begins unpinned.
  const [stayOpen, setStayOpen] = useState(false)
  const stayOpenRef = useRef(false)
  stayOpenRef.current = stayOpen
  useEffect(() => window.panel.setStayOpen(stayOpen), [stayOpen])
  useEffect(() => {
    if (!expanded) setStayOpen(false)
  }, [expanded])
  const collapse = () => stayOpenRef.current || setExpanded(false)

  useEffect(() => {
    document.documentElement.lang = lang
    document.documentElement.dir = lang === 'ar' ? 'rtl' : 'ltr'
  }, [lang])

  // Appearance settings live on <html>: theme and density as attributes, font, size and width as CSS variables.
  useEffect(() => {
    document.documentElement.dataset.theme = settings.theme ?? 'dark'
  }, [settings.theme])
  useEffect(() => {
    const root = document.documentElement
    root.dataset.density = settings.density ?? 'comfortable'
    const presetFont = FONTS[settings.font] ?? FONTS.system
    const activeFont = settings.customFont ? `'${settings.customFont}', ${presetFont}` : presetFont
    root.style.setProperty('--font', activeFont)
    root.style.setProperty('--text-font', TEXT_FONTS[settings.textFont] ?? 'inherit')
    root.style.setProperty('--zoom', { small: 0.9, large: 1.12 }[settings.textSize] ?? 1)
    root.style.setProperty('--panel-w', `${PANEL_WIDTHS[settings.panelWidth] ?? PANEL_WIDTHS.medium}px`)
    const gap = panelGap(settings.panelHeight, settings.handleLength)
    root.style.setProperty('--panel-gap', gap)
    root.style.setProperty('--panel-shift', settings.handleHidden ? '0px' : panelShift(gap, settings.handlePosition))
  }, [settings.density, settings.font, settings.customFont, settings.textFont, settings.textSize, settings.panelWidth, settings.panelHeight, settings.handleLength, settings.handlePosition, settings.handleHidden])

  // Keyboard: Esc closes, Alt+1…9 pastes the card given that number (in any tab, search or not), and typing anywhere in a list goes to the search box.
  const searchRef = useRef(null)
  const keys = useRef(null)
  useEffect(() => {
    const onKey = (e) => {
      // Esc and Space close an open image preview first; Space on a focused image card opens it.
      if (e.key === 'Escape') return keys.current.previewOpen ? (setPreviewId(null), setQrState(null)) : setExpanded(false)
      const { items, paste, inList } = keys.current
      if (e.key === ' ' && !e.target.closest?.('input, textarea')) {
        const card = document.activeElement?.closest?.('.card.kind-image')
        if (keys.current.previewOpen || card) {
          e.preventDefault()
          return setPreviewId(keys.current.previewOpen ? null : card.dataset.id)
        }
      }
      // e.code for real keys; e.key as a fallback for input that comes without a scan code.
      const n = e.altKey && !e.ctrlKey && Number(/^Digit([1-9])$/.exec(e.code)?.[1] ?? (/^[1-9]$/.test(e.key) && e.key))
      if (n) {
        e.preventDefault()
        const item = items.find((i) => i.slot === n)
        if (item) paste(item)
        return
      }
      if (!inList) return
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        // ↓ from search goes to the first card; ↑ from the first card goes back to search. Enter on a card pastes it.
        let cards = [...document.querySelectorAll('.list .card')]
        const i = cards.indexOf(document.activeElement)
        if (e.key === 'ArrowDown' && i >= 0 && i === cards.length - 1) {
          keys.current.drawAll()
          cards = [...document.querySelectorAll('.list .card')]
        }
        const next = e.target === searchRef.current ? (e.key === 'ArrowDown' ? cards[0] : null) : i < 0 ? null : e.key === 'ArrowDown' ? cards[i + 1] : (cards[i - 1] ?? searchRef.current)
        if (next) {
          e.preventDefault()
          next.focus()
        }
      } else if (e.key === 'End' && !e.target.closest?.('input, textarea')) {
        keys.current.drawAll() // the browser then scrolls to the real end
      } else if (e.key.length === 1 && !e.ctrlKey && !e.altKey && !e.metaKey && !e.target.closest?.('input, textarea')) {
        searchRef.current?.focus() // focused during keydown, so this key's character lands in the box
      }
    }
    window.addEventListener('keydown', onKey)
    // Alt+1…9 pressed while another window kept focus arrive from the main process.
    const offSlot = window.panel.onSlot((n) => {
      const item = keys.current.items.find((i) => i.slot === n)
      if (item) keys.current.paste(item)
    })
    return () => {
      window.removeEventListener('keydown', onKey)
      offSlot()
    }
  }, [])
  // Opening (by shortcut or hover) puts the cursor in the search box; an old query is selected so typing replaces it.
  useEffect(() => {
    if (expanded && keys.current?.inList) {
      searchRef.current?.focus({ preventScroll: true })
      searchRef.current?.select()
    }
  }, [expanded])

  // Open once the cursor has stayed in the hot zone for the open delay (the main process covers a still cursor).
  const hoverSince = useRef(null)
  // The handle widens a little while the cursor is near it (within 40px of the edge, level with it), before the panel opens.
  const [near, setNear] = useState(false)
  useEffect(() => {
    const offNear = window.panel.onNear?.(setNear)
    const onMove = (e) => {
      const s = settingsRef.current
      if (s.handleHidden) return setNear(false)
      const fromEdge = s.edge === 'right' ? window.innerWidth - 1 - e.clientX : e.clientX
      setNear(fromEdge <= 40 && isInHotZone(s.edge === 'right' ? window.innerWidth - 1 : 0, e.clientY, window.innerWidth, window.innerHeight, s.edge, s.handleLength, s.handleThickness, s.handlePosition))
      if (!isInHotZone(e.clientX, e.clientY, window.innerWidth, window.innerHeight, s.edge, s.handleLength, s.handleThickness, s.handlePosition)) return (hoverSince.current = null)
      hoverSince.current ??= Date.now()
      if (Date.now() - hoverSince.current >= (s.openDelay ?? 0)) setExpanded(true)
    }
    const onLeave = () => setNear(false)
    document.addEventListener('mousemove', onMove)
    document.documentElement.addEventListener('mouseleave', onLeave)
    return () => {
      offNear?.()
      document.removeEventListener('mousemove', onMove)
      document.documentElement.removeEventListener('mouseleave', onLeave)
    }
  }, [])

  useEffect(() => {
    if (!toast) return
    // The toast fades out before it goes; a new toast during the fade cancels it.
    let fade
    const t = setTimeout(() => {
      const el = toastRef.current
      if (!el) return setToast(null)
      fade = el.animate([{ opacity: 0, translate: '-50% 8px' }], { duration: 150, easing: 'cubic-bezier(0.2, 0.8, 0.2, 1)', fill: 'forwards' })
      fade.finished.then(() => setToast(null), () => {})
    }, toast.undo ? UNDO_MS : 1600)
    return () => (clearTimeout(t), fade?.cancel())
  }, [toast])

  useEffect(() => {
    if (!confirmClear) return
    const t = setTimeout(() => setConfirmClear(false), 3000)
    return () => clearTimeout(t)
  }, [confirmClear])

  const updateSettings = async (patch) => {
    // Moving to the other edge slides the window away from the cursor, so close the panel first.
    if (patch.edge && patch.edge !== edge) setExpanded(false)
    setSettings(await window.panel.updateSettings(patch))
  }

  const copy = async (item) => {
    const r = await window.panel.copyItem(item.id)
    setToast(r.ok ? { text: tr('copied'), tone: 'ok' } : { text: tr(r.error), tone: 'error' })
  }

  const paste = async (item) => {
    collapse()
    const r = await window.panel.pasteItem(item.id)
    if (!r.ok) {
      setExpanded(true)
      setToast({ text: tr(r.error), tone: 'error' })
    }
  }

  // The converted text is added as a new item, so the original stays as it was.
  const fixItemLayout = async (item) => {
    const r = await window.panel.drop([], fixLayout(item.text))
    setToast(r.ok ? { text: tr('layoutFixed'), tone: 'ok' } : { text: tr(r.error), tone: 'error' })
  }

  const pasteAs = async (item, convert) => {
    collapse()
    const r = await window.panel.pasteText(convert(item.text))
    if (!r.ok) {
      setExpanded(true)
      setToast({ text: tr(r.error), tone: 'error' })
    }
  }

  const pasteConverted = async (item, mode) => {
    collapse()
    const r = await window.panel.pasteConverted(item.id, mode)
    if (!r.ok) {
      setExpanded(true)
      setToast({ text: tr(r.error), tone: 'error' })
    }
  }

  const pasteOcr = async (item) => {
    collapse()
    const r = await window.panel.pasteOcr(item.id)
    if (!r.ok) {
      setExpanded(true)
      setToast({ text: tr(r.error), tone: 'error' })
    }
  }

  const showQr = async (item) => {
    setPreviewId(null)
    if (qrState?.id === item.id) return setQrState(null)
    const r = await window.panel.qrSvg(item.text)
    if (r.ok) setQrState({ id: item.id, svg: r.svg, text: item.text })
    else setToast({ text: tr(r.error), tone: 'error' })
  }

  const fileAction = async (item, action) => {
    const r = await window.panel.fileAction(item.id, action)
    if (!r.ok) setToast({ text: tr(r.error), tone: 'error' })
    else if (action === 'path') setToast({ text: tr('pathCopied'), tone: 'ok' })
  }

  const pasteEmoji = async (emoji) => {
    collapse()
    const r = await window.panel.pasteEmoji(emoji)
    if (!r.ok) setToast({ text: tr(r.error), tone: 'error' })
  }

  const clear = () => {
    if (!confirmClear) return setConfirmClear(true)
    setConfirmClear(false)
    window.panel.clearHistory()
    setToast({ text: tr('cleared'), tone: 'ok', undo: true })
  }

  const remove = (item) => {
    window.panel.deleteItem(item.id)
    setToast({ text: tr('deleted'), tone: 'ok', undo: true })
  }

  const undo = async () => {
    moveList({ filter: true }) // what comes back fades in, and the others make room
    const r = await window.panel.undoDelete()
    setToast(r.ok ? { text: tr('undone'), tone: 'ok' } : { text: tr(r.error), tone: 'error' })
  }

  const q = normalize(query.trim())
  const fileSubtabs = tab === 'files' ? FILE_SUBCATEGORIES.filter((sub) => items.some((i) => inCategory(i, sub))) : []
  const currentFileFilter = fileFilter && fileSubtabs.includes(fileFilter) ? fileFilter : null
  const activeCat = currentFileFilter ?? tab
  const tags = [...new Set(items.filter((i) => inCategory(i, activeCat) && i.tag).map((i) => i.tag))]
  const currentTag = activeTag && tags.includes(activeTag) ? activeTag : null
  // The chosen tag can be renamed (on every snippet) or removed from all of them, which asks first.
  const [tagDraft, setTagDraft] = useState(null)
  const [confirmUntag, setConfirmUntag] = useState(false)
  useEffect(() => {
    if (!confirmUntag) return
    const t = setTimeout(() => setConfirmUntag(false), 3000)
    return () => clearTimeout(t)
  }, [confirmUntag])
  const renameTag = (to) => {
    const from = currentTag
    setTagDraft(null)
    const clean = to.trim().replace(/^#+/, '').trim().slice(0, 24)
    if (!from || clean === from) return
    window.panel.renameTag(from, clean)
    setActiveTag(clean || null)
  }
  const untag = () => {
    if (!confirmUntag) return setConfirmUntag(true)
    const n = items.filter((i) => i.tag === currentTag).length
    setConfirmUntag(false)
    window.panel.renameTag(currentTag, '')
    setActiveTag(null)
    setToast({ text: tr('tagRemoved', n), tone: 'ok' })
  }
  const visible = items.filter((i) => inCategory(i, activeCat) && (!currentTag || i.tag === currentTag) && (!q || matches(i, q)))
  // Doubling keeps the redraws few on the way down; another tab, search or filter starts over.
  const listKey = JSON.stringify([activeCat, currentTag, q])
  const [drawn, setDrawn] = useState({})
  const limit = drawn.key === listKey ? drawn.count : FIRST_CARDS
  const drawMore = (count = limit * 2) => setDrawn({ key: listKey, count })
  // Numbered cards lead the pinned section in number order; the rest keep their order.
  const pinned = visible.filter((i) => i.pinned).sort((a, b) => (a.slot ?? 10) - (b.slot ?? 10))
  const recent = visible.filter((i) => !i.pinned)
  const pinnedDrawn = pinnedOpen ? pinned.slice(0, limit) : []
  const recentDrawn = recent.slice(0, limit - pinnedDrawn.length)
  const undrawn = (pinnedOpen ? pinned.length : 0) + recent.length > limit
  const endRef = useRef(null)
  useEffect(() => {
    if (!undrawn) return
    const near = new IntersectionObserver(([e]) => e.isIntersecting && drawMore(), { root: listRef.current, rootMargin: '1500px' })
    near.observe(endRef.current)
    return () => near.disconnect()
  }, [undrawn, limit, listKey])
  const inList = tab !== 'settings' && tab !== 'emoji' && !selected.length
  const drawAll = () => undrawn && flushSync(() => drawMore(Infinity))
  keys.current = { items, paste, inList, previewOpen: sideOpen, drawAll }
  // Which card holds each Alt+N number, for the number menu on every card.
  const slots = Object.fromEntries(items.filter((i) => i.slot).map((i) => [i.slot, i]))
  // Items per tab (pinned included); while searching, the open tab shows "matches of total".
  const counts = Object.fromEntries(
    CATEGORIES.filter((c) => c.id !== 'emoji').map((c) => {
      const total = items.filter((i) => inCategory(i, c.id)).length
      return [c.id, q && c.id === tab ? tr('of', visible.length, total) : total]
    })
  )

  // Ctrl+click starts a selection; while one exists, plain clicks keep adding to it.
  const toggleSelect = (id) => setSelected((s) => (s.includes(id) ? s.filter((x) => x !== id) : [...s, id]))
  const merge = async () => {
    moveList({ merge: selected })
    await window.panel.mergeItems(selected)
    setSelected([])
    setToast({ text: tr('merged'), tone: 'ok' })
  }
  // Pastes the first picked item now; Alt+0 then pastes the others one by one, in the order they were picked.
  const pasteInOrder = async () => {
    const ids = selected
    setSelected([])
    collapse()
    const r = await window.panel.startQueue(ids)
    if (!r.ok) {
      setExpanded(true)
      setToast({ text: tr(r.error), tone: 'error' })
    }
  }

  const card = (item) => (
    <ItemCard
      key={item.id}
      number={item.slot ?? 0}
      slots={slots}
      onSetSlot={(slot) => {
        const holder = slot && slots[slot]
        window.panel.setSlot(item.id, slot)
        if (holder && holder.id !== item.id) setToast({ text: tr('slotMoved', slot), tone: 'ok' })
      }}
      lang={lang}
      item={item}
      selected={selected.includes(item.id)}
      dropTarget={dropTarget === item.id}
      expanded={expandedId === item.id}
      fresh={freshIds.has(item.id)}
      onCopiedPart={() => setToast({ text: tr('copiedPart'), tone: 'ok' })}
      onToggleExpand={() => setExpandedId(expandedId === item.id ? null : item.id)}
      onClick={(e) => (groupsOn && (e.ctrlKey || selected.length) ? toggleSelect(item.id) : settings.pasteOnClick ? paste(item) : copy(item))}
      pasteOnClick={!!settings.pasteOnClick}
      onSetTag={(tag) => window.panel.setTag(item.id, tag)}
      onFilterTag={(tag) => refilter(setActiveTag, (cur) => (cur === tag ? null : tag))}
      groupsOn={groupsOn}
      onSplit={() => window.panel.splitItem(item.id)}
      onFixLayout={() => fixItemLayout(item)}
      onPasteAs={(convert) => pasteAs(item, convert)}
      onPasteConverted={(mode) => pasteConverted(item, mode)}
      onPasteOcr={() => pasteOcr(item)}
      onQr={() => showQr(item)}
      onFileAction={(a) => fileAction(item, a)}
      onPreview={() => (setQrState(null), setPreviewId(previewId === item.id ? null : item.id))}
      onPaste={() => paste(item)}
      onPastePart={async (partId) => {
        collapse()
        const r = await window.panel.pastePart(item.id, partId)
        if (!r.ok) {
          setExpanded(true)
          setToast({ text: tr(r.error), tone: 'error' })
        }
      }}
      onRename={(name) => window.panel.renameGroup(item.id, name)}
      onExtractPart={(partId) => window.panel.extractPart(item.id, partId)}
      onPin={() => (moveList({ pin: item.id, folded: !item.pinned && !pinnedOpen }), window.panel.pinItem(item.id, !item.pinned))}
      onDelete={() => remove(item)}
      listMotion={listMotion}
      onDragOut={(asFile) => window.panel.startDrag(item.id, asFile)}
    />
  )

  return (
    <div className={`app edge-${edge}${expanded ? ' expanded' : near ? ' near' : ''}`}>
      {!settings.handleHidden && <div
        className="handle"
        style={{
          '--handle-top': `${handleTop(settings.handleLength, settings.handlePosition) * 100}vh`,
          '--handle-bg': handleBackground(settings.handleColor, settings.handleEndsColor),
          '--handle-h': `${(HANDLE_LENGTHS[settings.handleLength] ?? 0.4) * 100}vh`,
          '--handle-w': `${HANDLE_THICKNESS[settings.handleThickness] ?? 5}px`
        }}
      >
        {sweep > 0 && !expanded && <span key={sweep} className="handle-sweep" onAnimationEnd={() => setSweep(0)} />}
      </div>}
      <aside
        className={`panel${dropping ? ' dropping' : ''}`}
        data-drop={tr('dropToAdd')}
        onMouseLeave={leaveTo('.preview')}
        onDragOver={onDragOver}
        onDragLeave={() => (setDropping(false), setDropTarget(null))}
        onDrop={onDrop}
        onDragStart={(e) => {
          draggedId.current = e.target.closest?.('.card')?.dataset.id ?? null
          // Native drags (images, files) cancel the HTML drag and never fire dragend, so only flag text drags.
          if (!e.defaultPrevented) draggingOut.current = true
        }}
        onDragEnd={() => {
          draggingOut.current = false
          draggedId.current = null
        }}
        // No mouse events reach the page during an OS drag, so the first one after it means the drag is over.
        onMouseMove={() => draggedId.current && !draggingOut.current && ((draggedId.current = null), setDropTarget(null))}
      >
        <header>
          {/* The app icon (handle and card); at 16px it drops the card's lines, as the tray icon does. */}
          <svg className="mark" viewBox="0 0 256 256" width="16" height="16" aria-hidden="true">
            <rect width="256" height="256" rx="56" fill="#0F766E" />
            <rect x="44" y="56" width="28" height="144" rx="14" fill="#fff" />
            <rect x="92" y="68" width="120" height="120" rx="22" fill="#fff" />
          </svg>
          <h1>{tr('clipboard')}</h1>
          <button
            className={`gear keep-open${stayOpen ? ' active' : ''}`}
            title={tr(stayOpen ? 'keepOpenOn' : 'keepOpen')}
            aria-label={tr('keepOpen')}
            aria-pressed={stayOpen}
            onClick={() => setStayOpen(!stayOpen)}
          >
            {/* Padlock: open while the panel hides on mouse-away, closed while it is kept open. */}
            <svg viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <rect x="5" y="11" width="14" height="10" rx="2" />
              <path d={stayOpen ? 'M8 11V7a4 4 0 0 1 8 0v4' : 'M8 11V7a4 4 0 0 1 7.75-1.4'} />
            </svg>
          </button>
          <button
            className={`gear${tab === 'settings' ? ' active' : ''}`}
            title={tr('settings')}
            aria-label={tr('settings')}
            aria-pressed={tab === 'settings'}
            onClick={() => setTab(tab === 'settings' ? 'all' : 'settings')}
          >
            <svg viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <circle cx="12" cy="12" r="3" />
              <path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" />
            </svg>
          </button>
        </header>
        <TabStrip lang={lang} tab={tab} onPick={setTab} counts={counts} />
        {/* One at a time: two would leave a short panel no room for the list. */}
        {notices.slice(0, 1).map((n) => (
          <div key={n} className="toolbar selection-bar update-bar notice-bar" role="alert">
            <span>{tr(n)}</span>
            <button onClick={() => (setNotices(notices.filter((x) => x !== n)), window.panel.dismissNotice(n))}>{tr('close')}</button>
          </div>
        ))}
        {update && settings.checkUpdates !== false && (
          <div className="toolbar selection-bar update-bar" role="status">
            <span>{tr('updateAvailable', update)}</span>
            <button className="primary" onClick={() => window.panel.openReleases()}>{tr('download')}</button>
            <button onClick={() => setUpdate(null)}>{tr('later')}</button>
          </div>
        )}
        {queueLeft > 0 && (
          <div className="toolbar selection-bar update-bar" role="status">
            <span>{tr('queueLeft', queueLeft)}</span>
            <button onClick={() => window.panel.cancelQueue()}>{tr('cancel')}</button>
          </div>
        )}
        {tab === 'settings' ? (
          <SettingsPanel lang={lang} settings={settings} items={items} onChange={updateSettings} heldOpen={stayOpen} onHoldOpen={setStayOpen} />
        ) : tab === 'emoji' ? (
          <EmojiPanel lang={lang} onPick={pasteEmoji} />
        ) : (
        <>
        {selected.length > 0 ? (
          <motion.div className="toolbar selection-bar" role="toolbar" aria-label={tr('selection')} initial={{ y: 10, opacity: 0 }} animate={{ y: 0, opacity: 1 }} transition={{ duration: 0.2, ease: [0.23, 1, 0.32, 1] }}>
            <motion.span key={selected.length} initial={{ y: -5, opacity: 0 }} animate={{ y: 0, opacity: 1 }} transition={{ duration: 0.16 }}>{tr('selected', selected.length)}</motion.span>
            <button className="primary" onClick={merge} disabled={selected.length < 2}>{tr('merge')}</button>
            <button onClick={pasteInOrder} disabled={selected.length < 2} title={tr('pasteInOrderTitle')}>{tr('pasteInOrder')}</button>
            <button onClick={() => setSelected([])}>{tr('cancel')}</button>
          </motion.div>
        ) : (
        <div className="toolbar">
          <input
            ref={searchRef}
            className="search"
            type="search"
            dir="auto"
            placeholder={tr('search')}
            aria-label={tr('searchHistory')}
            value={query}
            onChange={(e) => refilter(setQuery, e.target.value)}
          />
          {/* Clear empties the whole history (not just this tab), so it depends on all items. */}
          <button
            className={`clear${confirmClear ? ' confirm' : ''}`}
            title={tr('clearTitle')}
            onClick={clear}
            disabled={!items.some((i) => !i.pinned) && !confirmClear}
          >
            {confirmClear ? tr('confirm') : tr('clearAll')}
          </button>
        </div>
        )}
        {tab === 'files' && fileSubtabs.length > 0 && !selected.length && (
          <div className="tag-bar" role="toolbar" aria-label={tr('cat.files')}>
            <button className={!currentFileFilter ? 'active' : ''} onClick={() => refilter(setFileFilter, null)}>
              {tr('allTags')}
            </button>
            {fileSubtabs.map((sub) => (
              <button
                key={sub}
                className={currentFileFilter === sub ? 'active' : ''}
                onClick={() => refilter(setFileFilter, currentFileFilter === sub ? null : sub)}
              >
                {tr(`cat.${sub}`)} · {items.filter((i) => inCategory(i, sub)).length}
              </button>
            ))}
          </div>
        )}
        {tags.length > 0 && !selected.length && (
          <div className="tag-bar" role="toolbar" aria-label={tr('tagItem')}>
            <button className={!currentTag ? 'active' : ''} onClick={() => refilter(setActiveTag, null)}>
              {tr('allTags')}
            </button>
            {tags.map((tag) =>
              currentTag === tag && tagDraft !== null ? (
                <input
                  key={tag}
                  className="tag-rename"
                  dir="auto"
                  autoFocus
                  maxLength={24}
                  value={tagDraft}
                  aria-label={tr('renameTag')}
                  onChange={(e) => setTagDraft(e.target.value)}
                  onKeyDown={(e) => {
                    e.stopPropagation()
                    if (e.key === 'Enter') renameTag(tagDraft)
                    else if (e.key === 'Escape') setTagDraft(null)
                  }}
                  onBlur={() => renameTag(tagDraft)}
                />
              ) : (
                <span key={tag} className={`tag-chip${currentTag === tag ? ' chosen' : ''}`}>
                  <button dir="auto" className={currentTag === tag ? 'active' : ''} onClick={() => (setConfirmUntag(false), refilter(setActiveTag, currentTag === tag ? null : tag))}>
                    #{tag}
                  </button>
                  {currentTag === tag && (
                    <>
                      <button className="tag-tool" title={tr('renameTag')} aria-label={tr('renameTag')} onClick={() => (setConfirmUntag(false), setTagDraft(tag))}>
                        <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                          <path d="M4 20h4L19 9l-4-4L4 16zM13 7l4 4" />
                        </svg>
                      </button>
                      <button className={`tag-tool${confirmUntag ? ' confirm' : ''}`} title={tr('removeTag')} aria-label={tr('removeTag')} onClick={untag}>
                        {confirmUntag ? (
                          tr('confirm')
                        ) : (
                          <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" aria-hidden="true">
                            <path d="M6 6l12 12M18 6L6 18" />
                          </svg>
                        )}
                      </button>
                    </>
                  )}
                </span>
              )
            )}
          </div>
        )}
        {visible.length ? (
          <ul
            ref={listRef}
            className="list"
            onScroll={onListScroll}
            onAnimationEnd={(e) => {
              const id = e.animationName === 'card-in' && e.target.dataset.id
              if (id) setFreshIds((s) => new Set([...s].filter((x) => x !== id)))
            }}
          >
            <AnimatePresence initial={false} custom={listMotion}>
            {pinned.length > 0 && (
              <motion.li key="pinned-head" className="group group-toggle" layout="position" transition={headMove}>
                <button aria-expanded={pinnedOpen} title={pinnedOpen ? tr('hidePinned') : tr('showPinned')} onClick={togglePinned}>
                  <span>{tr('pinned')} · {pinned.length}</span>
                  <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                    <path d="M6 9l6 6 6-6" />
                  </svg>
                </button>
              </motion.li>
            )}
            {pinnedDrawn.map(card)}
            {pinned.length > 0 && recentDrawn.length > 0 && <motion.li key="recent-head" className="group" layout="position" transition={headMove}>{tr('recent')} · {recent.length}</motion.li>}
            {recentDrawn.map(card)}
            </AnimatePresence>
            {undrawn && <li ref={endRef} aria-hidden="true" />}
          </ul>
        ) : (
          <div className="empty">
            {/* The edge handle and a card, as in the app icon; flipped when the handle is on the right edge. */}
            <svg className="empty-art" viewBox="0 0 64 64" width="56" height="56" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true" style={edge === 'right' ? { scale: '-1 1' } : undefined}>
              <rect x="9" y="12" width="8" height="40" rx="4" />
              <rect x="25" y="16" width="30" height="32" rx="6" />
              <path d="M32 27h16M32 35h9" />
            </svg>
            <p>{q ? tr('noMatches') : tab === 'all' ? tr('nothingYet') : tr('noneInTab', tr(`cat.${tab}`))}</p>
            <small>{q ? tr('tryAnother') : tr('willShow')}</small>
            {!q && settings.shortcut && (
              <small className="empty-keys">
                {tr('openAnytime')}{' '}
                <span className="keys-list" dir="ltr">
                  {settings.shortcut.split('+').map((k, i) => (
                    <span key={k}>
                      {i > 0 && '+ '}
                      <kbd>{{ Control: 'Ctrl', Super: 'Win' }[k] ?? k}</kbd>
                    </span>
                  ))}
                </span>
              </small>
            )}
          </div>
        )}
        </>
        )}
        <button
          className={`to-top${toTop && expanded && !toast ? ' show' : ''}`}
          title={tr('backToTop')}
          aria-label={tr('backToTop')}
          tabIndex={toTop ? 0 : -1}
          onMouseEnter={() => (overToTop.current = true)}
          onMouseLeave={() => ((overToTop.current = false), hideToTopSoon())}
          onClick={() => {
            listRef.current?.scrollTo({ top: 0, behavior: 'smooth' })
            setToTop(false)
          }}
        >
          <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
            <path d="M12 19V5M6 11l6-6 6 6" />
          </svg>
        </button>
        {toast && <div ref={toastRef} className={`toast ${toast.tone}`} role="status">
            {toast.tone === 'ok' && (
              <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                <path d="M5 12l5 5L20 7" />
              </svg>
            )}
            {toast.text}
            {toast.undo && <button onClick={undo}>{tr('undo')}</button>}
          </div>}
      </aside>
      {previewItem && (
        // Clicking around the image closes it; leaving it for anywhere but the panel closes the panel too.
        <div className="preview" onClick={() => setPreviewId(null)} onMouseLeave={leaveTo('.panel')}>
          <figure className="preview-card" onClick={(e) => e.stopPropagation()}>
            <img src={window.panel?.imageUrl?.(previewItem.image) ?? `http://clip.localhost/image/${previewItem.image}`} alt={tr('imageAlt', previewItem.width, previewItem.height)} title={tr('copy')} onClick={() => copy(previewItem)} />
            <figcaption className="selection-bar preview-bar">
              <span dir="ltr">{previewItem.width}×{previewItem.height}</span>
              <button className="primary" onClick={() => copy(previewItem)}>{tr('copy')}</button>
              <button onClick={() => setPreviewId(null)}>{tr('close')}</button>
            </figcaption>
          </figure>
        </div>
      )}
      {!previewItem && qrState && (
        <div className="preview" onClick={() => setQrState(null)} onMouseLeave={leaveTo('.panel')}>
          <figure className="preview-card qr-card" onClick={(e) => e.stopPropagation()}>
            <div className="qr-box" dangerouslySetInnerHTML={{ __html: qrState.svg }} />
            <p className="qr-text" dir="auto">{qrState.text}</p>
            <figcaption className="selection-bar preview-bar">
              <span>{tr('qrHint')}</span>
              <button onClick={() => setQrState(null)}>{tr('close')}</button>
            </figcaption>
          </figure>
        </div>
      )}
    </div>
  )
}
