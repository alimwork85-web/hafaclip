"""Installs a HafaClip installer on a clean Windows machine and uses it as a user would.

Run by .github/workflows/device-test.yml: python scripts/device_test.py <setup.exe> <version>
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

from PIL import ImageGrab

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


def hover_open():
    u.SetCursorPos(0, sh // 2)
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

# 6. Still running, nothing crashed.
check("app still running", app.poll() is None, app.poll())
check("no crash.log", not os.path.exists(os.path.join(roaming, "edge-clipboard", "crash.log")))
shot("4-desktop-end")

json.dump(results, open(os.path.join(OUT, "results.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
failed = [r["check"] for r in results if not r["ok"]]
print(f"\n{len(results) - len(failed)}/{len(results)} passed", flush=True)
app.kill()
sys.exit(1 if failed else 0)
