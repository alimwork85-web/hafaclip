import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { HANDLE_COLORS, handleBackground, PANEL_WIDTHS } from './hotZone'
import { t } from './i18n'
import { pruneItems } from './prune'
import { version } from '../../../package.json'

const DELAYS = { 0: 'instant', 300: 'short', 600: 'long' }
// Theme circles: half the theme's background, half its accent (Light and Dark take the Windows accent, as in styles.css).
const THEME_PREVIEW = {
  light: ['rgb(248, 249, 252)', 'var(--win-accent-light, #0f766e)'],
  dark: ['rgb(22, 24, 31)', 'var(--win-accent-dark, #2dd4bf)'],
  oled: ['#000000', 'var(--win-accent-dark, #2dd4bf)'],
  slate: ['rgb(26, 32, 44)', '#818cf8'],
  paper: ['rgb(250, 248, 244)', '#2563eb'],
  ocean: ['rgb(12, 27, 42)', '#38bdf8'],
  forest: ['rgb(14, 30, 24)', '#34d399'],
  sand: ['rgb(250, 245, 236)', '#c2410c'],
  rose: ['rgb(253, 246, 249)', '#db2777'],
  iris: ['rgb(24, 18, 38)', '#a78bfa'],
  ember: ['rgb(30, 18, 14)', '#fb923c']
}
// A lit orb: a highlight at the top, the accent glowing from below, on the theme's background.
const orb = (bg, accent) =>
  `radial-gradient(circle at 32% 26%, rgba(255, 255, 255, 0.75), transparent 34%), radial-gradient(circle at 68% 76%, ${accent}, transparent 72%), ${bg}`
// The font names show in their own font, so the choice previews itself.
// The font of copied text in cards; 'interface' follows the Font setting.
export const TEXT_FONTS = {
  naskh: "'Noto Naskh Arabic', var(--font)",
  mono: "'Cascadia Mono', 'Consolas', var(--font)"
}
export const FONTS = {
  system: "'Segoe UI Variable', 'Segoe UI', sans-serif",
  plex: "'IBM Plex Sans Arabic', 'Segoe UI', sans-serif",
  cairo: "'Cairo', 'Segoe UI', sans-serif",
  tajawal: "'Tajawal', 'Segoe UI', sans-serif"
}

function Choice({ lang, label, value, options, onPick, labelOf = (o) => t(lang, `opt.${o}`), styleOf }) {
  const box = useRef(null)
  const [pill, setPill] = useState(null)
  // The accent pill slides to the picked option; re-measured when fonts or the language change the widths.
  useLayoutEffect(() => {
    const measure = () => {
      const b = box.current?.querySelector('button.active')
      setPill((p) => (b ? { x: b.offsetLeft, w: b.offsetWidth, ready: p !== null } : null))
    }
    measure()
    const ro = new ResizeObserver(measure)
    ro.observe(box.current)
    return () => ro.disconnect()
  }, [value, lang])
  return (
    <div className="setting">
      <span className="setting-label">{label}</span>
      <div ref={box} className={`segmented${pill ? ' sliding' : ''}`} role="group" aria-label={label}>
        {pill && <span className={`seg-pill${pill.ready ? ' ready' : ''}`} style={{ width: pill.w, translate: `${pill.x}px 0` }} aria-hidden="true" />}
        {options.map((o) => (
          <button key={o} className={o === value ? 'active' : ''} aria-pressed={o === value} style={styleOf?.(o)} onClick={() => onPick(o)}>
            {labelOf(o)}
          </button>
        ))}
      </div>
    </div>
  )
}

/** An on/off setting as a switch; a missing value counts as on, as the settings default to true. */
function Toggle({ label, on, onFlip }) {
  return (
    <div className="setting">
      <span className="setting-label">{label}</span>
      <button className="switch" role="switch" aria-checked={on} aria-label={label} onClick={() => onFlip(!on)} />
    </div>
  )
}

/** "Control+Alt+E" from a key press, or null for keys a shortcut cannot use (or a lone modifier). */
function acceleratorOf(e) {
  const key = /^Key[A-Z]$/.test(e.code) ? e.code.slice(3) : /^Digit\d$/.test(e.code) ? e.code.slice(5) : /^F\d{1,2}$/.test(e.code) || e.code === 'Space' ? e.code : null
  if (!key) return null
  return [e.ctrlKey && 'Control', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Super', key].filter(Boolean).join('+')
}

function ShortcutSetting({ lang, shortcut }) {
  const [recording, setRecording] = useState(false)
  const [error, setError] = useState('')
  useEffect(() => {
    if (!recording) return
    const onKey = async (e) => {
      e.preventDefault()
      e.stopPropagation() // Esc here cancels recording instead of closing the panel
      if (e.key === 'Escape') return setRecording(false)
      const accelerator = acceleratorOf(e)
      if (!accelerator) return
      setRecording(false)
      const r = await window.panel.setShortcut(accelerator)
      setError(r.ok ? '' : t(lang, r.error))
    }
    window.addEventListener('keydown', onKey, true)
    return () => window.removeEventListener('keydown', onKey, true)
  }, [recording, lang])

  return (
    <>
      <div className="setting">
        <span className="setting-label">{t(lang, 'openWithKeyboard')}</span>
        <span className="keys">
          {recording ? (
            t(lang, 'pressKeys')
          ) : (
            <span className="keys-list" dir="ltr">
              {shortcut.split('+').map((k, i) => (
                <span key={k}>
                  {i > 0 && '+ '}
                  <kbd>{{ Control: 'Ctrl', Super: 'Win' }[k] ?? k}</kbd>
                </span>
              ))}
            </span>
          )}
          {!recording && <button onClick={() => (setError(''), setRecording(true))}>{t(lang, 'change')}</button>}
        </span>
      </div>
      {error && <p className="settings-note" role="alert">{error}</p>}
    </>
  )
}

/** Export and import of one backup file. `onHoldOpen` keeps the panel open while the file window or a choice is up. */
function BackupSetting({ lang, count, heldOpen, onHoldOpen }) {
  const [busy, setBusy] = useState(false)
  const [found, setFound] = useState(null) // a checked file waiting for merge, replace or cancel
  const [sure, setSure] = useState(false) // replacing takes a second click
  const [note, setNote] = useState(null)
  const choice = useRef(null)
  useEffect(() => {
    choice.current?.scrollIntoView({ block: 'nearest' }) // braces: it returns a promise, which React would take for a cleanup
  }, [found, sure])
  const letGo = useRef(null)
  const before = useRef(null) // whether the user had the panel locked open; null while we do not hold it
  const release = () => {
    clearTimeout(letGo.current)
    if (before.current !== null) onHoldOpen(before.current)
    before.current = null
  }
  useEffect(() => () => {
    release()
    window.panel.cancelBackup()
  }, [])

  const run = async (action) => {
    clearTimeout(letGo.current)
    setNote(null)
    setBusy(true)
    before.current ??= heldOpen
    onHoldOpen(true)
    const r = await action().catch(() => ({ ok: false, error: 'Something went wrong' }))
    setBusy(false)
    return r
  }
  // The cursor is wherever the file window was, so the panel stays a moment for its message to be read.
  const finish = (text, error = false) => {
    setFound(null)
    setSure(false)
    if (text) setNote({ text, error })
    letGo.current = setTimeout(release, text ? 5000 : 0)
  }
  const exportFile = async () => {
    const r = await run(window.panel.exportBackup)
    if (!r.ok) return finish(t(lang, r.error), true)
    finish(r.cancelled ? null : t(lang, 'backupSaved', r.count))
  }
  const importFile = async () => {
    const r = await run(window.panel.openBackup)
    if (!r.ok) return finish(t(lang, r.error), true)
    if (r.cancelled) return finish(null)
    setFound(r)
  }
  const apply = async (replace) => {
    if (replace && !sure) return setSure(true)
    const r = await run(() => window.panel.applyBackup(replace))
    if (!r.ok) return finish(t(lang, r.error), true)
    finish(t(lang, replace ? 'backupReplaced' : 'backupMerged', r.count))
  }

  return (
    <>
      <div className="setting">
        <span className="setting-label">{t(lang, 'backup')}</span>
        <span className="keys">
          <button disabled={busy || !!found} onClick={exportFile}>{t(lang, 'exportBackup')}</button>
          <button disabled={busy || !!found} onClick={importFile}>{t(lang, 'importBackup')}</button>
        </span>
      </div>
      {found ? (
        <div className="backup-choice" role="group" aria-label={t(lang, 'importBackup')} ref={choice}>
          <p className="settings-note info">{t(lang, 'backupFound', found.total, found.added, found.leftOut)}</p>
          {found.leftOut > 0 && <p className="settings-note">{t(lang, 'backupLeftOut', found.leftOut)}</p>}
          {found.dropped > 0 && <p className="settings-note">{t(lang, 'backupDrops', found.dropped)}</p>}
          {sure && <p className="settings-note" role="alert">{t(lang, 'backupReplaceWarn', count)}</p>}
          <div className="setting">
            <span className="keys">
              <button disabled={busy || !found.added} onClick={() => apply(false)}>{t(lang, 'backupMerge')}</button>
              <button disabled={busy} onClick={() => apply(true)}>{t(lang, 'backupReplace')}</button>
              <button disabled={busy} onClick={() => (window.panel.cancelBackup(), finish(null))}>{t(lang, 'cancel')}</button>
            </span>
          </div>
        </div>
      ) : note ? (
        <p className={`settings-note${note.error ? '' : ' info'}`} role="status">{note.text}</p>
      ) : (
        <p className="settings-note info">{t(lang, 'backupHint')}</p>
      )}
    </>
  )
}

export default function SettingsPanel({ lang, settings, items, onChange, heldOpen, onHoldOpen }) {
  // Lowering the history limit or turning on auto-delete removes items, so it takes a second click.
  const [pending, setPending] = useState(null)
  const [diagCopied, setDiagCopied] = useState(false)
  const [appsOpen, setAppsOpen] = useState(false)
  const pickHistoryRule = (key, value) => {
    const next = { historyLimit: settings.historyLimit, autoDeleteDays: settings.autoDeleteDays, [key]: value }
    const count = pruneItems(items, next.historyLimit, next.autoDeleteDays).evicted.length
    if (count && !(pending?.key === key && pending.value === value)) return setPending({ key, value, count })
    setPending(null)
    onChange({ [key]: value })
  }
  const choice = (key, options, extra) => (
    <Choice lang={lang} label={t(lang, key)} value={settings[key]} options={options} onPick={(v) => onChange({ [key]: v })} {...extra} />
  )
  const capture = { captureText: 'cat.text', captureImages: 'cat.images', captureFiles: 'cat.files' }
  const [ocrLanguages, setOcrLanguages] = useState(null)
  const [systemFonts, setSystemFonts] = useState([])
  const [fontDraft, setFontDraft] = useState(settings.customFont ?? '')
  useEffect(() => {
    setFontDraft(settings.customFont ?? '')
  }, [settings.customFont])
  useEffect(() => {
    window.panel.ocrLanguages?.().then(setOcrLanguages)
    window.panel.systemFonts?.().then((list) => Array.isArray(list) && setSystemFonts(list))
  }, [])
  // One font control: the presets, then "Other…", which opens the installed-font picker.
  // A custom font replaces the preset, so picking a preset clears it.
  const [otherFont, setOtherFont] = useState(false)
  const fontValue = settings.customFont || otherFont ? 'other' : settings.font
  const pickFont = (o) =>
    o === 'other' ? setOtherFont(true) : (setOtherFont(false), setFontDraft(''), onChange({ font: o, customFont: '' }))
  const commitCustomFont = (value) => {
    const clean = value.trim()
    if (clean !== (settings.customFont ?? '')) onChange({ customFont: clean })
  }
  // Programs seen in the history plus the ignored ones (which no longer appear in it); a click toggles ignoring.
  const ignored = settings.ignoredApps ?? []
  const hiddenApps = new Set(['hafaclip.exe', 'msedgewebview2.exe'])
  const knownApps = [...new Set([...ignored, ...items.map((i) => i.app).filter(Boolean)])]
    .filter((a) => !hiddenApps.has(a.toLowerCase()) || ignored.includes(a))
    .sort()
  const toggleApp = (a) => onChange({ ignoredApps: ignored.includes(a) ? ignored.filter((x) => x !== a) : [...ignored, a] })

  return (
    <div className="settings">
      <div className="group">{t(lang, 'panel')}</div>
      <section className="settings-box">
        {choice('language', ['system', 'en', 'ar'])}
        <Toggle label={t(lang, 'checkUpdates')} on={settings.checkUpdates !== false} onFlip={(v) => onChange({ checkUpdates: v })} />
        <Choice lang={lang} label={t(lang, 'screenEdge')} value={settings.edge} options={['left', 'right']} onPick={(edge) => onChange({ edge })} />
        {settings.shortcut && <ShortcutSetting lang={lang} shortcut={settings.shortcut} />}
        <Toggle label={t(lang, 'winV')} on={!!settings.winV} onFlip={(v) => onChange({ winV: v })} />
        {settings.winV && <p className="settings-note info">{t(lang, 'winVHint')}</p>}
        {choice('openDelay', [0, 300, 600], { labelOf: (o) => t(lang, `opt.${DELAYS[o]}`) })}
        <Toggle label={t(lang, 'pasteOnClick')} on={!!settings.pasteOnClick} onFlip={(v) => onChange({ pasteOnClick: v })} />
      </section>

      <div className="group">{t(lang, 'appearance')}</div>
      <section className="settings-box">
        <div className="setting">
          <span className="setting-label">{t(lang, 'theme')}</span>
          <div className="swatches themes" role="radiogroup" aria-label={t(lang, 'theme')}>
            {Object.entries(THEME_PREVIEW).map(([name, [bg, accent]]) => (
              <button
                key={name}
                role="radio"
                aria-checked={settings.theme === name}
                aria-label={t(lang, `opt.${name}`)}
                title={t(lang, `opt.${name}`)}
                className={`swatch${settings.theme === name ? ' active' : ''}`}
                style={{ background: orb(bg, accent) }}
                onClick={() => onChange({ theme: name })}
              />
            ))}
          </div>
        </div>
        <Choice
          lang={lang}
          label={t(lang, 'font')}
          value={fontValue}
          options={[...Object.keys(FONTS), 'other']}
          labelOf={(o) => t(lang, o === 'other' ? 'opt.otherFont' : `opt.${o}`)}
          styleOf={(o) => ({ fontFamily: o === 'other' ? (settings.customFont ? `'${settings.customFont}'` : undefined) : FONTS[o] })}
          onPick={pickFont}
        />
        {fontValue === 'other' && (
        <div className="setting">
          <span className="setting-label">{t(lang, 'customFont')}</span>
          <div className="custom-font-row">
            <input
              className="custom-font-input"
              list="system-fonts-list"
              dir="auto"
              maxLength={80}
              value={fontDraft}
              placeholder={t(lang, 'customFontPlaceholder')}
              aria-label={t(lang, 'customFont')}
              autoFocus={otherFont && !settings.customFont}
              onChange={(e) => {
                const v = e.target.value
                setFontDraft(v)
                if (v === '' || systemFonts.includes(v)) commitCustomFont(v)
              }}
              onKeyDown={(e) => {
                e.stopPropagation()
                if (e.key === 'Enter') {
                  commitCustomFont(fontDraft)
                  e.currentTarget.blur()
                } else if (e.key === 'Escape') {
                  setFontDraft(settings.customFont ?? '')
                  e.currentTarget.blur()
                }
              }}
              onBlur={() => commitCustomFont(fontDraft)}
            />
            {settings.customFont && (
              <button
                className="custom-font-clear"
                title={t(lang, 'clearCustomFont')}
                aria-label={t(lang, 'clearCustomFont')}
                onClick={() => (setFontDraft(''), setOtherFont(false), onChange({ customFont: '' }))}
              >
                ×
              </button>
            )}
            <datalist id="system-fonts-list">
              {systemFonts.map((f) => (
                <option key={f} value={f} />
              ))}
            </datalist>
          </div>
        </div>
        )}
        {choice('textFont', ['interface', 'naskh', 'mono'], { styleOf: (o) => (TEXT_FONTS[o] ? { fontFamily: TEXT_FONTS[o] } : undefined) })}
        {choice('textSize', ['small', 'medium', 'large'])}
        {choice('density', ['compact', 'comfortable'])}
        {choice('panelWidth', Object.keys(PANEL_WIDTHS))}
        {choice('panelHeight', ['match', 'large', 'medium', 'small'], { labelOf: (o) => t(lang, `height.${o}`) })}
      </section>

      <div className="group">{t(lang, 'edgeHandle')}</div>
      <section className="settings-box">
        <Toggle label={t(lang, 'handleHidden')} on={!!settings.handleHidden} onFlip={(v) => onChange({ handleHidden: v })} />
        {settings.handleHidden && <p className="settings-note info">{t(lang, 'handleHiddenHint')}</p>}
        <Choice lang={lang} label={t(lang, 'position')} value={settings.handlePosition ?? 'middle'} options={['top', 'middle', 'bottom']} onPick={(handlePosition) => onChange({ handlePosition })} />
        <Choice lang={lang} label={t(lang, 'length')} value={settings.handleLength} options={['short', 'medium', 'long']} onPick={(handleLength) => onChange({ handleLength })} />
        <Choice lang={lang} label={t(lang, 'thickness')} value={settings.handleThickness} options={['thin', 'medium', 'thick']} onPick={(handleThickness) => onChange({ handleThickness })} />
        <Toggle label={t(lang, 'handleSweep')} on={settings.handleSweep !== false} onFlip={(v) => onChange({ handleSweep: v })} />
        <div className="setting">
          <span className="setting-label">{t(lang, 'color')}</span>
          <div className="swatches" role="radiogroup" aria-label={t(lang, 'handleColor')}>
            {Object.entries(HANDLE_COLORS).map(([name, [a, b]]) => (
              <button
                key={name}
                role="radio"
                aria-checked={settings.handleColor === name}
                aria-label={t(lang, `color.${name}`)}
                title={t(lang, `color.${name}`)}
                className={`swatch${settings.handleColor === name ? ' active' : ''}`}
                style={{ background: `linear-gradient(135deg, ${a}, ${b})` }}
                onClick={() => onChange({ handleColor: name })}
              />
            ))}
          </div>
        </div>
        {/* A second colour for the top and bottom of the handle; "same" keeps it one colour. */}
        <div className="setting">
          <span className="setting-label">{t(lang, 'handleEnds')}</span>
          <div className="swatches" role="radiogroup" aria-label={t(lang, 'handleEnds')}>
            {['same', ...Object.keys(HANDLE_COLORS)].map((name) => {
              const on = (settings.handleEndsColor ?? 'same') === name
              return (
                <button
                  key={name}
                  role="radio"
                  aria-checked={on}
                  aria-label={t(lang, name === 'same' ? 'sameColor' : `color.${name}`)}
                  title={t(lang, name === 'same' ? 'sameColor' : `color.${name}`)}
                  className={`swatch${name === 'same' ? ' same' : ''}${on ? ' active' : ''}`}
                  style={{ background: handleBackground(name === 'same' ? settings.handleColor : name).replace('linear-gradient(', 'linear-gradient(135deg, ') }}
                  onClick={() => onChange({ handleEndsColor: name })}
                />
              )
            })}
          </div>
        </div>
      </section>

      <div className="group">{t(lang, 'history')}</div>
      <section className="settings-box">
        <Choice lang={lang} label={t(lang, 'historyLimit')} value={settings.historyLimit} options={[250, 500, 750, 1000]} labelOf={String} onPick={(v) => pickHistoryRule('historyLimit', v)} />
        <Choice
          lang={lang}
          label={t(lang, 'autoDelete')}
          value={settings.autoDeleteDays}
          options={[0, 30, 40]}
          labelOf={(o) => (o ? t(lang, 'nDays', o) : t(lang, 'off'))}
          onPick={(v) => pickHistoryRule('autoDeleteDays', v)}
        />
        {pending && <p className="settings-note" role="alert">{t(lang, 'removeWarn', pending.count)}</p>}
        <div className="setting">
          <span className="setting-label">{t(lang, 'capture')}</span>
          <div className="segmented" role="group" aria-label={t(lang, 'capture')}>
            {Object.entries(capture).map(([key, label]) => (
              <button key={key} className={settings[key] !== false ? 'active' : ''} aria-pressed={settings[key] !== false} onClick={() => onChange({ [key]: settings[key] === false })}>
                {t(lang, label)}
              </button>
            ))}
          </div>
        </div>
        <Toggle label={t(lang, 'searchImageText')} on={settings.searchImageText !== false} onFlip={(v) => onChange({ searchImageText: v })} />
        <Toggle label={t(lang, 'groups')} on={settings.groups !== false} onFlip={(v) => onChange({ groups: v })} />
        {settings.groups === false && <p className="settings-note info">{t(lang, 'groupsOffHint')}</p>}
        {settings.searchImageText !== false && ocrLanguages && !ocrLanguages.some((l) => l.startsWith('ar')) && <p className="settings-note info">{t(lang, 'ocrNoArabic')}</p>}
        <div className="setting">
          <button className="setting-toggle" aria-expanded={appsOpen} onClick={() => setAppsOpen((v) => !v)}>
            <span>
              {t(lang, 'ignoreApps')}
              {ignored.length > 0 ? ` · ${ignored.length}` : ''}
            </span>
            <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <path d="M6 9l6 6 6-6" />
            </svg>
          </button>
          {appsOpen && (
            <div className="app-chips" role="group" aria-label={t(lang, 'ignoreApps')}>
              {knownApps.map((a) => (
                <button key={a} dir="ltr" className={ignored.includes(a) ? 'active' : ''} aria-pressed={ignored.includes(a)} onClick={() => toggleApp(a)}>
                  {a.replace(/\.exe$/, '')}
                </button>
              ))}
            </div>
          )}
        </div>
        {appsOpen && <p className="settings-note info">{t(lang, knownApps.length ? 'ignoreAppsHint' : 'ignoreAppsEmpty')}</p>}
        <BackupSetting lang={lang} count={items.length} heldOpen={heldOpen} onHoldOpen={onHoldOpen} />
        <div className="setting">
          <span className="setting-label">{t(lang, 'dataFolder')}</span>
          <button className="link-button" onClick={() => window.panel.openDataFolder()}>{t(lang, 'openFolder')}</button>
        </div>
        <p className="settings-note info">{t(lang, 'dataFolderHint')}</p>
        <div className="setting">
          <span className="setting-label">{t(lang, 'reportProblem')}</span>
          <button className="link-button" onClick={() => window.panel.copyDiagnostics().then(() => setDiagCopied(true))}>{t(lang, diagCopied ? 'copied' : 'copyDiagnostics')}</button>
        </div>
        <p className="settings-note info">{t(lang, 'diagnosticsHint')}</p>
      </section>

      <p className="about" dir="ltr">HafaClip {version} · Ali Alhumedi</p>
    </div>
  )
}
