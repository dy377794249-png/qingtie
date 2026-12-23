"""轻贴设置窗口验收（v0.6.0 · Issue #2：可滚动、可调整大小、尺寸记忆）。

用法：
    pip install pillow
    python tests/automation/test_settings_v06.py

覆盖：
    A. 默认尺寸 500×720 打开，窗口完整位于工作区内，「完成」可点击关闭
    B. 真实鼠标拖拽右/下边缘调整大小，尺寸写入 config.json，下次打开恢复
    C. 最小尺寸约束 420×360（程序化 SetWindowPos 更小会被钳回）
    D. 小窗口（500×360）下：Home 回顶命中正确；End 滚到底后「清空…」可点；
       滚轮滚动、拖拽自绘滚动条滚动均能到达底部；取消确认不产生副作用
    E. 模拟小工作区（QINGTIE_FORCE_WORK_AREA=1092x582，约 1366×768@125%）：
       高度收敛到 566，「完成」在屏幕内可点，滚到底部「清空…」可点，自动收敛尺寸不写入记忆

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
WIN_W, WIN_H = 500.0, 720.0
MIN_W, MIN_H = 420.0, 360.0
CONTENT_TOP, CONTENT_H, FOOTER_H = 74.0, 580.0, 62.0
ROW_H, RH52, GAP = 44.0, 52.0, 10.0
C1T = CONTENT_TOP
C3T = C1T + 4 * ROW_H + GAP + 4 * ROW_H + GAP  # 446
CLEAR_CENTER_Y = C3T + 2 * ROW_H + RH52 / 2      # 560
CLEAR_CENTER_X = lambda w: w - 24.0 - 14.0 - 68.0 + 34.0  # w - 72
SEG_LIMIT_X = lambda w, i: (w - 38.0) - (3 - i) * 56.0 - 28.0
SEG_ROW_LIMIT_Y = C1T + ROW_H + ROW_H / 2        # 140
SCROLL_X = lambda w: w - 11.0                    # 滚动条轨道中心

def max_scroll(h): return max(0.0, CONTENT_H - (h - FOOTER_H - CONTENT_TOP))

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

def tap(vk):
    send(vk); time.sleep(0.03); send(vk, True); time.sleep(0.12)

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

def dpi_scale(hwnd):
    d = u.GetDpiForWindow(hwnd)
    return (d if d >= 72 else 96) / 96.0

def set_client_size(hwnd, lw, lh, sc):
    u.SetWindowPos(hwnd, None, 0, 0, int(round(lw * sc)), int(round(lh * sc)), 0x0002 | 0x0004 | 0x0010)
    time.sleep(0.45)

def main():
    if not os.path.isfile(EXE):
        print("找不到被测 exe:", EXE); return 2
    kill_app()
    clear_data()
    launch()
    for s in ["设置窗口适配验收样本一", "设置窗口适配验收样本二", "设置窗口适配验收样本三"]:
        set_text(s); time.sleep(0.35)

    # ---------- A. 默认打开 ----------
    st = open_settings()
    check("设置窗口打开并可见", st != 0 and u.IsWindowVisible(st) != 0)
    if not st: return 1
    sc = dpi_scale(st)
    cw, ch = client_size(st)
    lw, lh = cw / sc, ch / sc
    print(f"  settings client={cw}x{ch} scale={sc:.2f} logical={lw:.0f}x{lh:.0f}")
    check("默认尺寸 500×720", abs(lw - WIN_W) <= 1 and abs(lh - WIN_H) <= 1, f"{lw:.0f}x{lh:.0f}")
    l, t, r, b = win_rect(st); wl, wt_, wr, wb = work_area()
    check("默认窗口完整位于工作区内", l >= wl and t >= wt_ and r <= wr and b <= wb, f"win={(l,t,r,b)} work={(wl,wt_,wr,wb)}")
    shot(st, "v06_01_settings_default")
    click_client(st, (lw - 60) * sc, (lh - 31) * sc)  # 「完成」中心
    time.sleep(0.4)
    check("默认尺寸下「完成」可点击并关闭设置", u.IsWindowVisible(st) == 0)

    # ---------- B. 真实拖拽缩放 + 尺寸记忆 ----------
    st = open_settings()
    cw, ch = client_size(st)
    drag_client(st, cw - 3, ch // 2, cw - 3 - 80, ch // 2)   # 右边缘左拖 40 逻辑像素
    cw2, ch2 = client_size(st)
    check("拖拽右边缘可调整宽度(500→460)", abs(cw2 / sc - 460) <= 2, f"{cw2 / sc:.0f}")
    drag_client(st, cw2 // 2, ch2 - 3, cw2 // 2, ch2 - 3 - 520)  # 下边缘上拖 260 逻辑像素
    cw3, ch3 = client_size(st)
    check("拖拽下边缘可调整高度(720→460)", abs(ch3 / sc - 460) <= 2, f"{ch3 / sc:.0f}")
    shot(st, "v06_02_settings_resized_460x460")
    cfg = read_config()
    check("拖拽后尺寸写入 config.json",
          cfg.get("settings_w") == round(cw3 / sc) and cfg.get("settings_h") == round(ch3 / sc),
          f"config={cfg.get('settings_w')}x{cfg.get('settings_h')}")
    # 调整后底部「完成」仍在新位置可点
    click_client(st, (cw3 / sc - 60) * sc, (ch3 / sc - 31) * sc)
    time.sleep(0.4)
    check("调整大小后「完成」仍在窗口底部可点击", u.IsWindowVisible(st) == 0)
    st = open_settings()
    cw4, ch4 = client_size(st)
    check("重新打开恢复上次尺寸(460×460)", abs(cw4 - cw3) <= 2 and abs(ch4 - ch3) <= 2, f"{cw4 / sc:.0f}x{ch4 / sc:.0f}")

    # ---------- C. 最小尺寸约束 ----------
    set_client_size(st, 300, 200, sc)
    cwm, chm = client_size(st)
    check("最小尺寸约束 420×360", abs(cwm / sc - MIN_W) <= 1.5 and abs(chm / sc - MIN_H) <= 1.5,
          f"{cwm / sc:.0f}x{chm / sc:.0f}")
    # 缩到最小高度，验证滚动
    set_client_size(st, 500, 360, sc)
    cw5, ch5 = client_size(st)
    check("程序化调整到 500×360 生效", abs(cw5 / sc - 500) <= 1 and abs(ch5 / sc - 360) <= 1, f"{cw5 / sc:.0f}x{ch5 / sc:.0f}")

    # ---------- D. 滚动 ----------
    u.SetForegroundWindow(st); time.sleep(0.15)
    tap(0x24)  # Home → 回顶
    shot(st, "v06_03_settings_360_top")
    click_client(st, SEG_LIMIT_X(500, 2) * sc, SEG_ROW_LIMIT_Y * sc)  # 历史上限「500」
    time.sleep(0.35)
    check("回顶后行内控件命中正确（历史上限→500）", read_config().get("history_limit") == 500)
    tap(0x23)  # End → 滚到底
    time.sleep(0.35)
    shot(st, "v06_04_settings_360_bottom")
    y_bottom = (CLEAR_CENTER_Y - max_scroll(360)) * sc
    click_client(st, CLEAR_CENTER_X(500) * sc, y_bottom)
    dlg = wait_dialog("清空全部历史")
    check("End 滚到底后「清空…」可点击（弹出确认框）", dlg != 0)
    if dlg:
        check("取消确认框可关闭", cancel_dialog(dlg))
        time.sleep(0.35)
    check("取消确认不影响历史", len(read_history()) == 3, f"entries={len(read_history())}")
    check("取消确认后设置窗口仍打开", u.IsWindowVisible(st) != 0)

    # 滚轮：回顶后下滚 5 格（5×56=280），清空按钮落到 y=560-280=280
    tap(0x24); time.sleep(0.3)
    wheel_client(st, 250 * sc, 180 * sc, -5)
    click_client(st, CLEAR_CENTER_X(500) * sc, (CLEAR_CENTER_Y - 280) * sc)
    dlg = wait_dialog("清空全部历史")
    check("滚轮下滚 5 格后「清空…」可点击（弹出确认框）", dlg != 0)
    if dlg: cancel_dialog(dlg)

    # 拖拽滚动条：回顶后把滑块从头拖到底
    tap(0x24); time.sleep(0.3)
    drag_client(st, SCROLL_X(500) * sc, 108 * sc, SCROLL_X(500) * sc, 290 * sc)
    shot(st, "v06_05_settings_scrollbar_dragged")
    click_client(st, CLEAR_CENTER_X(500) * sc, y_bottom)
    dlg = wait_dialog("清空全部历史")
    check("拖拽滚动条到底后「清空…」可点击（弹出确认框）", dlg != 0)
    if dlg: cancel_dialog(dlg)
    # 顶部控件此时已滚出视口，点原位置(140)不应改掉历史上限
    click_client(st, SEG_LIMIT_X(500, 0) * sc, SEG_ROW_LIMIT_Y * sc)  # 原「100」位置
    time.sleep(0.3)
    check("滚出视口的控件不再响应点击", read_config().get("history_limit") == 500)
    # 滚动条轨道点击翻页：先回顶，点轨道底部两次（每页 view_h-40=184，共 368 ≥ 356 到底）
    tap(0x24); time.sleep(0.3)
    click_client(st, SCROLL_X(500) * sc, 285 * sc)
    click_client(st, SCROLL_X(500) * sc, 285 * sc)
    time.sleep(0.3)
    shot(st, "v06_06_settings_track_click")
    click_client(st, CLEAR_CENTER_X(500) * sc, (CLEAR_CENTER_Y - max_scroll(360)) * sc)
    dlg = wait_dialog("清空全部历史")
    check("点击滚动条轨道可翻页（两次到底后清空按钮可点）", dlg != 0)
    if dlg: cancel_dialog(dlg)
    click_client(st, (500 - 60) * sc, (360 - 31) * sc)  # 完成
    time.sleep(0.4)
    check("小窗口下底部「完成」可点击关闭", u.IsWindowVisible(st) == 0)

    # ---------- E. 小工作区模拟（1366×768 @125% → 逻辑工作区约 1092×582） ----------
    kill_app()
    clear_data(keep_history=True)  # 只清 config.json，保留历史
    launch({"QINGTIE_FORCE_WORK_AREA": "1092x582"})
    st2 = open_settings()
    check("小工作区下设置窗口打开", st2 != 0 and u.IsWindowVisible(st2) != 0)
    sc2 = dpi_scale(st2)
    cw6, ch6 = client_size(st2)
    lw6, lh6 = cw6 / sc2, ch6 / sc2
    print(f"  small workarea client={cw6}x{ch6} logical={lw6:.0f}x{lh6:.0f}")
    check("高度按工作区收敛(720→566)", abs(lw6 - 500) <= 1 and abs(lh6 - 566) <= 1.5, f"{lw6:.0f}x{lh6:.0f}")
    l, t, r, b = win_rect(st2); wl, wt_, wr, wb = work_area()
    check("收敛后的窗口底边不超出真实屏幕", l >= wl and t >= wt_ and r <= wr and b <= wb, f"win={(l,t,r,b)} work={(wl,wt_,wr,wb)}")
    shot(st2, "v06_07_settings_small_workarea")
    click_client(st2, (lw6 - 60) * sc2, (lh6 - 31) * sc2)
    time.sleep(0.4)
    check("小工作区下「完成」可点击关闭", u.IsWindowVisible(st2) == 0)
    cfg = read_config()
    check("自动收敛的尺寸不写入记忆", cfg.get("settings_w", 0) == 0 and cfg.get("settings_h", 0) == 0,
          f"config={cfg.get('settings_w')}x{cfg.get('settings_h')}")
    st2 = open_settings()
    tap(0x23); time.sleep(0.35)
    y_b2 = (CLEAR_CENTER_Y - max_scroll(lh6)) * sc2
    click_client(st2, CLEAR_CENTER_X(lw6) * sc2, y_b2)
    dlg = wait_dialog("清空全部历史")
    check("小工作区下滚到底「清空…」可点击（弹出确认框）", dlg != 0)
    if dlg: cancel_dialog(dlg)
    click_client(st2, (lw6 - 60) * sc2, (lh6 - 31) * sc2); time.sleep(0.4)

    kill_app()
    print("\n==== RESULT ====")
    print("PASS", len(PASS), "FAIL", len(FAIL))
    for f in FAIL: print("  FAILED:", f)
    print("截图目录:", OUT)
    return 1 if FAIL else 0

if __name__ == "__main__":
    sys.exit(main())