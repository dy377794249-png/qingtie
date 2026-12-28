"""轻贴主面板回归验收（v0.5.0 基线，14 项断言）。

用法：
    pip install pillow
    python tests/automation/test_panel_v05.py

可选环境变量：
    QINGTIE_EXE   指定被测 exe，默认 <仓库>/dist/qingtie.exe
    QINGTIE_OUT   截图输出目录，默认 <仓库>/tests/automation/_out

注意：
    - 脚本会真实操作剪贴板、前台窗口与鼠标键盘，运行期间不要动输入设备。
    - 只结束本脚本自己启动的实例（按 PID）；清空其同目录 data\\history.json 与 data\\images。
    - 断言依赖 ui.rs 的布局常量，改布局后必须同步本文件的常量区。
    - 退出码 0 表示全部通过，1 表示有失败项。
"""

import ctypes, ctypes.wintypes as wt, subprocess, time, os, sys, threading, shutil
from PIL import ImageGrab, Image
import io

u = ctypes.windll.user32
k = ctypes.windll.kernel32
try: ctypes.windll.shcore.SetProcessDpiAwareness(2)
except Exception: u.SetProcessDPIAware()

u.SendMessageW.argtypes = [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM]
u.SendMessageW.restype = wt.LPARAM
u.GetWindowTextW.argtypes = [wt.HWND, wt.LPWSTR, ctypes.c_int]
u.GetWindowTextLengthW.argtypes = [wt.HWND]
# 64 位句柄必须声明 restype，否则 ctypes 默认按 c_int 截断，GlobalLock 会拿到空指针
k.GetModuleHandleW.argtypes = [wt.LPCWSTR]; k.GetModuleHandleW.restype = wt.HMODULE
k.GlobalAlloc.argtypes = [wt.UINT, ctypes.c_size_t]; k.GlobalAlloc.restype = wt.HGLOBAL
k.GlobalLock.argtypes = [wt.HGLOBAL]; k.GlobalLock.restype = ctypes.c_void_p
k.GlobalUnlock.argtypes = [wt.HGLOBAL]; k.GlobalUnlock.restype = wt.BOOL
u.OpenClipboard.argtypes = [wt.HWND]; u.OpenClipboard.restype = wt.BOOL
u.EmptyClipboard.restype = wt.BOOL
u.SetClipboardData.argtypes = [wt.UINT, wt.HANDLE]; u.SetClipboardData.restype = wt.HANDLE
u.GetClipboardData.argtypes = [wt.UINT]; u.GetClipboardData.restype = wt.HANDLE
u.CloseClipboard.restype = wt.BOOL
u.CreateWindowExW.argtypes = [wt.DWORD, wt.LPCWSTR, wt.LPCWSTR, wt.DWORD,
                              ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int,
                              wt.HWND, wt.HMENU, wt.HINSTANCE, wt.LPVOID]
u.CreateWindowExW.restype = wt.HWND

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
EXE = os.environ.get("QINGTIE_EXE") or os.path.join(REPO, "dist", "qingtie.exe")
OUT = os.environ.get("QINGTIE_OUT") or os.path.join(HERE, "_out")
os.makedirs(OUT, exist_ok=True)

# ---------- 自建粘贴目标窗口（带消息泵，跨进程读取可靠） ----------
# 不要用 Notepad：跨进程 GetWindowTextW 读它的编辑区返回空。
TARGET_EDIT = [0]
TARGET_HWND = [0]
WNDPROC = ctypes.WINFUNCTYPE(ctypes.c_long, wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM)
_defproc = u.DefWindowProcW
_defproc.argtypes = [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM]
_defproc.restype = ctypes.c_long
_cb = WNDPROC(lambda h, m, w, l: _defproc(h, m, w, l))

class WNDCLASSW(ctypes.Structure):
    _fields_ = [("style", ctypes.c_uint), ("lpfnWndProc", WNDPROC),
                ("cbClsExtra", ctypes.c_int), ("cbWndExtra", ctypes.c_int),
                ("hInstance", wt.HINSTANCE), ("hIcon", wt.HANDLE),
                ("hCursor", wt.HANDLE), ("hbrBackground", wt.HANDLE),
                ("lpszMenuName", wt.LPCWSTR), ("lpszClassName", wt.LPCWSTR)]

def _target_thread():
    hinst = k.GetModuleHandleW(None)
    wc = WNDCLASSW()
    wc.lpfnWndProc = _cb
    wc.hInstance = hinst
    wc.lpszClassName = "QTTargetWnd"
    wc.hCursor = u.LoadCursorW(0, ctypes.c_wchar_p(32512))
    u.RegisterClassW(ctypes.byref(wc))
    WS_VISIBLE, WS_POPUP, WS_CAPTION, WS_CHILD = 0x10000000, 0x80000000, 0x00C00000, 0x40000000
    ES_MULTILINE, WS_VSCROLL = 0x0004, 0x00200000
    hwnd = u.CreateWindowExW(0, "QTTargetWnd", "QT 粘贴目标",
                             WS_VISIBLE | WS_POPUP | WS_CAPTION,
                             60, 60, 460, 320, 0, 0, hinst, None)
    ed = u.CreateWindowExW(0, "EDIT", "", WS_VISIBLE | WS_CHILD | ES_MULTILINE | WS_VSCROLL,
                           0, 0, 444, 280, hwnd, 0, hinst, None)
    TARGET_HWND[0] = hwnd; TARGET_EDIT[0] = ed
    msg = wt.MSG()
    while u.GetMessageW(ctypes.byref(msg), 0, 0, 0) > 0:
        u.TranslateMessage(ctypes.byref(msg))
        u.DispatchMessageW(ctypes.byref(msg))

def start_target():
    t = threading.Thread(target=_target_thread, daemon=True)
    t.start()
    for _ in range(40):
        if TARGET_EDIT[0]: break
        time.sleep(0.05)
    return TARGET_HWND[0], TARGET_EDIT[0]

def target_text():
    ed = TARGET_EDIT[0]
    if not ed: return ""
    n = u.SendMessageW(ed, 0x000E, 0, 0)  # WM_GETTEXTLENGTH
    buf = ctypes.create_unicode_buffer(n + 2)
    u.SendMessageW(ed, 0x000D, n + 2, ctypes.cast(buf, ctypes.c_void_p).value)
    return buf.value

def target_clear():
    u.SendMessageW(TARGET_EDIT[0], 0x000C, 0, ctypes.cast(ctypes.create_unicode_buffer(""), ctypes.c_void_p).value)

def focus_target():
    hwnd, ed = TARGET_HWND[0], TARGET_EDIT[0]
    u.ShowWindow(hwnd, 5)  # SW_SHOW
    u.SetForegroundWindow(hwnd)
    time.sleep(0.2)
    pt = wt.POINT(0, 0); u.ClientToScreen(hwnd, ctypes.byref(pt))
    u.SetCursorPos(pt.x + 120, pt.y + 120)
    time.sleep(0.12)
    u.mouse_event(2, 0, 0, 0, 0); u.mouse_event(4, 0, 0, 0, 0)
    time.sleep(0.25)
    n = u.SendMessageW(ed, 0x000E, 0, 0)
    u.SendMessageW(ed, 0x00B1, n, n)  # EM_SETSEL 光标置末尾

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

def hotkey(vk, ctrl=False, alt=False, shift=False):
    mods = ([0x11] if ctrl else []) + ([0x12] if alt else []) + ([0x10] if shift else [])
    for v in mods: send(v)
    send(vk); time.sleep(0.04); send(vk, True)
    for v in reversed(mods): send(v, True)
    time.sleep(0.12)

def tap(vk):
    send(vk); time.sleep(0.03); send(vk, True); time.sleep(0.12)

GMEM_MOVEABLE = 0x0002
CF_UNICODETEXT, CF_DIB, CF_HDROP = 13, 8, 15

def clip_open():
    for _ in range(20):
        if u.OpenClipboard(None): return True
        time.sleep(0.05)
    return False

def set_text(s):
    if not clip_open(): return False
    u.EmptyClipboard()
    data = (s + "\0").encode("utf-16-le")
    h = k.GlobalAlloc(GMEM_MOVEABLE, len(data))
    p = k.GlobalLock(h); ctypes.memmove(p, data, len(data)); k.GlobalUnlock(h)
    u.SetClipboardData(CF_UNICODETEXT, h); u.CloseClipboard(); return True

def set_image_png(png_bytes, w, h):
    row = ((w * 3 + 3) // 4) * 4
    pix = bytearray(row * h)
    img = Image.open(io.BytesIO(png_bytes)).convert("RGB")
    for y in range(h):
        for x in range(w):
            r, g, b = img.getpixel((x, y))
            off = (h - 1 - y) * row + x * 3  # DIB bottom-up
            pix[off] = b; pix[off+1] = g; pix[off+2] = r
    hdr = bytearray(40)
    hdr[0:4] = (40).to_bytes(4, "little")
    hdr[4:8] = w.to_bytes(4, "little")
    hdr[8:12] = h.to_bytes(4, "little")
    hdr[12:14] = (1).to_bytes(2, "little")
    hdr[14:16] = (24).to_bytes(2, "little")
    hdr[20:24] = len(pix).to_bytes(4, "little")
    data = bytes(hdr) + bytes(pix)
    if not clip_open(): return False
    u.EmptyClipboard()
    hh = k.GlobalAlloc(GMEM_MOVEABLE, len(data))
    p = k.GlobalLock(hh); ctypes.memmove(p, data, len(data)); k.GlobalUnlock(hh)
    u.SetClipboardData(CF_DIB, hh); u.CloseClipboard(); return True

def set_files(paths):
    wide = "\0".join(paths) + "\0\0"
    wb = wide.encode("utf-16-le")
    drop = bytearray(20)
    drop[0:4] = (20).to_bytes(4, "little")
    drop[16:20] = (1).to_bytes(4, "little")  # fWide
    data = bytes(drop) + wb
    if not clip_open(): return False
    u.EmptyClipboard()
    hh = k.GlobalAlloc(GMEM_MOVEABLE, len(data))
    p = k.GlobalLock(hh); ctypes.memmove(p, data, len(data)); k.GlobalUnlock(hh)
    u.SetClipboardData(CF_HDROP, hh); u.CloseClipboard(); return True

def get_text():
    if not clip_open(): return ""
    h = u.GetClipboardData(CF_UNICODETEXT)
    if not h:
        u.CloseClipboard(); return ""
    p = k.GlobalLock(h)
    s = ctypes.wstring_at(p) if p else ""
    k.GlobalUnlock(h); u.CloseClipboard(); return s

EnumWindowsProc = ctypes.WINFUNCTYPE(ctypes.c_bool, wt.HWND, wt.LPARAM)
def find_cls(cls):
    res = []
    def cb(hwnd, lp):
        buf = ctypes.create_unicode_buffer(256); u.GetClassNameW(hwnd, buf, 256)
        if buf.value == cls: res.append(hwnd)
        return True
    u.EnumWindows(EnumWindowsProc(cb), 0)
    return res[0] if res else 0

def client_origin(hwnd):
    pt = wt.POINT(0, 0)
    u.ClientToScreen(hwnd, ctypes.byref(pt))
    return pt.x, pt.y

def win_rect(hwnd):
    r = wt.RECT(); u.GetWindowRect(hwnd, ctypes.byref(r))
    return r.left, r.top, r.right, r.bottom

def click(hwnd, cx, cy, right=False):
    ox, oy = client_origin(hwnd)
    u.SetCursorPos(ox + int(cx), oy + int(cy))
    time.sleep(0.12)
    u.mouse_event(0x0008 if right else 0x0002, 0, 0, 0, 0)
    u.mouse_event(0x0010 if right else 0x0004, 0, 0, 0, 0)
    time.sleep(0.3)

def dblclick(hwnd, cx, cy):
    """v0.12：整行单击只选中，双击（WM_LBUTTONDBLCLK）才粘贴。"""
    ox, oy = client_origin(hwnd)
    u.SetCursorPos(ox + int(cx), oy + int(cy))
    time.sleep(0.12)
    for _ in range(2):
        u.mouse_event(0x0002, 0, 0, 0, 0)
        u.mouse_event(0x0004, 0, 0, 0, 0)
        time.sleep(0.04)
    time.sleep(0.3)

def move(hwnd, cx, cy):
    ox, oy = client_origin(hwnd)
    u.SetCursorPos(ox + int(cx), oy + int(cy))
    time.sleep(0.25)

def shot(hwnd, name, pad=16):
    l, t, r, b = win_rect(hwnd)
    img = ImageGrab.grab(bbox=(l-pad, t-pad, r+pad, b+pad), all_screens=True)
    p = os.path.join(OUT, name + ".png"); img.save(p); print("  shot", name, img.size)
    return p

PASS, FAIL = [], []
def check(name, cond, extra=""):
    (PASS if cond else FAIL).append(name)
    print(("  PASS " if cond else "  FAIL ") + name + ((" | " + str(extra)) if extra else ""))

# ---------- 布局常量（必须与 src/ui.rs 同步，v0.12.0-beta.2 逻辑像素） ----------
PANEL_W = 600.0
LIST_TOP, ROW_H, CARD_H = 98.0, 60.0, 56.0
FILTER_TOP, FILTER_H = 58.0, 34.0
FOOTER_H = 38.0
EMPTY_H = 126.0
ACTION_BTN, ACTION_GAP, ACTION_COUNT = 28.0, 4.0, 4

# 仅跟踪本脚本自己启动的进程 PID；结束时只结束该 PID，不按映像名强杀所有 qingtie.exe。
_PROC = None
def kill_own():
    global _PROC
    if _PROC is not None and _PROC.poll() is None:
        subprocess.run(["taskkill", "/PID", str(_PROC.pid), "/F"], capture_output=True)
        time.sleep(0.3)
    _PROC = None
# v0.11 卡片密度：舒适档内容自适应高度（1 行文本 56 / 文件 68 / 图片 88），行距 4
CARD_GAP_Y, IMG_CARD_H, FILE_CARD_H = 4.0, 88.0, 68.0

def geom(hwnd):
    l, t, r, b = win_rect(hwnd)
    w = r - l
    sc = w / PANEL_W
    return w, b - t, sc

def row_top(j, sc): return (LIST_TOP + j * ROW_H + (ROW_H - CARD_H) / 2) * sc
def row_top_h(heights, j):
    return LIST_TOP + CARD_GAP_Y / 2.0 + sum(h + CARD_GAP_Y for h in heights[:j])
def row_center_h(heights, j, w, sc):
    return w / 2, (row_top_h(heights, j) + heights[j] / 2.0) * sc
def action_xy_h(heights, j, a, w, sc):
    rr_right = w - 8 * sc
    area_right = rr_right - 12 * sc
    d, gap = ACTION_BTN * sc, ACTION_GAP * sc
    right = area_right - (ACTION_COUNT - 1 - a) * (d + gap)
    left = right - d
    cy = (row_top_h(heights, j) + heights[j] / 2.0) * sc
    return left + d / 2, cy
def card_height_comfort(entry, content_w=352.0):
    """v0.11 舒适档单卡高度：图片 88 / 文件 68；文本按估算行数 1/2/3 行 → 56/74/92。"""
    kind = entry.get("kind", "text")
    if kind == "image":
        return IMG_CARD_H
    if kind == "file":
        return FILE_CARD_H
    units_per_line = max(8, int((max(content_w, 80.0) / 8.0) // 1))
    lines = 0
    for raw in entry.get("text", "").split("\n"):
        raw = raw.rstrip("\r")
        used = 0
        any_ch = False
        for ch in raw:
            u_ = 1 if ord(ch) < 128 else 2
            if used > 0 and used + u_ > units_per_line:
                lines += 1
                if lines >= 4:
                    break
                used = 0
            used += u_
            any_ch = True
        if lines >= 4:
            break
        if any_ch or raw == "":
            lines += 1
    lines = max(1, min(3, lines))
    return 56.0 if lines == 1 else (74.0 if lines == 2 else 92.0)
def action_xy(j, a, w, sc):
    rr_right = w - 8 * sc
    area_right = rr_right - 12 * sc
    d, gap = ACTION_BTN * sc, ACTION_GAP * sc
    right = area_right - (ACTION_COUNT - 1 - a) * (d + gap)
    left = right - d
    top = row_top(j, sc) + (CARD_H * sc - d) / 2
    return left + d / 2, top + d / 2
def filter_xy(i, w, sc):
    total = w - 24 * sc
    seg = total / 6
    return 12 * sc + i * seg + seg / 2, (FILTER_TOP + FILTER_H / 2) * sc
def settings_xy(w, h, sc):
    # v0.12.0-beta.2：顶部工具栏 34×34 圆形按钮；设置按钮最右，
    # 中心距右缘 12 + 17 = 29，垂直中心 12 + 4 + 17 = 33
    return w - 29 * sc, 33 * sc
def row_center(j, w, sc):
    return w / 2, row_top(j, sc) + CARD_H * sc / 2

def main():
    if not os.path.isfile(EXE):
        print("找不到被测 exe:", EXE)
        print("先构建：cargo build --release，再把产物拷到 dist/qingtie.exe")
        return 2
    # 注意：不要随意按映像名强杀全部 qingtie.exe（会误杀用户正在用的实例）。
    # 仅在确认没有其它实例需要保留时，才放开下面这行：
    # subprocess.run(["taskkill", "/IM", "qingtie.exe", "/F"], capture_output=True)
    time.sleep(0.5)
    # 清测试数据，保证可复现（只动被测 exe 同目录的 data）
    dd = os.path.join(os.path.dirname(EXE), "data")
    hj = os.path.join(dd, "history.json")
    if os.path.isfile(hj): os.remove(hj)
    imgd = os.path.join(dd, "images")
    if os.path.isdir(imgd): shutil.rmtree(imgd)
    # 清配置，保证面板从默认 600 宽 / 自动高度（最多 7 行）起步，行数断言不受历史记忆尺寸影响
    cfgf = os.path.join(dd, "config.json")
    if os.path.isfile(cfgf): os.remove(cfgf)
    global _PROC
    _PROC = subprocess.Popen([EXE], cwd=os.path.dirname(EXE))
    time.sleep(1.3)

    # 造数据：文本 5 条 + 图片 1 张 + 文件 1 组
    # v0.11 样本保持单行舒适档高度（文本 56），便于按固定行距核对布局；长文本与换行见 #31 专项截图
    samples = [
        "明天上午十点开会改到下午两点",
        "https://example.com/a?utm_source=x",
        "验证码 483920，5分钟内有效",
        "13800138000",
        "SELECT id, name FROM orders;",
    ]
    for s in samples:
        set_text(s); time.sleep(0.35)
    im = Image.new("RGBA", (120, 80), (0, 0, 0, 0))
    for y in range(80):
        for x in range(120):
            if 20 <= x < 100 and 15 <= y < 65:
                im.putpixel((x, y), (30, 120, 220, 255))
    buf = io.BytesIO(); im.save(buf, "PNG")
    set_image_png(buf.getvalue(), 120, 80); time.sleep(0.5)
    f1 = os.path.join(OUT, "a.txt"); f2 = os.path.join(OUT, "b.txt")
    open(f1, "w").write("a"); open(f2, "w").write("b")
    set_files([f1, f2]); time.sleep(0.5)

    panel = find_cls("QingTiePanel")
    check("面板窗口存在", panel != 0)
    hotkey(0x56, alt=True); time.sleep(0.7)
    check("Alt+V 呼出", u.IsWindowVisible(panel) != 0)
    w, h, sc = geom(panel)
    print(f"  panel {w}x{h} scale={sc:.2f}")
    shot(panel, "v05_01_panel")

    # 分类过滤：文本
    fx, fy = filter_xy(1, w, sc)
    click(panel, fx, fy); time.sleep(0.4)
    w, h, sc = geom(panel)
    shot(panel, "v05_02_filter_text")
    rows_text = round((h / sc - LIST_TOP - FOOTER_H) / ROW_H)
    check("文本过滤生效(5 行)", rows_text == 5, f"rows={rows_text}")
    check("文本过滤面板高度 = 5×56 + 间距 + 顶栏底栏", abs(h / sc - (LIST_TOP + 5 * CARD_H + 5 * CARD_GAP_Y + FOOTER_H)) < 3, f"h={h/sc:.0f}")

    # 图片（舒适档大缩略图卡片高 88）
    fx, fy = filter_xy(2, w, sc); click(panel, fx, fy); time.sleep(0.4)
    w, h, sc = geom(panel)
    check("图片过滤生效(1 行，高 88)", abs(h / sc - (LIST_TOP + IMG_CARD_H + CARD_GAP_Y + FOOTER_H)) < 3, f"h={h/sc:.0f}")
    shot(panel, "v05_03_filter_image")

    # 文件（舒适档文件类型块卡片高 68）
    fx, fy = filter_xy(3, w, sc); click(panel, fx, fy); time.sleep(0.4)
    w, h, sc = geom(panel)
    hh = LIST_TOP + FILE_CARD_H + CARD_GAP_Y + FOOTER_H
    check("文件过滤生效(1 行，高 68)", abs(h / sc - max(hh, 220.0)) < 3, f"h={h/sc:.0f}")

    # 队列（应为空）
    fx, fy = filter_xy(5, w, sc); click(panel, fx, fy); time.sleep(0.4)
    w, h, sc = geom(panel)
    empty_h = LIST_TOP + EMPTY_H + FOOTER_H
    check("队列过滤空状态", abs(h / sc - empty_h) < 3, f"h={h/sc:.0f} expect={empty_h}")
    shot(panel, "v05_04_filter_queue_empty")

    # 回全部
    fx, fy = filter_xy(0, w, sc); click(panel, fx, fy); time.sleep(0.4)
    w, h, sc = geom(panel)

    # 悬停出操作按钮（v0.11 舒适档高度：文件 68 / 图片 88 / 文本 56；最新在前）
    h_all = [FILE_CARD_H, IMG_CARD_H, CARD_H, CARD_H, CARD_H, CARD_H, CARD_H]
    h_del = [FILE_CARD_H, CARD_H, CARD_H, CARD_H, CARD_H, CARD_H]
    move(panel, *row_center_h(h_all, 0, w, sc))
    shot(panel, "v05_05_hover_actions")

    # 置顶按钮不触发粘贴
    ax, ay = action_xy_h(h_all, 0, 0, w, sc)
    click(panel, ax, ay); time.sleep(0.5)
    w, h, sc = geom(panel)
    shot(panel, "v05_06_after_pin")

    # 删除按钮：剪贴板不变 + 行数减一
    before = get_text()
    ax, ay = action_xy_h(h_all, 1, 3, w, sc)
    click(panel, ax, ay); time.sleep(0.5)
    after = get_text()
    check("删除按钮不触发粘贴", before == after, f"{before[:20]!r} -> {after[:20]!r}")
    w, h, sc = geom(panel)
    rows_after_del = round((h / sc - LIST_TOP - FOOTER_H) / ROW_H)
    check("删除按钮生效(7→6)", rows_after_del == 6, f"rows={rows_after_del}")

    # 仅复制：目标文本不变、剪贴板被写入
    nph, npedit = start_target()
    print("  target", nph, "edit", npedit)
    focus_target()
    target_clear()
    set_text("ORIGINAL"); time.sleep(0.25)
    hotkey(0x56, ctrl=True); time.sleep(0.5)
    print("  target after paste:", repr(target_text()[:40]))
    hotkey(0x56, alt=True); time.sleep(0.7)
    w, h, sc = geom(panel)
    move(panel, *row_center_h(h_del, 2, w, sc))
    ax, ay = action_xy_h(h_del, 2, 2, w, sc)
    click(panel, ax, ay); time.sleep(0.5)
    np_text = target_text()
    cb = get_text()
    check("仅复制按钮不改目标文本", np_text.strip() == "ORIGINAL", np_text[:40])
    check("仅复制写入剪贴板", len(cb) > 0 and cb != "ORIGINAL", cb[:40])

    # 预览按钮
    hotkey(0x56, alt=True); time.sleep(0.6)
    if not u.IsWindowVisible(panel):
        hotkey(0x56, alt=True); time.sleep(0.6)
    w, h, sc = geom(panel)
    move(panel, *row_center_h(h_del, 0, w, sc))
    ax, ay = action_xy_h(h_del, 0, 1, w, sc)
    click(panel, ax, ay); time.sleep(0.9)
    pv = find_cls("QingTiePreview")
    check("预览按钮打开预览窗", pv != 0 and u.IsWindowVisible(pv) != 0)
    if pv: shot(pv, "v05_07_preview")
    tap(0x1B); time.sleep(0.4)

    # footer 设置入口
    hotkey(0x56, alt=True); time.sleep(0.6)
    if not u.IsWindowVisible(panel):
        hotkey(0x56, alt=True); time.sleep(0.6)
    w, h, sc = geom(panel)
    sx, sy = settings_xy(w, h, sc)
    move(panel, sx, sy)
    shot(panel, "v05_08_top_settings_hover")
    click(panel, sx, sy); time.sleep(1.0)
    st = find_cls("QingTieSettings")
    check("顶部工具栏设置按钮打开设置", st != 0 and u.IsWindowVisible(st) != 0)
    if st: shot(st, "v05_09_settings")
    tap(0x1B); time.sleep(0.5)

    # 键盘导航（截图人工核对）
    hotkey(0x56, alt=True); time.sleep(0.6)
    if not u.IsWindowVisible(panel):
        hotkey(0x56, alt=True); time.sleep(0.6)
    tap(0x23); time.sleep(0.3); shot(panel, "v05_10_end")     # End
    tap(0x24); time.sleep(0.3)                                # Home
    tap(0x09); tap(0x09); time.sleep(0.3); shot(panel, "v05_11_tab2")
    hotkey(0x09, ctrl=True, shift=True); time.sleep(0.4); shot(panel, "v05_12_ctrlshifttab")
    hotkey(0x09, ctrl=True); time.sleep(0.4)
    # F1 用 PostMessage 发给面板，避免系统截图工具（Snow Shot 等）注册的全局 F1 抢占焦点
    u.PostMessageW(panel, 0x0100, 0x70, 0); time.sleep(0.3); shot(panel, "v05_13_f1_help")  # F1
    tap(0x22); time.sleep(0.3)                                # PageDown
    tap(0x21); time.sleep(0.3)                                # PageUp

    # Enter 直贴回归（先收起可能残留的面板，确保从目标窗口重新呼出）
    focus_target(); time.sleep(0.35)
    if u.IsWindowVisible(panel):
        u.PostMessageW(panel, 0x0100, 0x1B, 1); u.PostMessageW(panel, 0x0101, 0x1B, 1)
        time.sleep(0.4)
    if u.IsWindowVisible(panel):
        hotkey(0x56, alt=True); time.sleep(0.4)
    target_clear(); time.sleep(0.1)
    hotkey(0x56, alt=True); time.sleep(0.7)
    tap(0x24); time.sleep(0.2)
    tap(0x28); tap(0x28); time.sleep(0.2)  # Down x2 → 第 3 行
    tap(0x0D); time.sleep(0.9)
    np_text2 = target_text()
    check("Enter 直贴回归", len(np_text2) > len("ORIGINAL") and np_text2 != "ORIGINAL", np_text2[:70])
    check("面板已隐藏", u.IsWindowVisible(panel) == 0)
    shot(panel, "v05_14_final")

    print("\n==== RESULT ====")
    print("PASS", len(PASS), "FAIL", len(FAIL))
    for f in FAIL: print("  FAILED:", f)
    print("截图目录:", OUT)
    if TARGET_HWND[0]:
        u.PostMessageW(TARGET_HWND[0], 0x0010, 0, 0)  # WM_CLOSE
    return 1 if FAIL else 0

if __name__ == "__main__":
    sys.exit(main())