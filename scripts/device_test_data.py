"""Upgrades from the last release on a clean Windows machine and tries to lose the history, as a user could.

Run by .github/workflows/device-test.yml: python scripts/device_test_data.py <old setup.exe> <new setup.exe> <version>
Writes device-test/data-results.json and screenshots; exits 1 when any check fails.
"""
import ctypes
import ctypes.wintypes as W
import json
import os
import subprocess
import sys
import time
import traceback
import winreg

import uiautomation as auto
from PIL import ImageGrab

sys.stdout.reconfigure(encoding="utf-8")
OUT = "device-test"
os.makedirs(OUT, exist_ok=True)
old_setup, new_setup, version = sys.argv[1:4]
exe = os.path.join(os.environ["LOCALAPPDATA"], "HafaClip", "hafaclip.exe")
data = os.path.join(os.environ["APPDATA"], "edge-clipboard")
results, app, h = [], None, None
u, k = ctypes.windll.user32, ctypes.WinDLL("kernel32", use_last_error=True)
u.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
sw, sh = u.GetSystemMetrics(0), u.GetSystemMetrics(1)
k.CreateFileW.restype = k.GlobalAlloc.restype = k.GlobalLock.restype = ctypes.c_void_p
k.CreateFileW.argtypes = [W.LPCWSTR, W.DWORD, W.DWORD, ctypes.c_void_p, W.DWORD, W.DWORD, ctypes.c_void_p]
k.GlobalAlloc.argtypes = [W.UINT, ctypes.c_size_t]
k.GlobalLock.argtypes = k.GlobalUnlock.argtypes = k.CloseHandle.argtypes = [ctypes.c_void_p]
u.SetClipboardData.argtypes = [W.UINT, ctypes.c_void_p]


def check(name, ok, detail=""):
    results.append({"check": name, "ok": bool(ok), "detail": str(detail)})
    print(("PASS " if ok else "FAIL ") + name + (f"  ({detail})" if detail != "" else ""), flush=True)


def shot(name):
    ImageGrab.grab(all_screens=True).save(os.path.join(OUT, f"data-{name}.png"))


def until(what, seconds=15):
    end = time.time() + seconds
    while True:
        try:
            got = what()
        except (OSError, ValueError):
            got = None
        if got or time.time() > end:
            return got
        time.sleep(0.3)


def path(name):
    return os.path.join(data, name)


def items():
    return json.load(open(path("items.json"), encoding="utf-8"))


def texts():
    return [i.get("text") for i in items()]


def files(start):
    return [f for f in os.listdir(data) if f.startswith(start)]


def find_win():
    found = []

    @ctypes.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def cb(w, _):
        pid = W.DWORD()
        u.GetWindowThreadProcessId(w, ctypes.byref(pid))
        buf = ctypes.create_unicode_buffer(64)
        u.GetWindowTextW(w, buf, 64)
        if pid.value == app.pid and buf.value == "HafaClip" and u.IsWindowVisible(w):
            found.append(w)
        return True

    u.EnumWindows(cb, 0)
    return found[0] if found else None


def start(**env):
    global app, h
    u.SetCursorPos(sw // 2, sh // 2)
    app = subprocess.Popen([exe], env={**os.environ, **env})
    h = until(find_win, 90)
    time.sleep(3)


def stop():
    app.kill()
    app.wait()
    time.sleep(1)


def closed():
    return bool(u.GetWindowLongW(h, -20) & 0x20)


def open_panel():
    u.SetCursorPos(sw // 2, sh // 2)
    until(closed, 5)
    u.SetCursorPos(0, sh // 2)
    until(lambda: not closed(), 6)
    u.SetCursorPos(60, sh // 2)
    time.sleep(1)


def controls(kind=None):
    all_ = [c for c, _ in auto.WalkControl(auto.ControlFromHandle(h), maxDepth=40)]
    return [c for c in all_ if not kind or c.ControlTypeName == kind + "Control"]


def on_screen(c):
    b = c.BoundingRectangle
    return b.width() > 0 and b.height() > 0 and 0 <= b.ycenter() < sh


def button(label):
    return until(lambda: next((c for c in controls("Button") if c.Name == label and on_screen(c)), None), 6)


def click(c):
    if not c:
        return False
    b = c.BoundingRectangle
    u.SetCursorPos(b.xcenter(), b.ycenter())
    time.sleep(0.3)
    u.mouse_event(2, 0, 0, 0, 0)
    time.sleep(0.05)
    u.mouse_event(4, 0, 0, 0, 0)
    time.sleep(0.7)
    return True


def said(part):
    """The panel's own words that contain `part`."""
    return next((c.Name for c in controls("Text") if part in c.Name), None)


def spot(text):
    """Where a card's text shows."""
    return next((c for c in controls("Text") if c.Name and text in c.Name and on_screen(c)), None)


def delete(text):
    c = until(lambda: spot(text), 6)
    if not c:
        return False
    b = c.BoundingRectangle
    u.SetCursorPos(b.xcenter(), b.ycenter())  # its buttons show while the cursor is on it
    time.sleep(0.7)
    return click(button("Delete"))


def copy(text, hidden=False):
    """Puts text on the clipboard; `hidden` marks it the way password managers do."""
    raw = text.encode("utf-16le") + b"\0\0"
    if not until(lambda: u.OpenClipboard(None), 3):
        return
    u.EmptyClipboard()
    formats = [(u.RegisterClipboardFormatW("ExcludeClipboardContentFromMonitorProcessing"), b"\0\0\0\0")] if hidden else []
    for fmt, content in formats + [(13, raw)]:
        m = k.GlobalAlloc(2, len(content))
        ctypes.memmove(k.GlobalLock(m), content, len(content))
        k.GlobalUnlock(m)
        u.SetClipboardData(fmt, m)
    u.CloseClipboard()


def install(setup):
    return subprocess.run([setup, "/S"], timeout=300).returncode


def patch_settings(**patch):
    file = path("settings.json")  # there only once a setting was changed
    saved = json.load(open(file, encoding="utf-8")) if os.path.exists(file) else {}
    json.dump({**saved, **patch}, open(file, "w", encoding="utf-8"))


def flood(label):
    """Swaps an ordinary text for a hidden one again and again, in a history of its own; returns what leaked."""
    own = os.path.abspath(f"flood-{label}")
    os.makedirs(own)
    start(EDGE_CLIPBOARD_DATA=own)
    end = time.time() + 45
    n = 0
    while time.time() < end:
        n += 1
        copy(f"ordinary {n}")
        copy(f"SECRET {n}", hidden=True)
    copy("ordinary last")
    time.sleep(3)
    kept = [i.get("text") for i in json.load(open(os.path.join(own, "items.json"), encoding="utf-8"))]
    stop()
    leaked = [t for t in kept if t and t.startswith("SECRET")]
    print(f"INFO {label}: {n} swaps, {len(kept)} kept, {len(leaked)} hidden ones leaked", flush=True)
    return kept, leaked


def upgrade():
    global app
    check("the last release installs", install(old_setup) == 0)
    flood("old")
    start()
    for t in ("first مرحبا", "second", "third"):
        copy(t)
        until(lambda: t in texts(), 8)
    subprocess.run(["powershell", "-NoProfile", "-STA", "-Command",
                    "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; $b = New-Object Drawing.Bitmap 80,40;"
                    "[Drawing.Graphics]::FromImage($b).Clear('Teal'); [Windows.Forms.Clipboard]::SetImage($b)"], timeout=60)
    until(lambda: any(i["kind"] == "image" for i in items()), 8)
    time.sleep(2)
    stop()
    patch_settings(ignoredApps=["keepass.exe"], theme="forest", language="en", panelHeight="large")
    start()
    before = items()
    check("the last release holds a history to upgrade", len(before) == 4, [i["kind"] for i in before])
    check("the new version installs over the running one", install(new_setup) == 0)
    subprocess.run(["taskkill", "/IM", "hafaclip.exe", "/F"], capture_output=True)
    time.sleep(1)
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Uninstall\HafaClip") as key:
        check("Installed apps shows the new version", winreg.QueryValueEx(key, "DisplayVersion")[0] == version)
    start()
    check("the history came through the upgrade whole", items() == before, len(items()))
    settings = json.load(open(path("settings.json"), encoding="utf-8"))
    check("the settings came through", settings["ignoredApps"] == ["keepass.exe"] and settings["theme"] == "forest")
    check("it has a backup from the first start", until(lambda: json.load(open(path("items.json.bak"), encoding="utf-8")) == before, 5))
    open_panel()
    shot("1-upgraded")
    check("nothing to warn about", not said("damaged") and not said("could not"))


def undo():
    before = items()
    open_panel()
    check("a card's Delete works", delete("second") and until(lambda: "second" not in texts(), 5))
    shot("2-undo")
    check("Undo puts it back in its place", click(button("Undo")) and until(lambda: items() == before, 5))
    check("Clear all asks, then clears", click(button("Clear all")) and click(button("Confirm?")) and until(lambda: items() == [], 5))
    shot("3-cleared")
    image = os.listdir(path("images"))
    check("the image waits for the undo", len(image) == 1, image)
    check("Undo brings the whole history back", click(button("Undo")) and until(lambda: items() == before, 5))
    check("the image is back too", os.listdir(path("images")) == image)
    click(button("Clear all"))
    click(button("Confirm?"))
    until(lambda: items() == [], 5)
    check("left alone, the image goes when the time is up", until(lambda: not os.listdir(path("images")), 20))
    check("and Undo is no longer offered", not until(lambda: spot("Undo"), 1))


def damage():
    for t in ("one", "two", "three"):
        copy(t)
        until(lambda: t in texts(), 8)
    time.sleep(1)
    stop()
    open(path("items.json"), "wb").write(b"\0" * 300)  # what a power cut can leave
    start()
    open_panel()
    check("a damaged history is restored", texts() == ["three", "two", "one"], texts())
    check("and the panel says so", said("restored from its backup"))
    shot("4-restored")
    check("the damaged file is kept", files("items.json.corrupt-"))
    check("Close puts the notice away", click(button("Close")) and not said("restored from its backup"))

    stop()
    held = k.CreateFileW(path("items.json"), 0x80000000, 0, None, 3, 0, None)
    start()
    open_panel()
    check("a held history: the panel says so", said("holding the history file"))
    shot("5-held")
    copy("while held")
    time.sleep(3)
    k.CloseHandle(held)
    check("a held history comes back, with what was copied meanwhile",
          until(lambda: texts() == ["while held", "three", "two", "one"], 12), texts())

    os.mkdir(path("items.json.tmp"))
    copy("while the disk refuses")
    time.sleep(2)
    open_panel()
    check("a failed save: the panel says so", said("could not be saved"))
    shot("6-unsaved")
    os.rmdir(path("items.json.tmp"))
    check("it is saved once it can be", until(lambda: "while the disk refuses" in texts(), 8))

    stop()
    open(path("settings.json"), "w").close()
    start()
    open_panel()
    check("damaged settings: the panel says so", said("settings file was damaged"))
    shot("7-settings")
    check("the damaged settings are kept", files("settings.json.corrupt-"))


def long_history():
    stop()
    now = int(time.time() * 1000)
    many = [{"id": f"i{n}", "createdAt": now - n * 60000, "pinned": False, "kind": "text", "text": f"line number {n}"} for n in range(907)]
    json.dump(many, open(path("items.json"), "w"))
    patch_settings(language="en", panelHeight="large")
    start()
    open_panel()
    check("a long history opens", spot("line number 0"))
    u.SetCursorPos(150, sh // 2)
    end = time.time() + 60
    while time.time() < end and not spot("line number 906"):
        for _ in range(40):
            u.mouse_event(0x800, 0, 0, ctypes.c_uint(-1200).value, 0)
            time.sleep(0.02)
        time.sleep(0.5)
    check("the wheel reaches the last item", spot("line number 906"), f"{60 - (end - time.time()):.0f}s")
    shot("8-last-item")


try:
    for part in (upgrade, undo, damage, long_history):
        print("#", part.__name__, flush=True)
        try:
            part()
        except Exception:
            traceback.print_exc()
            shot(f"error-{part.__name__}")
            check(f"{part.__name__} ran to its end", False)
            if part is upgrade:
                raise SystemExit("the new version was not reached: nothing after this would test it")
    stop()
    kept, leaked = flood("new")
    check("no hidden copy gets into the history", not leaked, len(leaked))
    check("ordinary copies still do", "ordinary last" in kept, len(kept))
    check("no crash.log", not os.path.exists(path("crash.log")))
finally:
    if app and app.poll() is None:
        app.kill()
    json.dump(results, open(os.path.join(OUT, "data-results.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
failed = [r["check"] for r in results if not r["ok"]]
print(f"\n{len(results) - len(failed)}/{len(results)} passed; failed: {failed}", flush=True)
sys.exit(1 if failed else 0)
