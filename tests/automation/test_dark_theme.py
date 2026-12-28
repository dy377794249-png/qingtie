"""深色主题截图核对（不改系统主题，用 QINGTIE_FORCE_DARK 钩子）。

用法：
    pip install pillow
    python tests/automation/test_dark_theme.py

可选环境变量：
    QINGTIE_EXE   指定被测 exe，默认 <仓库>/dist/qingtie.exe
    QINGTIE_OUT   截图输出目录，默认 <仓库>/tests/automation/_out

产出 5 张截图，需人工核对对比度与元素错位：
    dark_01_panel            面板整体
    dark_02_hover            悬停行内操作按钮
    dark_03_filter_empty     分类过滤空状态
    dark_04_settings         设置窗口
    dark_05_settings_danger  设置窗口「存储与清理」组（危险操作分区）

注意：对比度以 src/ui.rs 的 Theme 令牌 hex 核算，系统色彩滤镜会让截图偏暖，
不要凭截图颜色判定对比度是否达标。
"""

import ctypes, ctypes.wintypes as wt, subprocess, time, os, sys
from PIL import ImageGrab

u = ctypes.windll.user32; k = ctypes.windll.kernel32
# 64 位句柄必须声明 restype，否则 ctypes 默认按 c_int 截断
k.GlobalAlloc.argtypes = [wt.UINT, ctypes.c_size_t]; k.GlobalAlloc.restype = wt.HGLOBAL
k.GlobalLock.argtypes = [wt.HGLOBAL]; k.GlobalLock.restype = ctypes.c_void_p
k.GlobalUnlock.argtypes = [wt.HGLOBAL]; k.GlobalUnlock.restype = wt.BOOL
u.OpenClipboard.argtypes = [wt.HWND]; u.OpenClipboard.restype = wt.BOOL
u.EmptyClipboard.restype = wt.BOOL
u.SetClipboardData.argtypes = [wt.UINT, wt.HANDLE]; u.SetClipboardData.restype = wt.HANDLE
u.CloseClipboard.restype = wt.BOOL
try: ctypes.windll.shcore.SetProcessDpiAwareness(2)
except Exception: u.SetProcessDPIAware()

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
EXE = os.environ.get("QINGTIE_EXE") or os.path.join(REPO, "dist", "qingtie.exe")
OUT = os.environ.get("QINGTIE_OUT") or os.path.join(HERE, "_out")
os.makedirs(OUT, exist_ok=True)
_PROC = None

class KEYBDINPUT(ctypes.Structure):
    _fields_ = [("wVk", wt.WORD), ("wScan", wt.WORD), ("dwFlags", wt.DWORD),
                ("time", wt.DWORD), ("dwExtraInfo", ctypes.POINTER(ctypes.c_ulong))]
class INPUT(ctypes.Structure):
    class _I(ctypes.Union):
        _fields_ = [("ki", KEYBDINPUT), ("pad", ctypes.c_byte * 32)]
    _fields_ = [("type", wt.DWORD), ("_input", _I)]
u.SendInput.argtypes = [wt.UINT, ctypes.POINTER(INPUT), ctypes.c_int]
assert ctypes.sizeof(INPUT) == 40

def send(vk, up=False):
    i = INPUT(type=1); i._input.ki.wVk = vk; i._input.ki.dwFlags = 2 if up else 0
    return u.SendInput(1, ctypes.byref(i), ctypes.sizeof(INPUT))

def hotkey(vk, ctrl=False, alt=False):
    mods = ([0x11] if ctrl else []) + ([0x12] if alt else [])
    for v in mods: send(v)
    send(vk); time.sleep(0.04); send(vk, True)
    for v in reversed(mods): send(v, True)
    time.sleep(0.15)

def set_text(s):
    u.OpenClipboard(None); u.EmptyClipboard()
    d = (s + "\0").encode("utf-16-le")
    h = k.GlobalAlloc(0x0002, len(d)); p = k.GlobalLock(h)
    ctypes.memmove(p, d, len(d)); k.GlobalUnlock(h)
    u.SetClipboardData(13, h); u.CloseClipboard()

EnumWindowsProc = ctypes.WINFUNCTYPE(ctypes.c_bool, wt.HWND, wt.LPARAM)
def find_cls(c):
    res = []
    def cb(h, l):
        b = ctypes.create_unicode_buffer(256); u.GetClassNameW(h, b, 256)
        if b.value == c: res.append(h)
        return True
    u.EnumWindows(EnumWindowsProc(cb), 0); return res[0] if res else 0

def shot(h, name, pad=16):
    r = wt.RECT(); u.GetWindowRect(h, ctypes.byref(r))
    im = ImageGrab.grab(bbox=(r.left-pad, r.top-pad, r.right+pad, r.bottom+pad), all_screens=True)
    p = os.path.join(OUT, name + ".png"); im.save(p); print("shot", name, im.size)

def main():
    if not os.path.isfile(EXE):
        print("找不到被测 exe:", EXE); return 2
    # 仅结束本脚本自己启动的实例；不要按映像名强杀全部 qingtie.exe（会误杀其它实例）
    global _PROC
    env = dict(os.environ); env["QINGTIE_FORCE_DARK"] = "1"
    _PROC = subprocess.Popen([EXE], cwd=os.path.dirname(EXE), env=env); time.sleep(1.3)
    for s in ["【验证码】您的验证码是 483920，5分钟内有效。",
              "https://item.jd.com/100012043978.html?utm_source=weixin",
              "13800138000",
              "老板，明天上午十点的会议改到下午两点。"]:
        set_text(s); time.sleep(0.35)
    panel = find_cls("QingTiePanel")
    if not panel:
        print("未找到 QingTiePanel"); return 1
    hotkey(0x56, alt=True); time.sleep(0.7)
    r = wt.RECT(); u.GetWindowRect(panel, ctypes.byref(r))
    w = r.right - r.left; sc = w / 600.0
    shot(panel, "dark_01_panel")

    pt = wt.POINT(0, 0); u.ClientToScreen(panel, ctypes.byref(pt))
    row_top = (98 + 1 * 60 + 2) * sc
    u.SetCursorPos(pt.x + int(w / 2), pt.y + int(row_top + 28 * sc)); time.sleep(0.35)
    shot(panel, "dark_02_hover")

    seg = (w - 24 * sc) / 6
    u.SetCursorPos(pt.x + int(12 * sc + 2 * seg + seg / 2), pt.y + int(75 * sc)); time.sleep(0.15)
    u.mouse_event(2, 0, 0, 0, 0); u.mouse_event(4, 0, 0, 0, 0); time.sleep(0.4)
    shot(panel, "dark_03_filter_empty")

    hotkey(0xBC, ctrl=True); time.sleep(1.0)
    st = find_cls("QingTieSettings")
    if st:
        shot(st, "dark_04_settings")
        # 切到「存储与清理」组，核对深色危险操作分区（danger_bg / danger_fill / danger_text）
        sr = wt.RECT(); u.GetWindowRect(st, ctypes.byref(sr))
        # TODO(beta.2)：设置窗默认 1100×720，下面分组导航点击坐标需按新 settings.rs 布局现场复核
        ssc = (sr.right - sr.left) / 1100.0
        sp = wt.POINT(0, 0); u.ClientToScreen(st, ctypes.byref(sp))
        u.SetCursorPos(sp.x + int(84 * ssc), sp.y + int(196 * ssc)); time.sleep(0.15)
        u.mouse_event(2, 0, 0, 0, 0); u.mouse_event(4, 0, 0, 0, 0); time.sleep(0.45)
        shot(st, "dark_05_settings_danger")
    print("截图目录:", OUT)
    return 0

if __name__ == "__main__":
    sys.exit(main())