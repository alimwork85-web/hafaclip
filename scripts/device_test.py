"""Installs a HafaClip installer on a clean Windows machine and uses it as a user would.

Run by .github/workflows/device-test.yml: python scripts/device_test.py <setup.exe> <version> [portable.zip]
Writes device-test/results.json and screenshots; exits 1 when any check fails.
"""
import ctypes
import ctypes.wintypes as W
import glob
import json
import os
import subprocess
import sys
import time
import winreg
import zipfile

import uiautomation as auto
from PIL import ImageGrab

sys.stdout.reconfigure(encoding="utf-8")
OUT = "device-test"
os.makedirs(OUT, exist_ok=True)
results = []
u = ctypes.windll.user32
u.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))


def check(name, ok, detail=""):
    results.append({"check": name, "ok": bool(ok), "detail": str(detail)})
    print(("PASS " if ok else "FAIL ") + name + (f"  ({detail})" if detail != "" else ""), flush=True)


def shot(name):
    ImageGrab.grab(all_screens=True).save(os.path.join(OUT, name + ".png"))


setup, version = sys.argv[1], sys.argv[2]
local, roaming = os.environ["LOCALAPPDATA"], os.environ["APPDATA"]

# 1. Install, as a user would, but silently.
r = subprocess.run([setup, "/S"], timeout=300)
check("installer finished", r.returncode == 0, r.returncode)
exe = os.path.join(local, "HafaClip", "hafaclip.exe")
check("hafaclip.exe installed", os.path.exists(exe), exe)
try:
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Uninstall\HafaClip") as k:
        pub = winreg.QueryValueEx(k, "Publisher")[0]
        ver = winreg.QueryValueEx(k, "DisplayVersion")[0]
        uninst = winreg.QueryValueEx(k, "UninstallString")[0].strip('"')
    check("Installed apps: publisher", pub == "Ali Alhumedi", pub)
    check("Installed apps: version", ver == version, ver)
    check("Installed apps: uninstaller exists", os.path.exists(uninst), uninst)
except OSError as e:
    check("Installed apps entry", False, e)
start = glob.glob(os.path.join(roaming, r"Microsoft\Windows\Start Menu\Programs", "**", "HafaClip*.lnk"), recursive=True)
check("Start menu shortcut", start, start)
desktop = glob.glob(os.path.join(os.environ["USERPROFILE"], "Desktop", "HafaClip*.lnk"))
print("INFO desktop shortcut:", desktop, flush=True)

# 2. Start it and find its window.
app = subprocess.Popen([exe])


def find_win():
    found = []

    @ctypes.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def cb(h, _):
        pid = W.DWORD()
        u.GetWindowThreadProcessId(h, ctypes.byref(pid))
        buf = ctypes.create_unicode_buffer(64)
        u.GetWindowTextW(h, buf, 64)
        if pid.value == app.pid and buf.value == "HafaClip":
            found.append(h)
        return True

    u.EnumWindows(cb, 0)
    return found[0] if found else None


h = None
for _ in range(120):
    time.sleep(0.5)
    h = find_win()
    if h:
        break
check("window appears", h, h)
# The window exists hidden until the app has set it up; on a first start WebView2 builds its profile.
t0 = time.time()
while h and not u.IsWindowVisible(h) and time.time() - t0 < 90:
    time.sleep(0.25)
check("window is shown", h and u.IsWindowVisible(h), f"{time.time() - t0:.1f}s after it was created")
time.sleep(2)


def style():
    v = u.GetWindowLongW(h, -20) & 0xFFFFFFFF
    return {"tool": bool(v & 0x80), "appwindow": bool(v & 0x40000), "clickthrough": bool(v & 0x20)}


s = style()
check("no taskbar button at start (tool window, no APPWINDOW)", s["tool"] and not s["appwindow"], s)
sw, sh = u.GetSystemMetrics(0), u.GetSystemMetrics(1)


def hover_open(at=0.5):
    u.SetCursorPos(0, int(sh * at))
    for _ in range(40):
        time.sleep(0.1)
        if not style()["clickthrough"]:
            return True
    return False


def move_away():
    u.SetCursorPos(sw // 2, sh // 2)
    for _ in range(40):
        time.sleep(0.1)
        if style()["clickthrough"]:
            return True
    return False


# 3. Open and close the panel from the screen edge, three times.
for n in range(1, 4):
    opened = hover_open()
    so = style()
    if n == 1:
        time.sleep(0.6)
        shot("1-panel-open")
    closed = move_away()
    sc = style()
    check(f"edge opens the panel (round {n})", opened, so)
    check(f"panel closes when the cursor leaves (round {n})", closed, sc)
    check(f"still no taskbar button (round {n})", so["tool"] and sc["tool"] and not so["appwindow"] and not sc["appwindow"])

# 4. Copy text in another program: it lands in the history.
text = f"HafaClip device test {version} مرحبا 123"
subprocess.run(["powershell", "-NoProfile", "-Command", f"Set-Clipboard -Value '{text}'"], timeout=60)
items_file = os.path.join(roaming, "edge-clipboard", "items.json")
saved = False
for _ in range(30):
    time.sleep(0.5)
    if os.path.exists(items_file) and text in open(items_file, encoding="utf-8").read():
        saved = True
        break
check("copied text is saved to the history", saved, items_file)
hover_open()
time.sleep(0.8)
shot("2-history-with-copied-text")
move_away()

# 5. The page's render process dies: the panel must come back by itself.
out = subprocess.run(
    ["powershell", "-NoProfile", "-Command",
     "Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | "
     "Where-Object { $_.CommandLine -like '*edge-clipboard*' -and $_.CommandLine -like '*--type=renderer*' } | "
     "Select-Object -ExpandProperty ProcessId"],
    capture_output=True, text=True, timeout=60).stdout.split()
print("INFO renderers:", out, flush=True)
for pid in out:
    subprocess.run(["taskkill", "/PID", pid, "/F"], capture_output=True)
time.sleep(1)
u.SetCursorPos(0, sh // 2)
time.sleep(5)  # asked to open, no answer: reloaded after 3s
move_away()
time.sleep(3)
back = hover_open()
check("panel comes back after its page dies", bool(out) and back, f"renderers killed: {out}")
time.sleep(0.6)
shot("3-after-recovery")
move_away()



# 6. A left click on the tray icon opens the panel, and pasting goes to the program used before the click.
def wait_open(want, seconds=4):
    end = time.time() + seconds
    while time.time() < end:
        if style()["clickthrough"] != want:
            return True
        time.sleep(0.1)
    return False


def press(*vks):
    for vk in vks:
        u.keybd_event(vk, 0, 0, 0)
        time.sleep(0.03)
    for vk in reversed(vks):
        u.keybd_event(vk, 0, 2, 0)
    time.sleep(0.3)


def click_at(x, y):
    u.SetCursorPos(int(x), int(y))
    time.sleep(0.3)
    u.mouse_event(2, 0, 0, 0, 0)
    time.sleep(0.05)
    u.mouse_event(4, 0, 0, 0, 0)


def tray_icon():
    """The icon's centre, opening the hidden-icons flyout when it is there."""
    explorer = auto.ControlFromHandle(u.FindWindowW("Shell_TrayWnd", None)).ProcessId

    def find(words):
        seen = []
        for w in auto.GetRootControl().GetChildren():
            # The flyout may belong to another shell process, but never to the app itself.
            if w.ProcessId == app.pid or w.ClassName in ("Progman", "WorkerW", "TkTopLevel"):
                continue
            if w.ProcessId != explorer and "Xaml" not in w.ClassName and "Overflow" not in w.ClassName:
                continue
            for c, _ in auto.WalkControl(w, maxDepth=14):
                b = c.BoundingRectangle
                if c.Name and b.width() > 0:
                    seen.append(f"{w.ClassName}/{c.ControlTypeName}/{c.Name}")
                    if any(x in c.Name for x in words) and b.width() < 100:
                        return b.xcenter(), b.ycenter()
        print("INFO not found", words, "among", seen, flush=True)
        return None

    at = find(("HafaClip", "حافة"))
    if at:
        return at
    chevron = find(("Show Hidden", "Notification Chevron"))
    if not chevron:
        return None
    click_at(*chevron)
    time.sleep(1.5)
    at = find(("HafaClip", "حافة"))
    if at:
        return at
    # Some Windows versions do not expose the flyout: ask the shell where the icon is.
    return icon_rect()


def icon_rect():
    class Id(ctypes.Structure):
        _fields_ = [("size", W.DWORD), ("hwnd", W.HWND), ("uid", W.UINT), ("guid", ctypes.c_byte * 16)]

    owners = []

    @ctypes.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def cb(w, _):
        pid = W.DWORD()
        u.GetWindowThreadProcessId(w, ctypes.byref(pid))
        buf = ctypes.create_unicode_buffer(64)
        u.GetClassNameW(w, buf, 64)
        if pid.value == app.pid and buf.value == "tray_icon_app":
            owners.append(w)
        return True

    u.EnumWindows(cb, 0)
    for owner in owners:
        for uid in range(1, 20):
            rect = W.RECT()
            who = Id(ctypes.sizeof(Id), owner, uid)
            if ctypes.windll.shell32.Shell_NotifyIconGetRect(ctypes.byref(who), ctypes.byref(rect)) == 0:
                return (rect.left + rect.right) // 2, (rect.top + rect.bottom) // 2
    return None


def start_with(patch):
    """Starts the app again with some settings changed."""
    global app, h
    app.kill()
    app.wait()
    time.sleep(1)
    file = os.path.join(roaming, "edge-clipboard", "settings.json")
    saved = json.load(open(file, encoding="utf-8")) if os.path.exists(file) else {}
    json.dump({**saved, **patch}, open(file, "w", encoding="utf-8"))
    u.SetCursorPos(sw // 2, sh // 2)
    app = subprocess.Popen([exe])
    end = time.time() + 60
    h = None
    while time.time() < end and not (h and u.IsWindowVisible(h)):
        time.sleep(0.25)
        h = find_win()
    time.sleep(3)


pasted = os.path.abspath(os.path.join(OUT, "pasted.txt"))
notes = subprocess.Popen([sys.executable, "-c", f"""
import tkinter as tk
r = tk.Tk(); r.title('Notes'); r.geometry('500x200+{sw // 2 - 250}+{sh // 2 - 100}')
t = tk.Text(r); t.pack()
def save():
    open({pasted!r}, 'w', encoding='utf-8').write(t.get('1.0', 'end')); r.after(200, save)
save(); r.mainloop()"""])


def tray_open_and_paste(label):
    open(pasted, "w").close()
    click_at(sw // 2, sh // 2)
    time.sleep(0.5)
    at = tray_icon()
    check(f"tray icon found ({label})", at, at)
    if not at:
        return shot("tray-not-found")
    click_at(*at)
    opened = wait_open(True)
    time.sleep(0.8)
    shot(f"tray-{label}")
    check(f"left click on the tray icon opens the panel ({label})", opened, style())
    before = open(pasted, encoding="utf-8").read().count(text)
    press(0x28)  # down to the first card
    press(0x0D)  # Enter pastes it
    time.sleep(1.5)
    after = open(pasted, encoding="utf-8").read().count(text)
    check(f"it pastes into the program used before ({label})", after == before + 1, f"{before} -> {after}")
    u.SetCursorPos(sw // 2, sh // 2)
    wait_open(False)


time.sleep(2)
tray_open_and_paste("handle shown")

# 7. The handle at the top of the edge.
start_with({"handlePosition": "top", "handleLength": "short"})
check("handle at the top: opens there", hover_open(0.15))
time.sleep(0.6)
shot("5-handle-top")
move_away()
check("handle at the top: the middle of the edge does nothing", not hover_open(0.5))
move_away()

# 8. The handle hidden: the edge does nothing, the shortcut and the tray icon still open the panel.
start_with({"handleHidden": True, "handlePosition": "middle"})
shot("6-handle-hidden")
check("hidden handle: the edge does nothing", not hover_open())
u.SetCursorPos(sw // 2, sh // 2)
press(0x11, 0x12, 0x45)  # Ctrl+Alt+E
check("hidden handle: the shortcut opens the panel", wait_open(True))
press(0x11, 0x12, 0x45)
check("hidden handle: the shortcut closes it", wait_open(False))
time.sleep(1)
tray_open_and_paste("handle hidden")

# 8b. Win+V: off it is Windows' own; on it opens and closes the panel, and pasting still works.
click_at(sw // 2, sh // 2)
press(0x5B, 0x56)
check("Win+V off: does not open the panel", not wait_open(True, 2))
press(0x1B)
start_with({"handleHidden": False, "winV": True})
clip = u.GetClipboardSequenceNumber()
for n in range(1, 3):
    click_at(sw // 2, sh // 2)
    open(pasted, "w").close()
    time.sleep(0.6)
    before = open(pasted, encoding="utf-8").read().count(text)
    press(0x5B, 0x56)
    check(f"Win+V opens the panel (round {n})", wait_open(True))
    time.sleep(0.8)
    shot(f"8-win-v-{n}")
    press(0x5B, 0x56)
    check(f"Win+V closes it (round {n})", wait_open(False))
    time.sleep(0.6)
check("Win+V leaves the clipboard alone", u.GetClipboardSequenceNumber() == clip)
press(0x5B, 0x56)
wait_open(True)
time.sleep(0.8)
press(0x28)
press(0x0D)
time.sleep(1.5)
after = open(pasted, encoding="utf-8").read().count(text)
check("Win+V: Enter pastes into the program used before", after == before + 1, f"{before} -> {after}")
notes.kill()

# 8c. Export the history to a file, then import it back through Windows' own file window.
start_with({"winV": False, "language": "en"})


def page_controls():
    """What a screen reader finds in the panel."""
    return [c for c, _ in auto.WalkControl(auto.ControlFromHandle(h), maxDepth=40)]


def button(label):
    for _ in range(10):  # the page builds its accessibility tree when first asked
        b = next((c for c in page_controls() if c.ControlTypeName == "ButtonControl" and c.Name == label), None)
        if b:
            return b
        time.sleep(0.5)
    print("INFO no button", label, "among", [c.Name for c in page_controls() if c.Name][:60], flush=True)
    return None


def press_button(label):
    """Scrolls to a button and clicks it with the mouse; False when it is missing or off."""
    b = button(label)
    if not b or not b.IsEnabled:
        return False
    scroll = b.GetPattern(auto.PatternId.ScrollItemPattern)
    if scroll:
        scroll.ScrollIntoView()
        time.sleep(0.8)
    box = b.BoundingRectangle
    print("INFO click", label, box, flush=True)
    click_at(box.xcenter(), box.ycenter())
    time.sleep(1)
    return True


def backup_note():
    return " | ".join(c.Name for c in page_controls() if c.ControlTypeName == "TextControl"
                      and any(x in c.Name.lower() for x in ("backup", "replac", "merg", "file has")))


def windows_of(parent=None):
    out = []

    @ctypes.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def cb(w, _):
        pid = W.DWORD()
        u.GetWindowThreadProcessId(w, ctypes.byref(pid))
        buf = ctypes.create_unicode_buffer(64)
        u.GetClassNameW(w, buf, 64)
        if pid.value == app.pid and u.IsWindowVisible(w):
            out.append((w, buf.value))
        return True

    u.EnumChildWindows(parent, cb, 0) if parent else u.EnumWindows(cb, 0)
    return out


def answer_file_window(path):
    """Types a path into the open or save window and accepts it."""
    end = time.time() + 20
    box = None
    while time.time() < end and not box:
        time.sleep(0.3)
        box = next((w for w, c in windows_of() if c == "#32770"), None)
    if not box:
        return False
    time.sleep(2)
    shot(f"10-file-window-{int(time.time())}")
    edits = [w for w, c in windows_of(box) if c == "Edit" and u.GetDlgCtrlID(w) in (1001, 1148)]
    kept = ctypes.create_unicode_buffer(400)
    for _ in range(8):  # on a slow machine the window puts its suggested name back while it loads
        for w in edits:
            u.SendMessageW(w, 0xC, 0, ctypes.c_wchar_p(path))
        time.sleep(1.5)
        if edits:
            u.SendMessageW(edits[0], 0xD, 400, kept)
        if kept.value == path:
            break
    print("INFO file name box:", kept.value, flush=True)
    shot(f"10-file-window-{int(time.time())}-typed")
    u.PostMessageW(box, 0x111, 1, 0)
    time.sleep(3)
    return bool(edits)


def history():
    return open(items_file, encoding="utf-8").read()


backup = os.path.abspath(os.path.join(OUT, "نسخة backup.zip"))
hover_open()
time.sleep(1)
check("backup: Settings opens", press_button("Settings") and button("Export"))
count = len(json.loads(history()))
check("backup: Export opens the save window", press_button("Export") and answer_file_window(backup))
if not os.path.exists(backup):
    # The window may keep its suggested name or folder whatever is typed: find where the file went.
    since = time.time() - 120
    found = [os.path.join(r, f) for top in (os.environ["USERPROFILE"], os.path.splitdrive(os.getcwd())[0] + "\\")
             for r, _, fs in os.walk(top) for f in fs
             if f.endswith((".zip", ".part")) and os.path.getmtime(os.path.join(r, f)) > since]
    print("INFO not at the typed path; new files:", found, flush=True)
    backup = next((f for f in found if f.endswith(".zip")), backup)
names = zipfile.ZipFile(backup).namelist() if os.path.exists(backup) else []
check("backup: the file holds the history and settings", {"manifest.json", "settings.json", "items.json"} <= set(names), names)
check("backup: it says it is saved", "Backup saved" in backup_note(), backup_note())
shot("10-backup-saved")
check("backup: Import opens the file", press_button("Import") and answer_file_window(backup) and f"has {count} item" in backup_note(), backup_note())
check("backup: nothing new, so Merge is off", button("Merge") and press_button("Merge") is False)
press_button("Replace")
check("backup: Replace asks first", "Click Replace again" in backup_note() and len(json.loads(history())) == count)
shot("10-backup-replace")
press_button("Replace")
time.sleep(2)
check("backup: replaced, with everything back", "Replaced" in backup_note() and len(json.loads(history())) == count and text in history(), backup_note())
kept = glob.glob(os.path.join(roaming, "edge-clipboard", "backups", "before-import-*.zip"))
check("backup: the previous history was kept", len(kept) == 1, kept)
u.SetCursorPos(sw // 2, sh // 2)
check("backup: the panel closes afterwards", wait_open(False, 10))

# 9. Still running, nothing crashed.
check("app still running", app.poll() is None, app.poll())
check("no crash.log", not os.path.exists(os.path.join(roaming, "edge-clipboard", "crash.log")))
shot("4-desktop-end")

# 10. Uninstall the way winget does, with the app still running: no window to answer, and the history stays.
key = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\HafaClip"
try:
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as k:
        quiet = winreg.QueryValueEx(k, "QuietUninstallString")[0]
except OSError:
    quiet = ""
check("silent uninstall command registered", quiet.endswith("/S"), quiet)
if quiet:
    subprocess.run(quiet, timeout=60)
    end = time.time() + 30

    def listed():
        try:
            winreg.CloseKey(winreg.OpenKey(winreg.HKEY_CURRENT_USER, key))
            return True
        except OSError:
            return False

    while time.time() < end and (os.path.exists(exe) or listed()):
        time.sleep(0.5)
    time.sleep(2)
    check("silent uninstall removes the app", not os.path.exists(exe), exe)
    check("silent uninstall removes the Installed apps entry", not listed())
    check("silent uninstall keeps the history", os.path.exists(items_file), items_file)
    shot("7-after-uninstall")

# 11. The portable copy: everything beside it, nothing in the registry.
if len(sys.argv) > 3:
    app.kill()
    root = os.path.abspath("portable نسخة")
    with zipfile.ZipFile(sys.argv[3]) as z:
        z.extractall(root)
    home = os.path.join(root, "HafaClip")
    before = os.path.getmtime(items_file)
    app = subprocess.Popen([os.path.join(home, "HafaClip.exe")])
    end = time.time() + 90
    h = None
    while time.time() < end and not (h and u.IsWindowVisible(h)):
        time.sleep(0.25)
        h = find_win()
    time.sleep(3)
    check("portable: starts", h)
    check("portable: the edge opens the panel", hover_open())
    move_away()
    ptext = text + " portable"
    subprocess.run(["powershell", "-NoProfile", "-Command", f"Set-Clipboard -Value '{ptext}'"], timeout=60)
    time.sleep(3)
    pitems = os.path.join(home, "data", "items.json")
    check("portable: history is saved beside it", os.path.exists(pitems) and ptext in open(pitems, encoding="utf-8").read())
    check("portable: WebView2 files are beside it", os.path.isdir(os.path.join(home, "data", "webview")))
    check("portable: the installed copy's history is untouched", os.path.getmtime(items_file) == before)
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Run") as k:
            run = winreg.QueryValueEx(k, "HafaClip")[0]
    except OSError:
        run = ""
    check("portable: does not start with Windows", home.lower() not in run.lower(), run)
    at = tray_icon()
    if at:
        u.SetCursorPos(int(at[0]), int(at[1]))
        time.sleep(0.3)
        u.mouse_event(8, 0, 0, 0, 0)
        u.mouse_event(16, 0, 0, 0, 0)
        time.sleep(1)
    shot("9-portable-menu")
    menu = [c.Name for w in auto.GetRootControl().GetChildren() if w.ClassName == "#32768" for c, _ in auto.WalkControl(w, maxDepth=3)]
    check("portable: no 'Start with Windows' in its menu", any("Quit" in m for m in menu) and not any("Start with" in m for m in menu), menu)
    leave = next((c.BoundingRectangle for w in auto.GetRootControl().GetChildren() if w.ClassName == "#32768"
                  for c, _ in auto.WalkControl(w, maxDepth=3) if "Quit" in c.Name), None)
    if leave:
        click_at(leave.xcenter(), leave.ycenter())
    end = time.time() + 15
    while time.time() < end and app.poll() is None:
        time.sleep(0.3)
    check("portable: Quit closes it", app.poll() is not None, app.poll())
    check("portable: the history is whole after Quit", any(i.get("text") == ptext for i in json.load(open(pitems, encoding="utf-8"))))
    check("portable: no crash.log", not os.path.exists(os.path.join(home, "data", "crash.log")))

json.dump(results, open(os.path.join(OUT, "results.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
failed = [r["check"] for r in results if not r["ok"]]
print(f"\n{len(results) - len(failed)}/{len(results)} passed", flush=True)
app.kill()
sys.exit(1 if failed else 0)
