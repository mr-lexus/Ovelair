"""Inspect Ovelair's native windows from the Windows smoke test."""
import ctypes
import json
import sys
from ctypes import wintypes as win

user = ctypes.WinDLL("user32", use_last_error=True)
kernel = ctypes.WinDLL("kernel32", use_last_error=True)
user.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
kernel.OpenProcess.restype = win.HANDLE
kernel.QueryFullProcessImageNameW.argtypes = [
    win.HANDLE, win.DWORD, win.LPWSTR, ctypes.POINTER(win.DWORD)
]
kernel.CloseHandle.argtypes = [win.HANDLE]
callback = ctypes.WINFUNCTYPE(win.BOOL, win.HWND, win.LPARAM)
pid = int(sys.argv[1])
operation = sys.argv[2]
hud = None
driving = None
main = None
game = None


@callback
def visit(hwnd, _):
    global hud, main, game, driving
    owner = win.DWORD()
    user.GetWindowThreadProcessId(win.HWND(hwnd), ctypes.byref(owner))
    if owner.value == pid:
        title = ctypes.create_unicode_buffer(256)
        user.GetWindowTextW(win.HWND(hwnd), title, len(title))
        if title.value == "Ovelair HUD":
            hud = win.HWND(hwnd)
        elif title.value == "Ovelair Driving HUD":
            driving = win.HWND(hwnd)
        elif title.value == "Ovelair":
            main = win.HWND(hwnd)
    elif operation.startswith("game") and game is None and user.IsWindowVisible(win.HWND(hwnd)):
        proc = kernel.OpenProcess(0x1000, False, owner.value)
        if proc:
            try:
                path = ctypes.create_unicode_buffer(1024)
                n = win.DWORD(len(path))
                if kernel.QueryFullProcessImageNameW(proc, 0, path, ctypes.byref(n)):
                    if path.value.lower().endswith(
                        (r"\ac2-win64-shipping.exe", r"\acs.exe", r"\acs_x86.exe")
                    ):
                        game = win.HWND(hwnd)
            finally:
                kernel.CloseHandle(proc)
    return True


user.EnumWindows(visit, 0)
if operation == "driving":
    hud = driving
if not hud:
    raise RuntimeError("HUD HWND not found")
if operation == "focus-main":
    if not main or not user.IsWindowVisible(main):
        raise RuntimeError("Ovelair main window is unavailable")
    user.SetForegroundWindow(main)
user.GetForegroundWindow.restype = win.HWND
foreground = user.GetForegroundWindow()
flags = user.GetWindowLongW(hud, -20)
rect = win.RECT()
user.GetWindowRect(hud, ctypes.byref(rect))
result = {
    "visible": bool(user.IsWindowVisible(hud)),
    "mainForeground": bool(main and main.value == foreground),
    "hudForeground": hud.value == foreground,
    "mainVisible": bool(main and user.IsWindowVisible(main)),
    "mainMinimized": bool(main and user.IsIconic(main)),
    "mainMaximized": bool(main and user.IsZoomed(main)),
    "transparent": bool(flags & 0x20),
    "noactivate": bool(flags & 0x08000000),
    "rect": [rect.left, rect.top, rect.right, rect.bottom],
}
if operation == "close":
    user.PostMessageW(hud, 0x10, 0, 0)
elif operation == "close-main":
    if not main:
        raise RuntimeError("Main HWND not found")
    user.PostMessageW(main, 0x10, 0, 0)
elif operation.startswith("game"):
    if not game:
        raise RuntimeError("Simulator window not found")
    if operation == "game-minimize":
        user.ShowWindowAsync(game, 6)
    elif operation == "game-restore":
        user.ShowWindowAsync(game, 9)
    result["gameMinimized"] = bool(user.IsIconic(game))
    origin = win.POINT()
    user.GetClientRect(game, ctypes.byref(rect))
    user.ClientToScreen(game, ctypes.byref(origin))
    if operation == "game-input":
        user.WindowFromPoint.argtypes = [win.POINT]
        user.WindowFromPoint.restype = win.HWND
        point = win.POINT(origin.x + rect.right // 2, origin.y + rect.bottom // 2)
        owner = win.DWORD()
        game_owner = win.DWORD()
        user.GetWindowThreadProcessId(user.WindowFromPoint(point), ctypes.byref(owner))
        user.GetWindowThreadProcessId(game, ctypes.byref(game_owner))
        result["inputToGame"] = owner.value == game_owner.value
    result["game"] = [origin.x, origin.y, origin.x + rect.right, origin.y + rect.bottom]
print(json.dumps(result))
