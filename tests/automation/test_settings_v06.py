"""轻贴设置窗口验收（v0.6.0 · Issue #2 可滚动/可调整大小/尺寸记忆 + Issue #3 分组导航）。

用法：
    pip install pillow
    python tests/automation/test_settings_v06.py

覆盖：
    A. 分组导航（宽窗口 660×540）：默认打开为「通用」；左侧栏依次切换内容处理/隐私/存储与清理/关于，
       每个分组的控件真实可点（链接净化、敏感自动清除、历史上限、暂停监听），关闭后再开记住上次分组
    B. 键盘切换：Tab / Shift+Tab / ← / → 循环切换分组，切换后控件命中正确，分组切换重置滚动
    C. 真实鼠标拖拽缩放：660→560 跨过 600 断点自动改为顶部标签导航；540→420；尺寸写入 config.json，
       重开恢复且处于窄模式
    D. 最小尺寸 420×360：顶部五标签不挤压内容区（最右段仍可点）；End/Home/滚轮/拖滚动条/点轨道翻页
       均可到达底部「清空…」并弹确认框；滚出视口不响应；切换分组后滚动归零
    E. 模拟小工作区（QINGTIE_FORCE_WORK_AREA=560x420）：窗口收敛为 544×404 落在屏幕内，窄模式可滚动
       到底部，自动收敛的尺寸不写入记忆

注意：
    - 脚本会真实操作鼠标，运行期间不要动输入设备。
    - 会结束正在运行的 qingtie.exe，并清空其同目录 data\\ 下的测试数据与配置。
    - 布局常量必须与 src/settings.rs 同步。
"""

import ctypes, ctypes.wintypes as wt, subprocess, time, os, sys, json, shutil
from PIL import ImageGrab

u = ctypes.windll.user32
k = ctypes.windll.kernel32
try: ctypes.windll.shcore.SetProcessDpiAwareness(2)
except Exception: u.SetProcessDPIAware()

u.SendMessageW.argtypes = [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM]; u.SendMessageW.restype = wt.LPARAM
u.PostMessageW.argtypes = [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM]; u.PostMessageW.restype = wt.BOOL
u.GetWindowTextW.argtypes = [wt.HWND, wt.LPWSTR, ctypes.c_int]; u.GetWindowTextW.restype = ctypes.c_int
u.GetClassNameW.argtypes = [wt.HWND, wt.LPWSTR, ctypes.c_int]; u.GetClassNameW.restype = ctypes.c_int
u.GetClientRect.argtypes = [wt.HWND, ctypes.POINTER(wt.RECT)]; u.GetClientRect.restype = wt.BOOL
u.GetWindowRect.argtypes = [wt.HWND, ctypes.POINTER(wt.RECT)]; u.GetWindowRect.restype = wt.BOOL
u.ClientToScreen.argtypes = [wt.HWND, ctypes.POINTER(wt.POINT)]; u.ClientToScreen.restype = wt.BOOL
u.GetDpiForWindow.argtypes = [wt.HWND]; u.GetDpiForWindow.restype = wt.UINT
u.IsWindowVisible.argtypes = [wt.HWND]; u.IsWindowVisible.restype = wt.BOOL
u.SetForegroundWindow.argtypes = [wt.HWND]; u.SetForegroundWindow.restype = wt.BOOL
u.SetCursorPos.argtypes = [ctypes.c_int, ctypes.c_int]; u.SetCursorPos.restype = wt.BOOL
u.SetWindowPos.argtypes = [wt.HWND, wt.HWND, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, wt.UINT]
u.SetWindowPos.restype = wt.BOOL
u.SystemParametersInfoW.argtypes = [wt.UINT, wt.UINT, ctypes.c_void_p, wt.UINT]
u.SystemParametersInfoW.restype = wt.BOOL
u.mouse_event.argtypes = [wt.DWORD, wt.DWORD, wt.DWORD, wt.DWORD, ctypes.c_void_p]
k.GlobalAlloc.argtypes = [wt.UINT, ctypes.c_size_t]; k.GlobalAlloc.restype = wt.HGLOBAL
k.GlobalLock.argtypes = [wt.HGLOBAL]; k.GlobalLock.restype = ctypes.c_void_p
k.GlobalUnlock.argtypes = [wt.HGLOBAL]; k.GlobalUnlock.restype = wt.BOOL
u.OpenClipboard.argtypes = [wt.HWND]; u.OpenClipboard.restype = wt.BOOL
u.EmptyClipboard.restype = wt.BOOL
u.SetClipboardData.argtypes = [wt.UINT, wt.HANDLE]; u.SetClipboardData.restype = wt.HANDLE
u.CloseClipboard.restype = wt.BOOL

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
EXE = os.environ.get("QINGTIE_EXE") or os.path.join(REPO, "dist", "qingtie.exe")
OUT = os.environ.get("QINGTIE_OUT") or os.path.join(HERE, "_out")
DATA = os.path.join(os.path.dirname(EXE), "data")
os.makedirs(OUT, exist_ok=True)

# ---------- 布局常量（必须与 src/settings.rs 同步，单位逻辑像素） ----------
WIN_W, WIN_H = 660.0, 540.0
MIN_W, MIN_H = 420.0, 360.0
SIDEBAR_W = 168.0
BREAKPOINT = 600.0
HEADER_WIDE, HEADER_NARROW = 78.0, 144.0
FOOTER_H = 62.0
ROW_H, RH52, GAP = 44.0, 52.0, 10.0
GROUP_COUNT = 5
# 各组内容总高：通用 / 内容处理 / 隐私 / 存储与清理 / 关于
GROUP_H = [3 * ROW_H + 16.0, 2 * ROW_H + 32.0, 2 * ROW_H + 32.0, 3 * ROW_H + GAP + 2 * RH52 + 16.0, 3 * ROW_H + 16.0]

def is_wide(w): return w >= BREAKPOINT
def header_h(w): return HEADER_WIDE if is_wide(w) else HEADER_NARROW
def side_w(w): return SIDEBAR_W if is_wide(w) else 0.0
def card_l(w): return side_w(w) + 24.0
def card_r(w): return w - 24.0
def max_scroll(w, h, group=3): return max(0.0, GROUP_H[group] - (h - FOOTER_H - header_h(w)))
def nav_center(w, i):
    """第 i 个分组导航项中心：宽模式左侧栏项，窄模式顶部标签"""
    if is_wide(w):
        return 84.0, 72.0 + i * 36.0 + 16.0
    tw = int(w - 48.0 - 2 * (GROUP_COUNT - 1)) // GROUP_COUNT
    return 24.0 + i * (tw + 2) + tw / 2.0, 64.0
def seg_x(w, i): return (card_r(w) - 14.0) - (3 - i) * 56.0 - 28.0
def toggle_xy(w, cy): return card_r(w) - 36.0, cy
def clear_x(w): return card_r(w) - 48.0
def done_xy(w, h): return w - 60.0, h - 31.0
def scroll_x(w): return w - 11.0
def ct(w, scroll): return header_h(w) - scroll
def row_cy(w, scroll, i): return ct(w, scroll) + i * ROW_H + ROW_H / 2.0
def clear_cy(w, scroll): return ct(w, scroll) + 3 * ROW_H + GAP + RH52 / 2.0

# ---------- 输入 ----------
class KEYBDINPUT(ctypes.Structure):
    _fields_ = [("wVk", wt.WORD), ("wScan", wt.WORD), ("dwFlags", wt.DWORD),
                ("time", wt.DWORD), ("dwExtraInfo", ctypes.POINTER(ctypes.c_ulong))]
class INPUT(ctypes.Structure):
    class _I(ctypes.Union):
        _fields_ = [("ki", KEYBDINPUT), ("pad", ctypes.c_byte * 32)]
    _fields_ = [("type", wt.DWORD), ("_input", _I)]
u.SendInput.argtypes = [wt.UINT, ctypes.POINTER(INPUT), ctypes.c_int]
assert ctypes.sizeof(INPUT) == 40, "x64 下 INPUT 必须 40 字节，否则 SendInput 静默失败"

def send(vk, up=False):
    i = INPUT(type=1); i._input.ki.wVk = vk
    i._input.ki.dwFlags = 0x0002 if up else 0
    return u.SendInput(1, ctypes.byref(i), ctypes.sizeof(INPUT))

def hotkey(vk, ctrl=False, alt=False):
    mods = ([0x11] if ctrl else []) + ([0x12] if alt else [])
    for v in mods: send(v)
    send(vk); time.sleep(0.04); send(vk, True)
    for v in reversed(mods): send(v, True)
    time.sleep(0.12)

def tap(vk, shift=False):
    if shift: send(0x10); time.sleep(0.03)
    send(vk); time.sleep(0.03); send(vk, True)
    if shift: send(0x10, True)
    time.sleep(0.16)

def set_text(s):
    if not u.OpenClipboard(None):
        raise RuntimeError("OpenClipboard 失败")
    try:
        u.EmptyClipboard()
        data = (s + "\0").encode("utf-16-le")
        h = k.GlobalAlloc(0x0002, len(data))
        p = k.GlobalLock(h)
        ctypes.memmove(p, data, len(data)); k.GlobalUnlock(h)
        u.SetClipboardData(13, h)
    finally:
        u.CloseClipboard()

# ---------- 窗口 ----------
EnumWindowsProc = ctypes.WINFUNCTYPE(ctypes.c_bool, wt.HWND, wt.LPARAM)
def find_cls(cls):
    res = []
    def cb(hwnd, lp):
        buf = ctypes.create_unicode_buffer(256); u.GetClassNameW(hwnd, buf, 256)
        if buf.value == cls: res.append(hwnd)
        return True
    u.EnumWindows(EnumWindowsProc(cb), 0)
    return res[0] if res else 0

def find_dialog(title):
    res = []
    def cb(hwnd, lp):
        buf = ctypes.create_unicode_buffer(128); u.GetClassNameW(hwnd, buf, 128)
        if buf.value == "#32770":
            tb = ctypes.create_unicode_buffer(256); u.GetWindowTextW(hwnd, tb, 256)
            if tb.value == title: res.append(hwnd)
        return True
    u.EnumWindows(EnumWindowsProc(cb), 0)
    return res[0] if res else 0

def wait_dialog(title, timeout=1.6):
    t0 = time.time()
    while time.time() - t0 < timeout:
        d = find_dialog(title)
        if d: return d
        time.sleep(0.05)
    return 0

def cancel_dialog(dlg):
    u.PostMessageW(dlg, 0x0111, 7, 0)  # WM_COMMAND / IDNO
    for _ in range(30):
        if not u.IsWindow(dlg): return True
        time.sleep(0.05)
    return False

def client_size(hwnd):
    r = wt.RECT(); u.GetClientRect(hwnd, ctypes.byref(r))
    return r.right - r.left, r.bottom - r.top

def win_rect(hwnd):
    r = wt.RECT(); u.GetWindowRect(hwnd, ctypes.byref(r))
    return r.left, r.top, r.right, r.bottom

def work_area():
    r = wt.RECT(); u.SystemParametersInfoW(0x0030, 0, ctypes.byref(r), 0)  # SPI_GETWORKAREA
    return r.left, r.top, r.right, r.bottom

def client_origin(hwnd):
    pt = wt.POINT(0, 0); u.ClientToScreen(hwnd, ctypes.byref(pt))
    return pt.x, pt.y

def click_client(hwnd, cx, cy):
    ox, oy = client_origin(hwnd)
    u.SetCursorPos(int(ox + cx), int(oy + cy)); time.sleep(0.14)
    u.mouse_event(0x0002, 0, 0, 0, None); time.sleep(0.04)
    u.mouse_event(0x0004, 0, 0, 0, None); time.sleep(0.32)

def click_l(hwnd, x, y, sc, pause=0.2):
    """按逻辑坐标点击"""
    click_client(hwnd, x * sc, y * sc); time.sleep(pause)

def drag_client(hwnd, x1, y1, x2, y2, steps=10):
    ox, oy = client_origin(hwnd)
    u.SetCursorPos(int(ox + x1), int(oy + y1)); time.sleep(0.15)
    u.mouse_event(0x0002, 0, 0, 0, None); time.sleep(0.12)
    for i in range(1, steps + 1):
        u.SetCursorPos(int(ox + x1 + (x2 - x1) * i / steps), int(oy + y1 + (y2 - y1) * i / steps))
        time.sleep(0.04)
    time.sleep(0.12)
    u.mouse_event(0x0004, 0, 0, 0, None); time.sleep(0.4)

def wheel_client(hwnd, cx, cy, notches):
    ox, oy = client_origin(hwnd)
    u.SetCursorPos(int(ox + cx), int(oy + cy)); time.sleep(0.15)
    data = 120 if notches > 0 else ctypes.c_uint32(-120).value
    for _ in range(abs(notches)):
        u.mouse_event(0x0800, 0, 0, data, None)  # MOUSEEVENTF_WHEEL，单格发送
        time.sleep(0.12)
    time.sleep(0.35)

def shot(hwnd, name, pad=16):
    l, t, r, b = win_rect(hwnd)
    img = ImageGrab.grab(bbox=(l - pad, t - pad, r + pad, b + pad), all_screens=True)
    p = os.path.join(OUT, name + ".png"); img.save(p); print("  shot", name, img.size)
    return p

PASS, FAIL = [], []
def check(name, cond, extra=""):
    (PASS if cond else FAIL).append(name)
    print(("  PASS " if cond else "  FAIL ") + name + ((" | " + str(extra)) if extra else ""))

# ---------- 应用控制 ----------
def kill_app():
    subprocess.run(["taskkill", "/IM", "qingtie.exe", "/F"], capture_output=True)
    time.sleep(0.5)

def clear_data(keep_history=False):
    if not os.path.isdir(DATA): return
    for f in (["config.json", "debug.log"] if keep_history else ["history.json", "config.json", "debug.json", "debug.log"]):
        p = os.path.join(DATA, f)
        if os.path.isfile(p): os.remove(p)
    if not keep_history:
        d = os.path.join(DATA, "images")
        if os.path.isdir(d): shutil.rmtree(d)

def launch(env_extra=None):
    env = dict(os.environ)
    if env_extra: env.update(env_extra)
    subprocess.Popen([EXE], cwd=os.path.dirname(EXE), env=env)
    time.sleep(1.3)

def open_settings():
    panel = find_cls("QingTiePanel")
    for _ in range(3):
        if panel and u.IsWindowVisible(panel): break
        hotkey(0x56, alt=True); time.sleep(0.7)
    l, t, r, b = win_rect(panel)
    w, h = r - l, b - t
    sc = w / 560.0
    sx = w - 12 * sc - 32 * sc
    sy = h - 40 * sc + (40 * sc - 26 * sc) / 2 + 13 * sc
    click_client(panel, sx, sy); time.sleep(0.9)
    st = find_cls("QingTieSettings")
    if st: u.SetForegroundWindow(st); time.sleep(0.15)
    return st

def read_config():
    p = os.path.join(DATA, "config.json")
    if not os.path.isfile(p): return {}
    try:
        with open(p, encoding="utf-8") as f: return json.load(f)
    except Exception:
        return {}

def read_history():
    p = os.path.join(DATA, "history.json")
    if not os.path.isfile(p): return []
    try:
        with open(p, encoding="utf-8") as f: return json.load(f)
    except Exception:
        return []

def verify_pause(st, w, cy, sc, label):
    """按实际行为验证「暂停监听」开关：暂停期间新复制不入库，恢复后入库一条"""
    before = len(read_history())
    click_l(st, *toggle_xy(w, cy), sc)
    set_text(f"暂停期间样本-{label}"); time.sleep(0.5)
    n1 = len(read_history())
    click_l(st, *toggle_xy(w, cy), sc)
    set_text(f"恢复后样本-{label}"); time.sleep(0.5)
    n2 = len(read_history())
    check(label, n1 == before and n2 == before + 1, f"before={before} paused={n1} resumed={n2}")

def dpi_scale(hwnd):
    d = u.GetDpiForWindow(hwnd)
    return (d if d >= 72 else 96) / 96.0

def set_client_size(hwnd, lw, lh, sc):
    u.SetWindowPos(hwnd, None, 0, 0, int(round(lw * sc)), int(round(lh * sc)), 0x0002 | 0x0004 | 0x0010)
    time.sleep(0.45)

def logical_size(st):
    sc = dpi_scale(st)
    cw, ch = client_size(st)
    return cw / sc, ch / sc, sc

def main():
    if not os.path.isfile(EXE):
        print("找不到被测 exe:", EXE); return 2
    kill_app()
    clear_data()
    launch()
    for s in ["设置窗口适配验收样本一", "设置窗口适配验收样本二", "设置窗口适配验收样本三"]:
        set_text(s); time.sleep(0.35)

    # ---------- A. 默认打开（宽模式）+ 五组导航 ----------
    st = open_settings()
    check("设置窗口打开并可见", st != 0 and u.IsWindowVisible(st) != 0)
    if not st: return 1
    lw, lh, sc = logical_size(st)
    print(f"  settings client={client_size(st)} scale={sc:.2f} logical={lw:.0f}x{lh:.0f}")
    check("默认尺寸 660×540", abs(lw - WIN_W) <= 1 and abs(lh - WIN_H) <= 1, f"{lw:.0f}x{lh:.0f}")
    l, t, r, b = win_rect(st); wl, wt_, wr, wb = work_area()
    check("默认窗口完整位于工作区内", l >= wl and t >= wt_ and r <= wr and b <= wb, f"win={(l,t,r,b)} work={(wl,wt_,wr,wb)}")
    check("默认宽度处于宽模式（左侧栏导航）", is_wide(lw))
    shot(st, "v06_01_settings_wide_group0")

    # 左侧栏 → 存储与清理（3）
    click_l(st, *nav_center(lw, 3), sc)
    shot(st, "v06_02_settings_wide_group3")
    click_l(st, seg_x(lw, 2), row_cy(lw, 0, 0), sc)  # 历史上限 500
    check("侧栏切到「存储与清理」后行内控件命中正确（历史上限→500）", read_config().get("history_limit") == 500,
          f"config={read_config().get('history_limit')}")

    # 左侧栏 → 隐私（2）
    click_l(st, *nav_center(lw, 2), sc)
    shot(st, "v06_03_settings_wide_group2")
    click_l(st, seg_x(lw, 1), row_cy(lw, 0, 1), sc)  # 敏感自动清除 30秒
    check("侧栏切到「隐私」后控件命中正确（敏感自动清除→30秒）", read_config().get("burn_secs") == 30,
          f"config={read_config().get('burn_secs')}")

    # 左侧栏 → 内容处理（1）
    click_l(st, *nav_center(lw, 1), sc)
    shot(st, "v06_04_settings_wide_group1")
    click_l(st, *toggle_xy(lw, row_cy(lw, 0, 1)), sc)  # 链接净化
    check("侧栏切到「内容处理」后开关命中正确（链接净化→关）", read_config().get("clean_links") is False,
          f"config={read_config().get('clean_links')}")
    click_l(st, *toggle_xy(lw, row_cy(lw, 0, 1)), sc)  # 恢复
    check("内容处理开关可切回（链接净化→开）", read_config().get("clean_links") is True)

    # 左侧栏 → 关于（4）
    click_l(st, *nav_center(lw, 4), sc)
    shot(st, "v06_05_settings_wide_group4")

    # 左侧栏 → 通用（0），暂停监听（按实际行为验证：暂停不入库、恢复入库）
    click_l(st, *nav_center(lw, 0), sc)
    verify_pause(st, lw, row_cy(lw, 0, 2), sc, "侧栏切回「通用」后暂停监听开关命中正确")

    # 停在「存储与清理」后关闭，验证下次打开恢复上次分组
    click_l(st, *nav_center(lw, 3), sc)
    click_l(st, *done_xy(lw, lh), sc)
    time.sleep(0.4)
    check("宽模式「完成」可点击并关闭设置", u.IsWindowVisible(st) == 0)

    # ---------- B. 恢复上次分组 + 键盘切换 ----------
    st = open_settings()
    lw, lh, sc = logical_size(st)
    click_l(st, seg_x(lw, 0), row_cy(lw, 0, 0), sc)  # 历史上限 100（只有分组 3 才在此位置）
    check("重开恢复上次查看的分组（存储与清理）", read_config().get("history_limit") == 100,
          f"config={read_config().get('history_limit')}")
    u.SetForegroundWindow(st); time.sleep(0.15)

    tap(0x09)  # Tab：3 → 4 关于
    tap(0x09)  # Tab：4 → 0 通用（循环）
    verify_pause(st, lw, row_cy(lw, 0, 2), sc, "Tab 循环切换分组到「通用」后开关可点")

    tap(0x09, shift=True)  # Shift+Tab：0 → 4
    tap(0x09, shift=True)  # Shift+Tab：4 → 3
    click_l(st, seg_x(lw, 3), row_cy(lw, 0, 0), sc)  # 历史上限 1000
    check("Shift+Tab 反向切换分组到「存储与清理」后控件可点", read_config().get("history_limit") == 1000,
          f"config={read_config().get('history_limit')}")

    tap(0x25)  # ←：3 → 2 隐私
    click_l(st, seg_x(lw, 0), row_cy(lw, 0, 1), sc)  # 敏感自动清除 关闭
    check("方向键 ← 切换到「隐私」后控件可点（敏感自动清除→关闭）", read_config().get("burn_secs") == 0,
          f"config={read_config().get('burn_secs')}")
    tap(0x27)  # →：2 → 3
    click_l(st, seg_x(lw, 2), row_cy(lw, 0, 2), sc)  # 容量上限 200M
    check("方向键 → 切回「存储与清理」后控件可点（容量上限→200M）", read_config().get("max_mb") == 200,
          f"config={read_config().get('max_mb')}")
    shot(st, "v06_06_settings_wide_keyboard_group3")

    # ---------- C. 真实拖拽缩放：宽→窄 断点切换 + 尺寸记忆 ----------
    cw, ch = client_size(st)
    drag_client(st, cw - 3, ch // 2, cw - 3 - 200, ch // 2)   # 右边缘左拖 100 逻辑像素：660→560
    cw2, ch2 = client_size(st)
    check("拖拽右边缘可调整宽度(660→560)", abs(cw2 / sc - 560) <= 2, f"{cw2 / sc:.0f}")
    lw2, lh2 = cw2 / sc, ch2 / sc
    check("宽度低于 600 断点后切换为顶部标签导航", not is_wide(lw2))
    click_l(st, *nav_center(lw2, 0), sc)  # 顶部标签「通用」
    verify_pause(st, lw2, row_cy(lw2, 0, 2), sc, "窄模式顶部标签可切换分组且开关可点")
    click_l(st, *nav_center(lw2, 3), sc)  # 回到存储与清理
    drag_client(st, cw2 // 2, ch2 - 3, cw2 // 2, ch2 - 3 - 240)  # 下边缘上拖 120 逻辑像素：540→420
    cw3, ch3 = client_size(st)
    check("拖拽下边缘可调整高度(540→420)", abs(ch3 / sc - 420) <= 2, f"{ch3 / sc:.0f}")
    shot(st, "v06_07_settings_narrow_560x420")
    cfg = read_config()
    check("拖拽后尺寸写入 config.json",
          cfg.get("settings_w") == round(cw3 / sc) and cfg.get("settings_h") == round(ch3 / sc),
          f"config={cfg.get('settings_w')}x{cfg.get('settings_h')}")
    click_l(st, *done_xy(cw3 / sc, ch3 / sc), sc)
    time.sleep(0.4)
    check("窄模式「完成」可点击并关闭设置", u.IsWindowVisible(st) == 0)

    st = open_settings()
    cw4, ch4 = client_size(st)
    lw4, lh4 = cw4 / sc, ch4 / sc
    check("重新打开恢复上次尺寸(560×420)并保持窄模式",
          abs(lw4 - 560) <= 2 and abs(lh4 - 420) <= 2 and not is_wide(lw4), f"{lw4:.0f}x{lh4:.0f}")
    # 窄屏下滚动到底再切走切回：滚动应归零
    u.SetForegroundWindow(st); time.sleep(0.15)
    tap(0x23)  # End
    tap(0x09, shift=True)  # 3 → 2
    tap(0x09)              # 2 → 3，分组切换重置滚动
    click_l(st, seg_x(lw4, 0), row_cy(lw4, 0, 0), sc)  # 历史上限 100（顶部行，未滚动才可点）
    check("切换分组后滚动归零（顶部「历史上限 100」可点）", read_config().get("history_limit") == 100,
          f"config={read_config().get('history_limit')}")

    # ---------- D. 最小尺寸 420×360：窄标签不挤压 + 滚动全路径 ----------
    set_client_size(st, 300, 200, sc)
    cwm, chm = client_size(st)
    lwm, lhm = cwm / sc, chm / sc
    check("最小尺寸约束 420×360", abs(lwm - MIN_W) <= 1.5 and abs(lhm - MIN_H) <= 1.5, f"{lwm:.0f}x{lhm:.0f}")
    u.SetForegroundWindow(st); time.sleep(0.15)
    # 420 宽下五个顶部标签：最右段「历史上限 1000」在内容区右缘，未被挤压
    click_l(st, seg_x(lwm, 3), row_cy(lwm, 0, 0), sc)
    check("420 宽窄窗口内容区未被挤压（最右段「1000」可点）", read_config().get("history_limit") == 1000,
          f"config={read_config().get('history_limit')}")
    click_l(st, seg_x(lwm, 0), row_cy(lwm, 0, 0), sc)  # 100
    check("420 宽最左段「100」可点", read_config().get("history_limit") == 100)
    shot(st, "v06_08_settings_min_420x360_top")
    max_sc = max_scroll(lwm, lhm)  # 262 - (360-62-144) = 108
    print(f"  420×360 group3 max_scroll={max_sc:.0f}")

    tap(0x23)  # End
    time.sleep(0.35)
    shot(st, "v06_09_settings_min_420x360_bottom")
    n_before = len(read_history())
    click_l(st, clear_x(lwm), clear_cy(lwm, max_sc), sc)
    dlg = wait_dialog("清空全部历史")
    check("End 滚到底后「清空…」可点击（弹出确认框）", dlg != 0)
    if dlg:
        check("取消确认框可关闭", cancel_dialog(dlg))
        time.sleep(0.35)
    check("取消确认不影响历史", len(read_history()) == n_before, f"entries={len(read_history())}")
    check("取消确认后设置窗口仍打开", u.IsWindowVisible(st) != 0)
    # 已滚到底：顶部第一行滚出视口，点原位置不应改掉历史上限
    click_l(st, seg_x(lwm, 2), row_cy(lwm, 0, 0), sc)  # 500 的原位置（视口外）
    check("滚出视口的控件不再响应点击", read_config().get("history_limit") == 100,
          f"config={read_config().get('history_limit')}")

    # 滚轮：Home 回顶后下滚 2 格（2×56=112 → 钳到 108）
    tap(0x24); time.sleep(0.3)
    wheel_client(st, 210 * sc, 200 * sc, -2)
    click_l(st, clear_x(lwm), clear_cy(lwm, max_sc), sc)
    dlg = wait_dialog("清空全部历史")
    check("滚轮下滚 2 格后「清空…」可点击（弹出确认框）", dlg != 0)
    if dlg: cancel_dialog(dlg)

    # 拖拽滚动条：Home 后把滑块从头拖到底
    tap(0x24); time.sleep(0.3)
    track_top, track_bot = header_h(lwm) + 4.0, lhm - FOOTER_H - 4.0
    drag_client(st, scroll_x(lwm) * sc, (track_top + 43) * sc, scroll_x(lwm) * sc, (track_bot - 2) * sc)
    shot(st, "v06_10_settings_min_scrollbar_dragged")
    click_l(st, clear_x(lwm), clear_cy(lwm, max_sc), sc)
    dlg = wait_dialog("清空全部历史")
    check("拖拽滚动条到底后「清空…」可点击（弹出确认框）", dlg != 0)
    if dlg: cancel_dialog(dlg)

    # 轨道点击翻页：Home 后点轨道底部一次（页长 view_h-40=114 ≥ 108）即到底
    tap(0x24); time.sleep(0.3)
    click_l(st, scroll_x(lwm), track_bot - 4.0, sc)
    shot(st, "v06_11_settings_min_track_click")
    click_l(st, clear_x(lwm), clear_cy(lwm, max_sc), sc)
    dlg = wait_dialog("清空全部历史")
    check("点击滚动条轨道可翻页（一次到底后清空按钮可点）", dlg != 0)
    if dlg: cancel_dialog(dlg)

    # 窄模式 Tab 切换分组：3 → 4 → 0，通用控件在顶部可点
    u.SetForegroundWindow(st); time.sleep(0.15)
    tap(0x09); tap(0x09)
    verify_pause(st, lwm, row_cy(lwm, 0, 2), sc, "窄模式 Tab 切到「通用」后开关命中正确")
    click_l(st, *done_xy(lwm, lhm), sc)
    time.sleep(0.4)
    check("最小尺寸下底部「完成」可点击关闭", u.IsWindowVisible(st) == 0)

    # ---------- E. 小工作区模拟（560×420，约 1280×720@150% 可用区） ----------
    kill_app()
    clear_data(keep_history=True)  # 只清 config.json，保留历史；上次拖拽记忆清空后重启回落默认 660×540
    launch({"QINGTIE_FORCE_WORK_AREA": "560x420"})
    st2 = open_settings()
    check("小工作区下设置窗口打开", st2 != 0 and u.IsWindowVisible(st2) != 0)
    lw6, lh6, sc2 = logical_size(st2)
    print(f"  small workarea client={client_size(st2)} logical={lw6:.0f}x{lh6:.0f}")
    check("窗口按工作区收敛(660×540→544×404)", abs(lw6 - 544) <= 1.5 and abs(lh6 - 404) <= 1.5, f"{lw6:.0f}x{lh6:.0f}")
    l, t, r, b = win_rect(st2); wl, wt_, wr, wb = work_area()
    check("收敛后的窗口完整位于真实屏幕内", l >= wl and t >= wt_ and r <= wr and b <= wb, f"win={(l,t,r,b)} work={(wl,wt_,wr,wb)}")
    check("小工作区下为窄模式（顶部标签）", not is_wide(lw6))
    shot(st2, "v06_12_settings_small_workarea")
    click_l(st2, *nav_center(lw6, 3), sc2)
    shot(st2, "v06_13_settings_small_workarea_group3")
    u.SetForegroundWindow(st2); time.sleep(0.15)
    tap(0x23); time.sleep(0.35)
    ms6 = max_scroll(lw6, lh6)
    click_l(st2, clear_x(lw6), clear_cy(lw6, ms6), sc2)
    dlg = wait_dialog("清空全部历史")
    check("小工作区下滚到底「清空…」可点击（弹出确认框）", dlg != 0)
    if dlg: cancel_dialog(dlg)
    click_l(st2, *done_xy(lw6, lh6), sc2); time.sleep(0.4)
    check("小工作区下「完成」可点击关闭", u.IsWindowVisible(st2) == 0)
    cfg = read_config()
    check("自动收敛的尺寸不写入记忆", cfg.get("settings_w", 0) == 0 and cfg.get("settings_h", 0) == 0,
          f"config={cfg.get('settings_w')}x{cfg.get('settings_h')}")

    kill_app()
    print("\n==== RESULT ====")
    print("PASS", len(PASS), "FAIL", len(FAIL))
    for f in FAIL: print("  FAILED:", f)
    print("截图目录:", OUT)
    return 1 if FAIL else 0

if __name__ == "__main__":
    sys.exit(main())