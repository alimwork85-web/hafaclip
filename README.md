<p align="center">
  <img src="assets/banner.svg" alt="HafaClip" width="100%">
</p>

<p align="center">
  <a href="https://github.com/alimwork85-web/hafaclip/releases/latest"><img src="https://img.shields.io/github/v/release/alimwork85-web/hafaclip?style=flat-square&color=7c8cff" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078d4?style=flat-square&logo=windows" alt="Windows 10 | 11">
  <a href="LICENSE"><img src="https://img.shields.io/github/license/alimwork85-web/hafaclip?style=flat-square&color=b07cff" alt="MIT license"></a>
  <a href="https://github.com/alimwork85-web/hafaclip/releases"><img src="https://img.shields.io/github/downloads/alimwork85-web/hafaclip/total?style=flat-square&color=34d399" alt="Downloads"></a>
  <img src="https://img.shields.io/badge/interface-English%20%7C%20%D8%A7%D9%84%D8%B9%D8%B1%D8%A8%D9%8A%D8%A9-f59e0b?style=flat-square" alt="English | العربية">
  <img src="https://img.shields.io/badge/built%20with-Tauri%202%20%2B%20Rust-24c8d8?style=flat-square&logo=tauri" alt="Built with Tauri 2 and Rust">
</p>

<p align="center"><a href="#english">English</a> · <a href="#arabic">العربية</a></p>

<a id="english"></a>

<h1 align="center">HafaClip <sub><sup>(Edge Clipboard)</sup></sub></h1>

**HafaClip** (حافة, Arabic for *edge*; previously named Edge Clipboard) is a free, open-source clipboard manager for Windows built with **Tauri 2 & Rust**. It hides as a thin line on the edge of your screen; move the mouse there (or press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>E</kbd>) and your clipboard history slides out. Everything stays on your computer.

**New in 4.8.** **Formatting stays.** Text you copy from a web page or Word keeps its fonts, colours, links and tables, and pastes back with them; choose **Paste as plain text** when you want the words alone. And **Paste in order**: pick several cards, paste the first, then press <kbd>Alt</kbd>+<kbd>0</kbd> for each one after it.

**New in 4.7.** **Your history is safer.** Deleting something by mistake? **Undo** stays on screen for 8 seconds to bring it back. HafaClip keeps a backup copy of your history and falls back to it if the main file is damaged, tries again when a save fails, and tells you when something goes wrong. A long history is also much quicker to search.

**New in 4.6.** **Export and import** your history, images and settings as one ZIP file (Settings → Backup). Importing can merge the file into your history or replace it, and it tells you what will change first.

**New in 4.5.** **Open with Win+V** instead of the Windows clipboard (optional, off by default: Settings → Also open with Win+V), a **portable version** that keeps its history in its own folder, and a fix for a crash while reading the text of some images.

**New in 4.3.** Smoother everywhere: pinned cards glide into place, groups fold and unfold, search and filters slide, and tabs come in from their side. **3 new themes** (Rose, Iris, Ember) shown as lit previews, **one Font setting** (built-in fonts plus "Other…" for any installed font), and **rename or remove a tag** on every snippet at once. More solid too: no taskbar icon out of nowhere, no stray browser windows (print, find, reload), a panel that comes back by itself if its page stops, and `events.log` / `crash.log` that record why it ever closed. Every release is now installed and tested on a clean Windows machine before it is published.

**New in 4.1.** Optional **Direct Auto-Paste** on click, **Quick Snippet Tags** (`#tag`) with instant filtering, **Smart Paste** transforms (clean tracking-free URLs, single-line cleanup, direct **OCR → Paste** from images), **Instant Offline QR Code** for sending text/links to your phone, **3 new themes** (OLED Black, Slate, Warm Paper), **Monospace** + custom Windows system font picker, **4 new handle colors** with a brighter copy glow, a cleaner **6-tab** bar with contextual file sub-filters, and a collapsible ignored-apps list.

**New in 4.0.** Rewritten from Electron to native **Rust + Tauri 2**: the Windows installer drops from ~100 MB to **~2 MB**, using native Win32 clipboard APIs, native Windows WinRT OCR, and pure-Rust PDF export while keeping full compatibility with your existing history and settings in `%APPDATA%\edge-clipboard`.

<p align="center">
  <a href="assets/hafaclip-tour.mp4"><img src="assets/hafaclip-tour.gif" alt="A 35-second tour of HafaClip: hover the edge to open it, everything you copy in one place, find screenshots by their words, paste clean, pin, group and tag, emoji, 11 themes and an Arabic interface" width="640"></a>
  <br><sub><a href="assets/hafaclip-tour.mp4">▶ Watch the 35-second tour (MP4)</a></sub>
</p>

<p align="center">
  <img src="assets/demo.gif" alt="Hover the screen edge to open the panel, copy an item and switch tabs; the handle lights up on a new copy" width="320">
</p>

## Features

<img src="assets/features/edge-en.svg" alt="Lives on the screen edge" height="44">

Hover the handle to open, move away to close. Left or right edge, your choice.

**New in 3.7.** The handle widens a little as the cursor nears it, and a band of light runs down it each time something new is copied while the panel is closed (Settings → Light up on copy).

<img src="assets/features/height-en.svg" alt="A panel as tall as the handle" height="44">

**New in 3.6.** By default the panel opens exactly as tall as the handle, centred on it (never shorter than half the screen). Or pick Large, Medium or Small in Settings → Panel height.

<img src="assets/features/keyboard-en.svg" alt="Keyboard first" height="44">

<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>E</kbd> (or your own shortcut) opens the panel with the cursor in search; type to filter, <kbd>↑</kbd> <kbd>↓</kbd> to move between cards, <kbd>Enter</kbd> to paste, <kbd>Alt</kbd>+<kbd>1</kbd>…<kbd>9</kbd> to paste a numbered card, <kbd>Esc</kbd> to close.

**New in 3.8.2.** <kbd>Alt</kbd>+<kbd>1</kbd>…<kbd>9</kbd> paste reliably when the panel is opened by hovering the edge, not only with the shortcut. They belong to HafaClip only while the panel is open, so other programs keep their own <kbd>Alt</kbd>+<kbd>1</kbd>…<kbd>9</kbd> the rest of the time.

<img src="assets/features/capture-en.svg" alt="Captures everything" height="44">

Text, images and files (every file of a multi-file copy). Each kind can be turned off.

**New in 3.7.** Check an image before you copy it: the magnifier on an image card, or <kbd>Space</kbd> on it, shows it large beside the panel.

<img src="assets/features/passwords-en.svg" alt="Respects password managers" height="44">

Copies that KeePass, Bitwarden, 1Password and others mark as sensitive are never saved.

<img src="assets/features/ignore-en.svg" alt="Ignore any program" height="44">

**New in 3.1.** Pick programs (your bank, a work app…) whose copies are never captured.

<img src="assets/features/ocr-en.svg" alt="Find images by the text in them" height="44">

**New in 3.1.** New images are read on your PC by the OCR built into Windows (Arabic and English), so searching "invoice" finds a screenshot of one. The text is used only for search.

<img src="assets/features/tabs-en.svg" alt="Tabs by type" height="44">

6 clean tabs (All, Text, Links, Images, Files, Emoji), each with its count, plus smart sub-filters inside Files (Docs, Videos, Audio).

<img src="assets/features/history-en.svg" alt="History you control" height="44">

Keep 250, 500, 750 or 1000 items, optionally auto-delete after 30 or 40 days. **Pinned items are kept forever.**

**New in 3.8.** A long history is easier to move through: a round button in the middle of the bottom edge appears while you scroll down and takes you back to the top, and scrollbars show only while scrolling, with the content centred.

<img src="assets/features/paste-en.svg" alt="Paste where you were" height="44">

Paste straight into the app you were using, or just copy with a click.

**New in 4.8.** Fill a form without going back and forth: <kbd>Ctrl</kbd>+click the cards in the order you want, then **Paste in order**. The first is pasted at once, and each <kbd>Alt</kbd>+<kbd>0</kbd> pastes the next. <kbd>Alt</kbd>+<kbd>0</kbd> belongs to HafaClip only until the last one is pasted or you press Cancel. Needs Settings → Merging and groups.

<img src="assets/features/paste-as-en.svg" alt="Paste as…" height="44">

Clean tracking-free links, clean single-line text, Western digits (٠١٢ → 012) or without Arabic diacritics, extract & paste text from images (OCR), or show an offline QR code for your phone — without changing the saved item.

**New in 4.8.** Copied text keeps its formatting, and ⋯ → **Paste as plain text (no formatting)** leaves it out. Text you copied before 4.8 has no formatting saved, very large formatting (over 256 KB) is not kept, and merged text and text dragged out stay plain.

<img src="assets/features/pictures-en.svg" alt="Pictures as files" height="44">

**New in 3.9.** Paste an image as a PNG or JPG file. Paste JPG and PNG files without their metadata (location, camera, dates): the picture is not re-encoded, so it keeps its rotation and colours. A group of pictures pastes as one PDF, a page each.

<img src="assets/features/file-actions-en.svg" alt="File actions" height="44">

**New in 3.9.** A files card's More actions menu copies the path, shows the file in its folder, or opens a terminal there.

<img src="assets/features/layout-en.svg" alt="Fix keyboard layout" height="44">

Turn `hgsghl ugd;l` into «السلام عليكم» (and back) with one click.

<img src="assets/features/merge-en.svg" alt="Copy, drag, merge" height="44">

Copy part of a text, drag and drop files in and cards out, merge several items into one (drag an image/file card onto another, or <kbd>Ctrl</kbd>+click) and split them back.

**New in 3.9.** Hold <kbd>Shift</kbd> as you start dragging a text card to drop it as a `.txt` file.

<img src="assets/features/groups-en.svg" alt="Named groups" height="44">

**New in 3.2.** Give a group a name (it is found by search), paste the whole group or just one part of it, and take a part back out. A group left with one part becomes a single item again. Don't use groups? Turn off Settings → Merging and groups.

<img src="assets/features/emoji-en.svg" alt="Emoji picker" height="44">

Categories, recent emoji and search in English or Arabic.

<img src="assets/features/languages-en.svg" alt="English and Arabic interface" height="44">

Follows Windows, or pick one, with right-to-left layout and Arabic-aware search that ignores diacritics, hamza forms and ة/ه.

<img src="assets/features/customize-en.svg" alt="Make it yours" height="44">

11 themes (Light, Dark, OLED Black, Slate, Warm Paper, Ocean, Forest, Sand, Rose, Iris and Ember), 4 built-in fonts plus any font installed on your Windows PC and Monospace for code/digits, text size, density, panel width, open delay, and the handle's length, thickness and 14 colours, with an optional second colour at its top and bottom.

**New in 3.7.** A cleaner look (new icon, theme swatches, on/off switches, settings grouped in boxes, smoother motion) and an optional classic Naskh font for copied text (Settings → Copied text font).

<img src="assets/features/startup-en.svg" alt="Starts with Windows" height="44">

Can be turned off from the tray icon, and capturing can be paused on demand.

<img src="assets/features/updates-en.svg" alt="Tells you about new versions" height="44">

**New in 3.1.** A small notice with a download link; nothing is downloaded or installed by itself.

<img src="assets/features/backup-en.svg" alt="Easy backup" height="44">

**New in 4.6.** Settings → Backup → **Export** saves your history, images and settings as one ZIP file; **Import** merges it into your history or replaces it. The file is not encrypted, so keep it somewhere private.

<img src="assets/features/report-en.svg" alt="Report a problem" height="44">

**New in 3.9.** Settings → Report a problem → Copy diagnostics copies the version, Windows, screens and settings (never your history), ready to paste into an issue.

## Screenshots

| History | Settings | Light mode | Forest, in Arabic |
|:---:|:---:|:---:|:---:|
| <img src="assets/screenshots/history.png" width="200" alt="History tab"> | <img src="assets/screenshots/settings.png" width="200" alt="Settings"> | <img src="assets/screenshots/light.png" width="200" alt="Light mode"> | <img src="assets/screenshots/forest.png" width="200" alt="Forest theme with the Arabic interface"> |

| Images | Files | Emoji |
|:---:|:---:|:---:|
| <img src="assets/screenshots/images.png" width="200" alt="Images tab"> | <img src="assets/screenshots/files.png" width="200" alt="Files tab"> | <img src="assets/screenshots/emoji.png" width="200" alt="Emoji picker"> |

## Install

1. Download **`HafaClip.Setup.x.y.z.exe`** from the [latest release](https://github.com/alimwork85-web/hafaclip/releases/latest).
2. Run it. It installs for your user only (no admin rights) and adds **HafaClip** to the desktop and the Start menu. Installing it over Edge Clipboard keeps your history and settings.
3. The handle appears on the left edge of the screen; the app also starts with Windows from now on.

> The installer is not code-signed, so Windows SmartScreen may warn the first time. Choose **More info → Run anyway**.

### Portable version

Download **`HafaClip.Portable.x.y.z.zip`** from the [latest release](https://github.com/alimwork85-web/hafaclip/releases/latest), extract it and run `HafaClip.exe`. It is the same program as the installed one, with a small `portable.txt` file beside it that tells it to keep everything in its own folder.

| Good | Not so good |
|---|---|
| Nothing to install, and no admin rights | It does not start with Windows |
| History, images and settings stay in the `data` folder beside it | You update it yourself: replace `HafaClip.exe` and keep the rest |
| HafaClip writes nothing to the registry | No Start menu or desktop shortcut |
| Moving to another PC or a fresh Windows means closing it and copying one folder | The folder must allow writing, so not Program Files |
| Runs from a USB drive | The history is not encrypted: whoever finds the drive can read what you copied |

Like the installed version, it needs WebView2, which is part of Windows 11 and most Windows 10 PCs. Use one version or the other: if both run at once, each keeps its own history and they compete for the same shortcut.

**Which one?** On your own PC, the installer. For a USB drive, or a PC where you would rather not install anything, the portable one.

## Is it a virus?

No, but a few antivirus engines do flag the installer, so here is the full result and not only the good half. These results are for the 4.6.0 files, scanned on VirusTotal on December 22, 2026. **We have not scanned the 4.7.0 files**, so their numbers may differ; you can scan them yourself (see below).

**4.6.0 installer: 3 of 68 engines flag it** (Arctic Wolf, SecureAge and Trapmine). Microsoft, Kaspersky and BitDefender do not. [See the live result](https://www.virustotal.com/gui/file/41fcc271125300b80e9b3b9a948deec1c0dce7ddf0b72949a83a0cf30d7074d9/detection)

<img src="assets/screenshots/virustotal-setup.png" width="720" alt="VirusTotal result for HafaClip.Setup.4.6.0.exe: 3 of 68 engines flag it, Arctic Wolf, SecureAge and Trapmine">

**4.6.0 portable ZIP: 0 of 68.** Those three engines did not scan the ZIP at all, so this does not mean it is cleaner than the installer. [See the live result](https://www.virustotal.com/gui/file/5baf26c9e59759ee7bfa12ef7fb2b514f2c64d1e306ddeb1cd018b5a5a134f83/detection)

<img src="assets/screenshots/virustotal-portable.png" width="720" alt="VirusTotal result for HafaClip.Portable.4.6.0.zip: no engine out of 68 flags it">

**Why would they flag it?** We believe these are false positives. HafaClip is new, it is not code-signed, and its job looks suspicious from the outside: it watches the clipboard and pastes into other programs. The optional Win+V setting, off by default, also watches for the V key.

**You do not have to take our word for it:**

- **Read the code.** All of it is in this repository.
- **See where the files come from.** GitHub builds them from this code, not our own PC: [the 4.7.0 build](https://github.com/alimwork85-web/hafaclip/actions/runs/51728282598).
- **Check your download.** In PowerShell, run `Get-FileHash HafaClip.Setup.4.7.0.exe` and compare:

  | File | SHA-256 |
  |---|---|
  | `HafaClip.Setup.4.7.0.exe` | `510502dcadeb895c4fea17df90c05e69ca6fb7a8dc49210f69f7441e950a24f4` |
  | `HafaClip.Portable.4.7.0.zip` | `55b1de52f0532d9fe29078e40b6147693701c27e402b53953c37f79ea275cd36` |

- **Scan it yourself** on [VirusTotal](https://www.virustotal.com). Numbers can change a little over time as engines update.

Found something in the code that worries you? [Open an issue](https://github.com/alimwork85-web/hafaclip/issues/new).

## How to use

| Action | How |
|---|---|
| Open the panel | Hover the handle on the screen edge, or press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>E</kbd> |
| Copy an item | Click its card |
| Paste into the previous app | <kbd>Enter</kbd> on a card, <kbd>Alt</kbd>+<kbd>1</kbd>…<kbd>9</kbd>, or hover a card → ↩ button |
| Paste with Western digits / without diacritics | Hover a text card → ⋯ button |
| Paste without the formatting | Hover a text card → ⋯ → **Paste as plain text (no formatting)** |
| Paste several items one after another | <kbd>Ctrl</kbd>+click them in order → **Paste in order**, then <kbd>Alt</kbd>+<kbd>0</kbd> for each next one |
| Fix text typed in the wrong keyboard language | Hover a text card → ⇄ button (adds the fixed text as a new item) |
| Copy part of a text | Select the words → **Copy selection** (or <kbd>Ctrl</kbd>+<kbd>C</kbd>) |
| Pin / unpin | Hover a card → 📌 button |
| Merge items | Drag a card onto another card, or <kbd>Ctrl</kbd>+click cards → **Merge** |
| Name a group | Hover the group → ✎ button, type, <kbd>Enter</kbd> |
| Paste or take out one part of a group | Hover the part → ↩ (paste) or ↗ (take out) |
| Drag a text card out | Drag the ⠿ grip in its corner |
| Find an image by its text | Type a word that appears in it in the search box |
| Stop capturing from a program | ⚙ → **Don't capture from** → click the program |
| Back up the history | ⚙ → **Backup** → **Export** (to restore: **Import**, then **Merge** or **Replace**) |
| Settings | ⚙ button in the panel header |
| Pause capturing, quit | Right- or left-click the tray icon |

## Smaller download

Version **4.0.0** moves from Electron to **Tauri 2 + Rust**, shrinking the Windows installer from ~100 MB to **~2 MB** (after an earlier 3.0.0 reduction from 107.8 MB to 99.7 MB) with much lower memory and disk footprint.

<p align="center">
  <img src="assets/size-chart.svg" alt="Installer 99.9 MB to 2.02 MB, installed 313 MB to 4.6 MB" width="640">
</p>

## Privacy

Your clipboard **never leaves your PC**. History is stored only in `%APPDATA%\edge-clipboard` (`items.json`, its backup copy `items.json.bak`, and an `images` folder), and the text in images is read locally by Windows. The only network request is a once-a-day check of the latest version number on GitHub, which sends nothing about you or your clipboard and can be turned off in Settings (**Tell me about new versions**). Uninstalling the app does not delete the data folder, so remove it yourself if you want the history gone.

## Feedback and contributing

We are ready to hear your suggestions for HafaClip, happy to collaborate on developing and improving it, and eager to respond to any issue you encounter:

- **Found a bug or something confusing?** [Open an issue](https://github.com/alimwork85-web/hafaclip/issues/new) with what you did, what you expected and what happened (a screenshot helps).
- **Have an idea or a suggestion?** Open an issue and describe it; small or big, all ideas are read.
- **Want to help build it?** Pull requests are welcome: fixes, features, translations to more languages, docs or design. For anything large, open an issue first so we can agree on the approach.
- **Like it?** A ⭐ on the repo and sharing it with friends helps others find it.

Messages in English or Arabic are both fine.

## Build from source

Requires [Node.js](https://nodejs.org) 22 or newer, [Rust](https://rustup.rs) (MSVC toolchain on Windows), and WebView2 (pre-installed on Windows 10/11).

```bash
git clone https://github.com/alimwork85-web/hafaclip.git
cd hafaclip
npm install
npm test
npm run test:rust
npm start          # run the app
npm run dist       # build the Windows NSIS installer into src-tauri/target/release/bundle/nsis/
```

Built with [Tauri 2](https://tauri.app), [Rust](https://www.rust-lang.org), [windows-rs](https://github.com/microsoft/windows-rs) for Win32/WinRT APIs, [React 19](https://react.dev), [Vite](https://vite.dev), [emojibase-data](https://emojibase.dev) for emoji, [Unicode CLDR](https://cldr.unicode.org) for Arabic emoji names, and the [Cairo](https://github.com/Gue3bara/Cairo), [Tajawal](https://fonts.google.com/specimen/Tajawal) and [IBM Plex Sans Arabic](https://github.com/IBM/plex) fonts (SIL Open Font License).

---

<a id="arabic"></a>

<div dir="rtl">

<h1 align="center">حافة · HafaClip <sub><sup>(Edge Clipboard)</sup></sub></h1>

**حافة (HafaClip)**، واسمه السابق Edge Clipboard، مدير حافظة مجاني ومفتوح المصدر لنظام Windows مبني بـ **Tauri 2 وRust**. يختبئ كخط رفيع على حافة الشاشة؛ حرّك الفأرة إليه (أو اضغط <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>E</kbd>) فينزلق لك سجل كل ما نسخته. كل شيء يبقى على جهازك.

**جديد في 4.8.** **التنسيق يبقى.** ما تنسخه من صفحة ويب أو من Word يحتفظ بخطوطه وألوانه وروابطه وجداوله ويُلصق بها، واختر **لصق كنص عادي** حين تريد الكلام وحده. و**لصق بالترتيب**: حدّد عدة بطاقات، فتُلصق الأولى، ثم اضغط <kbd>Alt</kbd>+<kbd>0</kbd> لكل واحدة بعدها.

**جديد في 4.7.** **سجلك أكثر أمانًا.** حذفت شيئًا بالخطأ؟ زر **تراجع** يعيده، ويبقى ظاهرًا 8 ثوانٍ. وتحتفظ حافة بنسخة احتياطية من سجلك وترجع إليها إن تلف الملف الأصلي، وتعيد المحاولة إن تعذّر الحفظ، وتخبرك إن حدث خلل. والبحث في السجل الطويل أسرع بكثير.

**جديد في 4.6.** **تصدير واستيراد** السجل والصور والإعدادات في ملف ZIP واحد (الإعدادات ← نسخة احتياطية). ولك عند الاستيراد أن تدمج الملف في سجلك أو تستبدله به، وتعرف ما سيتغير قبل أن يتغير.

**جديد في 4.5.** **الفتح بـ Win+V** بدل حافظة Windows (اختياري ومطفأ أصلًا: الإعدادات ← الفتح بـ Win+V أيضًا)، و**نسخة محمولة** تحفظ سجلها في مجلدها، وإصلاح انهيار كان يقع عند قراءة نص بعض الصور.

**جديد في 4.3.** أنعم في كل مكان: البطاقة المثبتة تنزلق إلى مكانها، والمجموعات تنطوي وتنفتح، والبحث والفلاتر تتحرك بسلاسة، والتبويب يدخل من جهته. و**3 سمات جديدة** (ورد، سوسن، جمر) تُعاين دوائر مضيئة، و**إعداد خط واحد** (الخطوط المدمجة و«خط آخر…» لأي خط مثبت)، و**إعادة تسمية الوسم أو حذفه** من كل المقتطفات دفعة واحدة. وأمتن أيضًا: لا أيقونة مفاجئة في شريط المهام، ولا نوافذ متصفح غريبة (طباعة، بحث، تحديث)، ولوحة تعود من تلقاء نفسها إن توقفت صفحتها، و`events.log` و`crash.log` يسجلان سبب أي إغلاق. وكل إصدار يُثبَّت ويُختبر الآن على جهاز Windows نظيف قبل نشره.

**جديد في 4.1.** **لصق مباشر عند النقر** (اختياري)، و**وسوم المقتطفات السريعة** (`#tag`) مع شريط تصفية، و**تحويلات اللصق الذكي** (تنظيف الروابط من رموز التتبع، وتنظيف الأسطر، واستخراج ولصق النص من الصور مباشرةً عبر OCR)، و**بطاقة QR فورية بلا شبكة** لنقل النصوص والروابط للجوال، و**3 سمات جديدة** (أسود OLED، أردوازي، ورقي دافئ)، وخط **أحادي للكود** مع اختيار أي خط مثبّت على جهازك، و**4 ألوان جديدة للمقبض** مع إضاءة نسخ أوضح، وتبسيط الشريط إلى **6 تبويبات** بفلاتر فرعية ذكية داخل الملفات، وطي قائمة البرامج المستثناة.

**جديد في 4.0.** إعادة بناء كاملة من Electron إلى **Rust + Tauri 2** الأصلي: انخفض حجم مثبّت Windows من ~100 ميجابايت إلى **~2 ميجابايت**، مع استدعاءات Win32 أصلية للحافظة، وقراءة نصوص الصور عبر WinRT OCR، وتصدير PDF بـ Rust الخالص، مع الحفاظ على التوافق التام مع سجلك وإعداداتك في `%APPDATA%\edge-clipboard`.

<p align="center">
  <a href="assets/hafaclip-tour.mp4"><img src="assets/hafaclip-tour.gif" alt="جولة في حافة مدتها 35 ثانية: مرّر على الحافة فتفتح، وكل ما تنسخه في مكان واحد، وابحث في الصور بكلماتها، والصق نظيفًا، وثبّت وجمّع ووسّم، والإيموجي، و11 سمة وواجهة عربية" width="640"></a>
  <br><sub><a href="assets/hafaclip-tour.mp4">▶ شاهد الجولة في 35 ثانية (MP4)</a></sub>
</p>

### المزايا

<img src="assets/features/edge-ar.svg" alt="يعيش على حافة الشاشة" height="44">

مرّر الفأرة على المقبض ليفتح، وابتعد ليُغلق. الحافة اليسرى أو اليمنى، حسب اختيارك.

**جديد في 3.7.** يتّسع المقبض قليلًا حين يقترب منه المؤشر، ويمرّ عليه شريط ضوء كلما نسخت شيئًا جديدًا واللوحة مغلقة (الإعدادات ← إضاءة عند النسخ).

<img src="assets/features/height-ar.svg" alt="لوحة بطول المقبض" height="44">

**جديد في 3.6.** تنفتح اللوحة افتراضيًا بطول المقبض نفسه وفي منتصفه (ولا تقل عن نصف الشاشة). أو اختر كبيرة أو متوسطة أو صغيرة من الإعدادات ← ارتفاع اللوحة.

<img src="assets/features/keyboard-ar.svg" alt="لوحة المفاتيح أولًا" height="44">

<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>E</kbd> (أو اختصارك الخاص) يفتح اللوحة والمؤشر في البحث؛ اكتب للتصفية، و<kbd>↑</kbd> <kbd>↓</kbd> للتنقّل بين البطاقات، و<kbd>Enter</kbd> للصق، و<kbd>Alt</kbd>+<kbd>1</kbd>…<kbd>9</kbd> للصق البطاقة المرقّمة، و<kbd>Esc</kbd> للإغلاق.

**جديد في 3.8.2.** صار <kbd>Alt</kbd>+<kbd>1</kbd>…<kbd>9</kbd> يلصق بثبات حين تفتح اللوحة بالمرور على الحافة، لا بالاختصار وحده. وهي محجوزة لتطبيق حافة فقط واللوحة مفتوحة، فتبقى <kbd>Alt</kbd>+<kbd>1</kbd>…<kbd>9</kbd> لبرامجك الأخرى في بقية الوقت.

<img src="assets/features/capture-ar.svg" alt="يلتقط كل شيء" height="44">

النصوص والصور والملفات (كل ملف عند نسخ عدة ملفات). ويمكن إيقاف أي نوع منها.

**جديد في 3.7.** تأكّد من الصورة قبل نسخها: زر المكبّر في بطاقة الصورة، أو <kbd>Space</kbd> عليها، يعرضها كبيرة بجانب اللوحة.

<img src="assets/features/passwords-ar.svg" alt="يحترم مديري كلمات المرور" height="44">

ما ينسخه KeePass وBitwarden و1Password وغيرها ويُعلَّم كسرّي لا يُحفظ أبدًا.

<img src="assets/features/ignore-ar.svg" alt="تجاهل أي برنامج" height="44">

**جديد في 3.1.** اختر برامج (تطبيق البنك، برنامج عمل…) لا يُلتقط شيء مما تنسخه منها.

<img src="assets/features/ocr-ar.svg" alt="ابحث عن الصور بالنص الذي فيها" height="44">

**جديد في 3.1.** تُقرأ الصور الجديدة على جهازك بمحرك OCR المدمج في Windows (العربية والإنجليزية)، فتجد لقطة الشاشة بالبحث عن كلمة فيها. النص يُستعمل للبحث فقط.

<img src="assets/features/tabs-ar.svg" alt="تبويبات حسب النوع" height="44">

6 تبويبات واضحة (الكل، النصوص، الروابط، الصور، الملفات، الإيموجي) ولكل منها عدده، مع فلاتر فرعية ذكية داخل الملفات (المستندات، الفيديو، الصوت).

<img src="assets/features/history-ar.svg" alt="سجل تتحكّم فيه" height="44">

احتفظ بـ 250 أو 500 أو 750 أو 1000 عنصر، مع حذف تلقائي اختياري بعد 30 أو 40 يومًا. **العناصر المثبّتة تبقى دائمًا.**

**جديد في 3.8.** التنقل في السجل الطويل أسهل: زر دائري في منتصف الأسفل يظهر حين تمرّر إلى أسفل ويعيدك إلى الأعلى، وأشرطة التمرير لا تظهر إلا أثناء التمرير، والمحتوى في المنتصف تمامًا.

<img src="assets/features/paste-ar.svg" alt="الصق حيث كنت" height="44">

الصق مباشرة في البرنامج الذي كنت تعمل فيه، أو انسخ بنقرة.

**جديد في 4.8.** املأ نموذجًا دون ذهاب وعودة: حدّد البطاقات بـ<kbd>Ctrl</kbd>+نقرة بالترتيب الذي تريده، ثم **لصق بالترتيب**. تُلصق الأولى فورًا، وكل <kbd>Alt</kbd>+<kbd>0</kbd> يلصق التالية. و<kbd>Alt</kbd>+<kbd>0</kbd> محجوز لحافة إلى أن تُلصق الأخيرة أو تضغط إلغاء. وتحتاج إلى تفعيل الإعدادات ← الدمج والمجموعات.

<img src="assets/features/paste-as-ar.svg" alt="لصق بعد تحويل" height="44">

روابط نظيفة بلا تتبع، أو نص منظّف بسطر واحد، أو أرقام غربية (٠١٢ ← 012) أو بدون تشكيل، أو استخراج ولصق النص من الصور مباشرةً (OCR)، أو عرض رمز QR فوري بلا إنترنت لجوالك — دون تغيير العنصر المحفوظ.

**جديد في 4.8.** النص المنسوخ يحتفظ بتنسيقه، و⋯ ← **لصق كنص عادي (بلا تنسيق)** يتركه. وما نسخته قبل 4.8 لم يُحفظ له تنسيق، ولا يُحفظ التنسيق الكبير جدًا (فوق 256 كيلوبايت)، والنص المدمج والنص المسحوب إلى الخارج يبقيان نصًا عاديًا.

<img src="assets/features/pictures-ar.svg" alt="الصور كملفات" height="44">

**جديد في 3.9.** الصق الصورة كملف PNG أو JPG. والصق ملفات JPG و PNG بدون بياناتها الوصفية (الموقع والكاميرا والتواريخ): لا يُعاد ترميز الصورة، فيبقى اتجاهها وألوانها. ومجموعة الصور تُلصق كملف PDF واحد، صفحة لكل صورة.

<img src="assets/features/file-actions-ar.svg" alt="إجراءات الملفات" height="44">

**جديد في 3.9.** من «إجراءات أخرى» في بطاقة الملفات: انسخ المسار، أو أظهر الملف في مجلده، أو افتح الطرفية هناك.

<img src="assets/features/layout-ar.svg" alt="تصحيح لغة لوحة المفاتيح" height="44">

حوّل `hgsghl ugd;l` إلى «السلام عليكم» (والعكس) بنقرة.

<img src="assets/features/merge-ar.svg" alt="انسخ واسحب وادمج" height="44">

انسخ جزءًا من النص، واسحب وأفلت الملفات إلى اللوحة والبطاقات خارجها، وادمج عدة عناصر في عنصر واحد (اسحب بطاقة صورة أو ملف إلى أخرى، أو Ctrl+نقرة) ثم افصلها.

**جديد في 3.9.** اضغط <kbd>Shift</kbd> وأنت تبدأ سحب بطاقة نص لتفلتها كملف `.txt`.

<img src="assets/features/groups-ar.svg" alt="مجموعات بأسماء" height="44">

**جديد في 3.2.** سمِّ المجموعة باسم تجده بالبحث، والصق المجموعة كاملة أو جزءًا واحدًا منها، وأخرج أي جزء منها. والمجموعة التي يبقى فيها جزء واحد تعود عنصرًا عاديًا. لا تحتاج المجموعات؟ عطّلها من الإعدادات ← الدمج والمجموعات.

<img src="assets/features/emoji-ar.svg" alt="منتقي إيموجي" height="44">

فئات وأحدث المستخدم، وبحث بالعربية أو الإنجليزية.

<img src="assets/features/languages-ar.svg" alt="واجهة عربية وإنجليزية" height="44">

تتبع لغة Windows أو تختار بنفسك، باتجاه من اليمين لليسار، وبحث يفهم العربية فيتجاهل التشكيل وأشكال الهمزة والفرق بين ة وه.

<img src="assets/features/customize-ar.svg" alt="اجعله على ذوقك" height="44">

11 سمة (فاتح، داكن، أسود OLED، أردوازي، ورقي دافئ، محيط، غابة، رملي، ورد، سوسن، جمر)، و4 خطوط مدمجة مع خط أحادي للكود وإمكانية اختيار أي خط مثبّت على جهازك، وحجم النص، والكثافة، وعرض اللوحة، ومهلة الفتح، وطول المقبض وسماكته و14 لونًا، مع لون ثانٍ اختياري لأعلاه وأسفله.

**جديد في 3.7.** مظهر أنظف (أيقونة جديدة، ودوائر لاختيار السمة، ومفاتيح تشغيل وإيقاف، وإعدادات مجمّعة في صناديق، وحركة أنعم)، وخط نسخ كلاسيكي اختياري للنص المنسوخ (الإعدادات ← خط النص المنسوخ).

<img src="assets/features/startup-ar.svg" alt="يعمل مع بدء Windows" height="44">

يمكن إيقاف ذلك من أيقونة شريط المهام، ويمكن إيقاف الالتقاط مؤقتًا.

<img src="assets/features/updates-ar.svg" alt="ينبّهك بالإصدارات الجديدة" height="44">

**جديد في 3.1.** سطر صغير فيه رابط التنزيل، ولا يُنزَّل أو يُثبَّت شيء من تلقاء نفسه.

<img src="assets/features/backup-ar.svg" alt="نسخ احتياطي سهل" height="44">

**جديد في 4.6.** الإعدادات ← نسخة احتياطية ← **تصدير** يحفظ سجلك وصورك وإعداداتك في ملف ZIP واحد، و**استيراد** يدمجه في سجلك أو يستبدله به. والملف غير مشفّر، فاحفظه في مكان خاص.

<img src="assets/features/report-ar.svg" alt="الإبلاغ عن مشكلة" height="44">

**جديد في 3.9.** الإعدادات ← الإبلاغ عن مشكلة ← نسخ معلومات التشخيص: ينسخ الإصدار ونسخة ويندوز والشاشات والإعدادات (دون سجلك أبدًا)، جاهزة للصقها في بلاغ.

### التثبيت

1. نزّل **`HafaClip.Setup.x.y.z.exe`** من [آخر إصدار](https://github.com/alimwork85-web/hafaclip/releases/latest).
2. شغّله. يُثبَّت لحسابك فقط (بلا صلاحيات مدير) ويضيف **HafaClip** إلى سطح المكتب وقائمة ابدأ. تثبيته فوق Edge Clipboard يحافظ على سجلك وإعداداتك.
3. يظهر المقبض على الحافة اليسرى من الشاشة، ويعمل التطبيق مع بدء Windows من الآن.

> المثبّت غير موقّع رقميًا، لذلك قد يحذّرك Windows SmartScreen في المرة الأولى. اختر **مزيد من المعلومات ← التشغيل على أي حال**.

### النسخة المحمولة

نزّل **`HafaClip.Portable.x.y.z.zip`** من [آخر إصدار](https://github.com/alimwork85-web/hafaclip/releases/latest)، وفك ضغطه، ثم شغّل `HafaClip.exe`. وهو البرنامج المثبَّت نفسه، ومعه ملف صغير اسمه `portable.txt` يجعله يحفظ كل شيء في مجلده.

| المزايا | العيوب |
|---|---|
| بلا تثبيت ولا صلاحيات مدير | لا تعمل مع بدء Windows |
| السجل والصور والإعدادات في مجلد `data` بجانبها | تحدّثها بنفسك: استبدل `HafaClip.exe` وأبقِ الباقي |
| لا يكتب حافة شيئًا في سجل النظام (Registry) | لا اختصار لها في قائمة ابدأ ولا على سطح المكتب |
| تنتقل إلى جهاز آخر أو Windows جديد بإغلاقها ونسخ مجلد واحد | يجب أن يقبل المجلد الكتابة، فلا تضعها في Program Files |
| تعمل من ذاكرة USB | السجل غير مشفّر: من وجد الذاكرة قرأ ما نسخته |

وتحتاج كالنسخة المثبّتة إلى WebView2، وهو في Windows 11 وأكثر أجهزة Windows 10. واستعمل إحدى النسختين لا كلتيهما: إن عملتا معًا حفظت كل واحدة سجلًا وحدها، وتنازعتا الاختصار نفسه.

**أيهما تختار؟** لجهازك الخاص: المثبّت. ولذاكرة USB أو لجهاز لا تريد التثبيت عليه: المحمولة.

### هل فيه فيروس؟

لا، لكن قلة من برامج الحماية تعترض على المثبّت، فهذه النتيجة كاملة لا نصفها الحسن وحده. النتيجة لملفي الإصدار 4.6.0، وفُحصا في VirusTotal يوم 22 ديسمبر 2026. **أما ملفا 4.7.0 فلم نفحصهما**، وقد تختلف أرقامهما، ولك أن تفحصهما بنفسك (انظر أدناه).

**مثبّت 4.6.0: اعترض عليه 3 من 68** (Arctic Wolf وSecureAge وTrapmine). ولم يعترض Microsoft ولا Kaspersky ولا BitDefender. [افتح النتيجة في VirusTotal](https://www.virustotal.com/gui/file/41fcc271125300b80e9b3b9a948deec1c0dce7ddf0b72949a83a0cf30d7074d9/detection)

<img src="assets/screenshots/virustotal-setup.png" width="720" alt="نتيجة VirusTotal للمثبّت 4.6.0: اعترض 3 من 68، وهم Arctic Wolf وSecureAge وTrapmine">

**النسخة المحمولة 4.6.0: 0 من 68.** لكن الثلاثة المعترضين لم يفحصوا ملف ZIP أصلًا، فلا يعني الصفر أنها أنظف من المثبّت. [افتح النتيجة في VirusTotal](https://www.virustotal.com/gui/file/5baf26c9e59759ee7bfa12ef7fb2b514f2c64d1e306ddeb1cd018b5a5a134f83/detection)

<img src="assets/screenshots/virustotal-portable.png" width="720" alt="نتيجة VirusTotal للنسخة المحمولة 4.6.0: لم يعترض أحد من 68">

**فلماذا يعترضون؟** نرى أنه إنذار كاذب. فحافة برنامج جديد غير موقّع رقميًا، وعمله يبدو مريبًا لمن ينظر من الخارج: يراقب الحافظة ويلصق في البرامج الأخرى. وخيار Win+V، وهو مطفأ أصلًا، يراقب مفتاح V أيضًا.

**ولا تكتفِ بكلامنا:**

- **اقرأ الشيفرة:** كلها في هذا المستودع.
- **انظر من أين جاء الملفان:** يبنيهما GitHub من هذه الشيفرة، لا جهازنا: [بناء 4.7.0](https://github.com/alimwork85-web/hafaclip/actions/runs/51728282598).
- **تحقق من ملفك:** شغّل في PowerShell الأمر `Get-FileHash HafaClip.Setup.4.7.0.exe` وقارن الناتج:

  | الملف | SHA-256 |
  |---|---|
  | `HafaClip.Setup.4.7.0.exe` | `510502dcadeb895c4fea17df90c05e69ca6fb7a8dc49210f69f7441e950a24f4` |
  | `HafaClip.Portable.4.7.0.zip` | `55b1de52f0532d9fe29078e40b6147693701c27e402b53953c37f79ea275cd36` |

- **افحصه بنفسك** في [VirusTotal](https://www.virustotal.com). وقد تتغير الأرقام قليلًا مع الوقت.

وإن وجدت في الشيفرة ما يقلقك [فافتح بلاغًا](https://github.com/alimwork85-web/hafaclip/issues/new).

### الخصوصية

ما تنسخه **لا يغادر جهازك أبدًا**. يُحفظ السجل على جهازك فقط في `%APPDATA%\edge-clipboard` (الملف `items.json` ونسخته الاحتياطية `items.json.bak` ومجلد `images`)، ونص الصور يقرؤه Windows محليًا. الاتصال الوحيد بالإنترنت فحص يومي لرقم آخر إصدار على GitHub، لا يرسل شيئًا عنك أو عن حافظتك، ويمكن إيقافه من الإعدادات (**تنبيه بالإصدارات الجديدة**). إلغاء التثبيت لا يحذف مجلد البيانات، فاحذفه بنفسك إن أردت مسح السجل.

### ملاحظاتك ومشاركتك مرحّب بها

نحن مستعدّون دائمًا لسماع مقترحاتكم بخصوص التطبيق، وسعداء بأي مشاركة أو مساهمة في تطويره، وبالتفاعل السريع مع أي مشكلة يواجهها المستخدم:

- **وجدت مشكلة أو شيئًا غير واضح؟** [افتح بلاغًا (Issue)](https://github.com/alimwork85-web/hafaclip/issues/new) واذكر ما فعلت، وما توقعت، وما حدث (صورة الشاشة تساعد كثيرًا).
- **عندك فكرة أو اقتراح؟** افتح بلاغًا واشرحه؛ كل فكرة تُقرأ، صغيرة كانت أو كبيرة.
- **تريد المساعدة في التطوير؟** طلبات الدمج (Pull requests) مرحّب بها: إصلاحات، أو مزايا، أو ترجمة لغات أخرى، أو توثيق، أو تصميم. وللتغييرات الكبيرة افتح بلاغًا أولًا لنتفق على الطريقة.
- **أعجبك؟** نجمة ⭐ للمستودع ومشاركته مع أصدقائك تساعد غيرك على الوصول إليه.

يمكنك الكتابة بالعربية أو الإنجليزية.

### المطوّر والناشر

**Ali Alhumedi**

</div>

## Developer and publisher

**Ali Alhumedi** · [@alimwork85-web](https://github.com/alimwork85-web)

## License

[MIT](LICENSE) © 2026 **Ali Alhumedi**
