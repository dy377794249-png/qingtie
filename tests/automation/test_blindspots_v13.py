"""轻贴验收盲区补齐（Issue #13）：真实管理员窗口、真实资源管理器、JPEG 捕获。

用法：
    python tests/automation/test_blindspots_v13.py

环境变量同 test_panel_v05.py：
    QINGTIE_EXE   指定被测 exe，默认 <仓库>/dist/qingtie.exe
    QINGTIE_OUT   截图输出目录，默认 <仓库>/tests/automation/_out

覆盖内容：
    1. JPEG（剪贴板注册格式 JFIF）捕获 -> 落盘 PNG -> 预览 ->「仅复制」写回 PNG；
    2. 真实资源管理器 /select 选中文件后 Ctrl+C -> 轻贴捕获 file 条目 -> 在真实资源管理器
       目标文件夹窗口点选条目粘贴，文件落盘且内容一致（端到端验证 CF_HDROP 贴出）；
    3. 真实管理员/提权目标窗口：
       - 以 LUA_TOKEN 受限令牌启动非提权轻贴（TokenElevation=0），提权目标窗口（TokenElevation=1），
         验证 UIPI 分支：debug.log 记录 target_elevated=true self_elevated=false simulate=false，
         不自动粘贴、剪贴板保留内容；
       - 正常提权轻贴（TokenElevation=1）对同一提权目标窗口验证自动粘贴成功；
    4. 保留天数（7 天）启动清理：预置 8 天前条目会被删除、当天条目保留。

环境要求：
    Windows 10/11 x64；管理员/高完整性终端（当前测试机 EnableLUA=0，所有进程 High IL）；
    Python + Pillow。脚本会真实操作资源管理器窗口、剪贴板、鼠标键盘，运行期间不要动输入设备。

注意：
    - 跨进程读文本仍用 test_panel_v05.py 的自建 EDIT 目标窗口；
    - 管理员分支不使用 QINGTIE_SIMULATE_UIPI，测试开始时会从自身环境移除该变量；
    - 轻贴在 UAC 关闭/High IL 环境里默认 TokenElevation=1，本脚本用
      CreateRestrictedToken(LUA_TOKEN, 禁用 Administrators SID) 得到 TokenElevation=0 的进程，
      这是真实令牌差异而非环境变量模拟。
"""

import ctypes, ctypes.wintypes as wt, subprocess, time, os, sys, json, shutil, io

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import test_panel_v05 as b
from PIL import Image

u, k = b.u, b.k
EXE, OUT, REPO = b.EXE, b.OUT, b.REPO
DATA = os.path.join(os.path.dirname(EXE), "data")
HIST = os.path.join(DATA, "history.json")
CFG = os.path.join(DATA, "config.json")
DEBUG_LOG = os.path.join(DATA, "debug.log")
check = b.check

# ---------- Win32 声明补充 ----------
u.GetClassNameW.argtypes = [wt.HWND, wt.LPWSTR, ctypes.c_int]
u.GetClassNameW.restype = ctypes.c_int
u.RegisterClipboardFormatW.argtypes = [wt.LPCWSTR]
u.RegisterClipboardFormatW.restype = wt.UINT
u.IsClipboardFormatAvailable.argtypes = [wt.UINT]
u.IsClipboardFormatAvailable.restype = wt.BOOL
u.GetWindowThreadProcessId.argtypes = [wt.HWND, ctypes.POINTER(wt.DWORD)]
u.GetWindowThreadProcessId.restype = wt.DWORD
u.ShowWindow.argtypes = [wt.HWND, ctypes.c_int]
u.ShowWindow.restype = wt.BOOL
u.SetForegroundWindow.argtypes = [wt.HWND]
u.SetForegroundWindow.restype = wt.BOOL
u.GetWindowRect.argtypes = [wt.HWND, ctypes.POINTER(wt.RECT)]
u.GetWindowRect.restype = wt.BOOL
k.GlobalSize.argtypes = [wt.HGLOBAL]
k.GlobalSize.restype = ctypes.c_size_t
k.GetCurrentProcess.restype = wt.HANDLE
k.OpenProcess.argtypes = [wt.DWORD, wt.BOOL, wt.DWORD]
k.OpenProcess.restype = wt.HANDLE
k.CloseHandle.argtypes = [wt.HANDLE]
k.CloseHandle.restype = wt.BOOL

shell = ctypes.windll.shell32
shell.DragQueryFileW.argtypes = [wt.HANDLE, wt.UINT, wt.LPWSTR, wt.UINT]
shell.DragQueryFileW.restype = wt.UINT

adv = ctypes.WinDLL("advapi32", use_last_error=True)
adv.OpenProcessToken.argtypes = [wt.HANDLE, wt.DWORD, ctypes.POINTER(wt.HANDLE)]
adv.OpenProcessToken.restype = wt.BOOL
adv.GetTokenInformation.argtypes = [wt.HANDLE, ctypes.c_int, ctypes.c_void_p, wt.DWORD, ctypes.POINTER(wt.DWORD)]
adv.GetTokenInformation.restype = wt.BOOL
adv.ConvertStringSidToSidW.argtypes = [wt.LPCWSTR, ctypes.POINTER(ctypes.c_void_p)]
adv.ConvertStringSidToSidW.restype = wt.BOOL
adv.CreateRestrictedToken.argtypes = [wt.HANDLE, wt.DWORD, wt.DWORD, ctypes.c_void_p,
                                      wt.DWORD, ctypes.c_void_p, wt.DWORD, ctypes.c_void_p,
                                      ctypes.POINTER(wt.HANDLE)]
adv.CreateRestrictedToken.restype = wt.BOOL


class SID_AND_ATTRIBUTES(ctypes.Structure):
    _fields_ = [("Sid", ctypes.c_void_p), ("Attributes", wt.DWORD)]


class STARTUPINFOW(ctypes.Structure):
    _fields_ = [
        ("cb", wt.DWORD), ("lpReserved", wt.LPWSTR), ("lpDesktop", wt.LPWSTR),
        ("lpTitle", wt.LPWSTR), ("dwX", wt.DWORD), ("dwY", wt.DWORD),
        ("dwXSize", wt.DWORD), ("dwYSize", wt.DWORD), ("dwXCountChars", wt.DWORD),
        ("dwYCountChars", wt.DWORD), ("dwFillAttribute", wt.DWORD), ("dwFlags", wt.DWORD),
        ("wShowWindow", wt.WORD), ("cbReserved2", wt.WORD), ("lpReserved2", ctypes.c_void_p),
        ("hStdInput", wt.HANDLE), ("hStdOutput", wt.HANDLE), ("hStdError", wt.HANDLE),
    ]


class PROCESS_INFORMATION(ctypes.Structure):
    _fields_ = [("hProcess", wt.HANDLE), ("hThread", wt.HANDLE),
                ("dwProcessId", wt.DWORD), ("dwThreadId", wt.DWORD)]


adv.CreateProcessAsUserW.argtypes = [
    wt.HANDLE, wt.LPCWSTR, wt.LPWSTR, ctypes.c_void_p, ctypes.c_void_p,
    wt.BOOL, wt.DWORD, ctypes.c_void_p, wt.LPCWSTR,
    ctypes.POINTER(STARTUPINFOW), ctypes.POINTER(PROCESS_INFORMATION),
]
adv.CreateProcessAsUserW.restype = wt.BOOL

# 与 src/preview.rs 同步（用于点击预览底栏）
PREVIEW_W, PREVIEW_PAD = 740.0, 18.0
BTN_W_PASTE, BTN_W_COPY, BTN_W_CLOSE, BTN_H, BTN_GAP = 96.0, 66.0, 66.0, 32.0, 10.0
CHROME_H = 118.0


_PROC = None
def kill():
    global _PROC
    if _PROC is not None and _PROC.poll() is None:
        subprocess.run(["taskkill", "/PID", str(_PROC.pid), "/F"], capture_output=True)
        time.sleep(0.3)
    _PROC = None
    # 注意：不要随意放开下面这行（会误杀用户正在用的实例）；仅确认无其它实例保留时使用：
    # subprocess.run(["taskkill", "/IM", "qingtie.exe", "/F"], capture_output=True)
    # time.sleep(1.0)


def clean_data():
    for f in (HIST, CFG, DEBUG_LOG):
        if os.path.isfile(f):
            os.remove(f)
    imgd = os.path.join(DATA, "images")
    if os.path.isdir(imgd):
        shutil.rmtree(imgd)


def read_hist():
    from qt_history import read_history_file
    return read_history_file(HIST)


def read_debug():
    try:
        return open(DEBUG_LOG, encoding="utf-8", errors="replace").read()
    except Exception:
        return ""


def wait_until(fn, timeout=6.0, step=0.15):
    end = time.time() + timeout
    while time.time() < end:
        v = fn()
        if v:
            return v
        time.sleep(step)
    return fn()


def launch_normal():
    global _PROC
    env = os.environ.copy()
    env.pop("QINGTIE_SIMULATE_UIPI", None)
    env.pop("QINGTIE_FORCE_WORK_AREA", None)
    env["QINGTIE_DEBUG"] = "1"
    _PROC = subprocess.Popen([EXE], cwd=os.path.dirname(EXE), env=env)
    wait_until(lambda: b.find_cls("QingTiePanel") != 0, timeout=6.0, step=0.1)
    time.sleep(0.7)


def token_elevation_of_handle(h):
    v = wt.DWORD(0)
    ret = wt.DWORD(0)
    ok = adv.GetTokenInformation(h, 20, ctypes.byref(v), 4, ctypes.byref(ret))  # TokenElevation
    return v.value if ok else None


def process_token_elevation(pid):
    p = k.OpenProcess(0x1000, False, pid)  # PROCESS_QUERY_LIMITED_INFORMATION
    if not p:
        return None
    tok = wt.HANDLE()
    ok = adv.OpenProcessToken(p, 0x0008, ctypes.byref(tok))  # TOKEN_QUERY
    elev = token_elevation_of_handle(tok) if ok else None
    if ok:
        k.CloseHandle(tok)
    k.CloseHandle(p)
    return elev


def current_token_elevation():
    tok = wt.HANDLE()
    if not adv.OpenProcessToken(k.GetCurrentProcess(), 0x0008, ctypes.byref(tok)):
        return None
    elev = token_elevation_of_handle(tok)
    k.CloseHandle(tok)
    return elev


def window_pid(hwnd):
    pid = wt.DWORD(0)
    u.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
    return pid.value


def _env_block(extra):
    env = os.environ.copy()
    env.pop("QINGTIE_SIMULATE_UIPI", None)
    env.pop("QINGTIE_FORCE_WORK_AREA", None)
    env.update(extra)
    s = "\0".join(f"{key}={val}" for key, val in sorted(env.items(), key=lambda kv: kv[0].upper())) + "\0\0"
    return ctypes.create_unicode_buffer(s)


def launch_restricted():
    """以 LUA_TOKEN（禁用 Administrators SID）令牌启动轻贴：TokenElevation=0，仍为 High IL。"""
    hcur = wt.HANDLE()
    if not adv.OpenProcessToken(k.GetCurrentProcess(), 0x000F01FF, ctypes.byref(hcur)):
        raise OSError("OpenProcessToken failed")
    sid = ctypes.c_void_p()
    if not adv.ConvertStringSidToSidW("S-1-5-32-544", ctypes.byref(sid)):
        raise OSError("ConvertStringSidToSidW failed")
    sa = SID_AND_ATTRIBUTES(sid, 0)
    htok = wt.HANDLE()
    # LUA_TOKEN = 0x4；同时禁用 Administrators SID，得到真实的非提权令牌
    if not adv.CreateRestrictedToken(hcur, 0x4, 1, ctypes.byref(sa), 0, None, 0, None, ctypes.byref(htok)):
        raise OSError(f"CreateRestrictedToken failed: {ctypes.get_last_error()}")
    k.CloseHandle(hcur)

    si = STARTUPINFOW()
    si.cb = ctypes.sizeof(si)
    si.lpDesktop = "winsta0\\default"
    pi = PROCESS_INFORMATION()
    cmd = ctypes.create_unicode_buffer(f'"{EXE}"')
    env_buf = _env_block({"QINGTIE_DEBUG": "1"})
    ok = adv.CreateProcessAsUserW(
        htok, EXE, cmd, None, None, False,
        0x00000400,  # CREATE_UNICODE_ENVIRONMENT
        ctypes.cast(env_buf, ctypes.c_void_p),
        os.path.dirname(EXE),
        ctypes.byref(si), ctypes.byref(pi),
    )
    err = ctypes.get_last_error()
    k.CloseHandle(htok)
    if not ok:
        raise OSError(f"CreateProcessAsUserW failed: {err}")
    pid = pi.dwProcessId
    k.CloseHandle(pi.hThread)
    k.CloseHandle(pi.hProcess)
    print(f"  restricted qingtie pid={pid} elev={process_token_elevation(pid)}")
    wait_until(lambda: b.find_cls("QingTiePanel") != 0, timeout=6.0, step=0.1)
    time.sleep(0.7)
    return pid


def open_panel():
    b.hotkey(0x56, alt=True)
    time.sleep(0.75)
    panel = b.find_cls("QingTiePanel")
    if not u.IsWindowVisible(panel):
        b.hotkey(0x56, alt=True)
        time.sleep(0.75)
    return panel


# ---------- 剪贴板格式助手 ----------
def set_jfif(jpeg_bytes):
    fmt = u.RegisterClipboardFormatW("JFIF")
    if not b.clip_open():
        return False
    u.EmptyClipboard()
    hh = k.GlobalAlloc(b.GMEM_MOVEABLE, len(jpeg_bytes))
    p = k.GlobalLock(hh)
    ctypes.memmove(p, jpeg_bytes, len(jpeg_bytes))
    k.GlobalUnlock(hh)
    u.SetClipboardData(fmt, hh)
    u.CloseClipboard()
    return True


def read_clipboard_format(fmt):
    if not b.clip_open():
        return None
    h = u.GetClipboardData(fmt)
    if not h:
        u.CloseClipboard()
        return None
    size = k.GlobalSize(h)
    p = k.GlobalLock(h)
    data = ctypes.string_at(p, size) if p and size else None
    if p:
        k.GlobalUnlock(h)
    u.CloseClipboard()
    return data


def clipboard_hdrop_paths():
    if not b.clip_open():
        return []
    h = u.GetClipboardData(15)  # CF_HDROP
    if not h:
        u.CloseClipboard()
        return []
    n = shell.DragQueryFileW(h, 0xFFFFFFFF, None, 0)
    paths = []
    for i in range(n):
        ln = shell.DragQueryFileW(h, i, None, 0)
        if ln:
            buf = ctypes.create_unicode_buffer(ln + 1)
            shell.DragQueryFileW(h, i, buf, ln + 1)
            paths.append(buf.value)
    u.CloseClipboard()
    return paths


# ---------- 资源管理器助手 ----------
EnumProc = ctypes.WINFUNCTYPE(ctypes.c_bool, wt.HWND, wt.LPARAM)


def explorer_windows():
    res = []

    def cb(hwnd, lp):
        buf = ctypes.create_unicode_buffer(256)
        u.GetClassNameW(hwnd, buf, 256)
        if buf.value == "CabinetWClass":
            tb = ctypes.create_unicode_buffer(512)
            u.GetWindowTextW(hwnd, tb, 512)
            res.append((hwnd, tb.value))
        return True

    u.EnumWindows(EnumProc(cb), 0)
    return res


def find_explorer(title_substr, timeout=12.0):
    def f():
        for hwnd, title in explorer_windows():
            if title_substr in title:
                return hwnd
        return 0
    return wait_until(f, timeout=timeout, step=0.25)


def close_explorer(title_substr):
    for hwnd, title in explorer_windows():
        if title_substr in title:
            u.PostMessageW(hwnd, 0x0010, 0, 0)  # WM_CLOSE
    time.sleep(0.4)


def focus_explorer(hwnd, click_content=False):
    u.ShowWindow(hwnd, 9)  # SW_RESTORE
    u.SetForegroundWindow(hwnd)
    time.sleep(0.45)
    if click_content:
        l, t, r, bt = b.win_rect(hwnd)
        x = int(l + (r - l) * 0.5)
        y = int(t + (bt - t) * 0.55)
        u.SetCursorPos(x, y)
        time.sleep(0.12)
        u.mouse_event(0x0002, 0, 0, 0, 0)
        u.mouse_event(0x0004, 0, 0, 0, 0)
        time.sleep(0.3)
        u.SetForegroundWindow(hwnd)
        time.sleep(0.25)


def dpi_scale(hwnd):
    fn = getattr(u, "GetDpiForWindow", None)
    if fn:
        fn.argtypes = [wt.HWND]
        fn.restype = wt.UINT
        return fn(hwnd) / 96.0
    return b.win_rect(hwnd)[2] / PREVIEW_W


def logical_size(hwnd):
    l, t, r, bt = b.win_rect(hwnd)
    sc = dpi_scale(hwnd)
    return (r - l) / sc, (bt - t) / sc, sc


def preview_btn_centers(w, h, sc):
    pad = PREVIEW_PAD * sc
    bh = BTN_H * sc
    bottom = h - 14 * sc
    gap = BTN_GAP * sc
    right = w - pad
    close_l = right - BTN_W_CLOSE * sc
    copy_l = close_l - gap - BTN_W_COPY * sc
    paste_l = copy_l - gap - BTN_W_PASTE * sc
    y = bottom - bh + bh / 2
    return ((paste_l + BTN_W_PASTE * sc / 2, y),
            (copy_l + BTN_W_COPY * sc / 2, y),
            (close_l + BTN_W_CLOSE * sc / 2, y))


# ---------- 各验收阶段 ----------
def phase_jpeg():
    print("\n== [1] JPEG（JFIF）捕获端到端 ==")
    kill()
    clean_data()
    launch_normal()

    # 240×300：左红右蓝，便于解码后按像素核对
    im = Image.new("RGB", (240, 300), (30, 120, 220))
    for y in range(300):
        for x in range(120):
            im.putpixel((x, y), (220, 40, 40))
    jb = io.BytesIO()
    im.save(jb, "JPEG", quality=95)
    jpeg = jb.getvalue()
    check("JFIF 样本为有效 JPEG 并写入剪贴板（仅注册格式 JFIF，无 CF_DIB 回退）",
          jpeg[:3] == b"\xff\xd8\xff" and set_jfif(jpeg) and
          u.IsClipboardFormatAvailable(u.RegisterClipboardFormatW("JFIF")) != 0 and
          u.IsClipboardFormatAvailable(15) == 0)

    entry = wait_until(lambda: next((e for e in read_hist() if e.get("kind") == "image"
                                     and e.get("width") == 240 and e.get("height") == 300), None),
                       timeout=6.0)
    check("轻贴捕获 JFIF 剪贴板为 image 条目（240×300）",
          entry is not None, f"entry={entry}")
    if not entry:
        return
    img_name = entry.get("image", "")
    img_path = os.path.join(DATA, "images", img_name)
    png_magic = False
    png_ok = False
    color_ok = False
    if os.path.isfile(img_path):
        raw = open(img_path, "rb").read()
        png_magic = raw.startswith(b"\x89PNG\r\n\x1a\n")
        try:
            stored = Image.open(io.BytesIO(raw)).convert("RGB")
            png_ok = stored.size == (240, 300)
            red = stored.getpixel((60, 150))
            blue = stored.getpixel((180, 150))
            color_ok = (abs(red[0] - 220) <= 30 and abs(red[1] - 40) <= 30 and abs(red[2] - 40) <= 30 and
                        abs(blue[0] - 30) <= 30 and abs(blue[1] - 120) <= 30 and abs(blue[2] - 220) <= 30)
            print(f"  stored png {img_name} {stored.size} red={red} blue={blue}")
        except Exception as e:
            print("  decode stored png failed", e)
    check("JPEG 落盘为可解码 PNG（.png 魔数 + 240×300）",
          img_name.lower().endswith(".png") and png_magic and png_ok, img_name)
    check("JPEG 解码像素与源图近似一致（左红右蓝采样误差 ≤30）", color_ok)

    panel = open_panel()
    w, h, sc = b.geom(panel)
    hs = [b.card_height_comfort(e) for e in read_hist()]
    b.move(panel, *b.row_center_h(hs, 0, w, sc))
    ax, ay = b.action_xy_h(hs, 0, 1, w, sc)
    b.click(panel, ax, ay)
    time.sleep(0.85)
    pv = b.find_cls("QingTiePreview")
    check("JPEG 捕获条目可打开预览窗", pv != 0 and u.IsWindowVisible(pv) != 0)
    if pv:
        lw, lh, psc = logical_size(pv)
        expect = 56.0 + 300.0 / psc + 62.0
        check("JPEG 预览高度按原图尺寸收敛（240×300 → 268 逻辑高）",
              abs(lw - PREVIEW_W) <= 2 and abs(lh - expect) <= 3,
              f"{lw:.0f}x{lh:.0f} expect={expect:.0f}")
        b.shot(pv, "v13_jpeg_preview")
        # 点底栏「仅复制」，验证 PNG 格式写回剪贴板
        ww, hh = b.win_rect(pv)[2] - b.win_rect(pv)[0], b.win_rect(pv)[3] - b.win_rect(pv)[1]
        psc2 = dpi_scale(pv)
        _, copy_c, _ = preview_btn_centers(ww, hh, psc2)
        b.click(pv, *copy_c)
        time.sleep(0.65)
        png_fmt = u.RegisterClipboardFormatW("PNG")
        png_bytes = read_clipboard_format(png_fmt)
        copied_ok = False
        if png_bytes and png_bytes.startswith(b"\x89PNG\r\n\x1a\n"):
            try:
                cim = Image.open(io.BytesIO(png_bytes))
                copied_ok = cim.size == (240, 300)
            except Exception:
                pass
        check("预览「仅复制」将 PNG 格式写回剪贴板（PNG 魔数 + 240×300）",
              u.IsClipboardFormatAvailable(png_fmt) != 0 and copied_ok)


def phase_explorer():
    print("\n== [2] 真实资源管理器文件复制 → CF_HDROP 贴出端到端 ==")
    kill()
    clean_data()
    base = os.path.join(os.path.dirname(OUT), "v13_explorer")
    src_dir = os.path.join(base, "q13_src_files")
    dst_dir = os.path.join(base, "q13_dst_files")
    close_explorer("q13_src_files")
    close_explorer("q13_dst_files")
    shutil.rmtree(base, ignore_errors=True)
    os.makedirs(src_dir)
    os.makedirs(dst_dir)
    src_file = os.path.join(src_dir, "q13_sample.txt")
    content = "轻贴 Q13 资源管理器文件复制样例"
    with open(src_file, "w", encoding="utf-8") as f:
        f.write(content)

    launch_normal()
    subprocess.Popen(["explorer.exe", "/select," + src_file])
    sw = find_explorer("q13_src_files", timeout=12.0)
    check("真实资源管理器窗口已打开并选中源文件", sw != 0)
    if not sw:
        return
    focus_explorer(sw, click_content=False)
    b.hotkey(0x43, ctrl=True)  # Ctrl+C
    time.sleep(0.6)
    hdrop = clipboard_hdrop_paths()
    norm = lambda p: os.path.normcase(os.path.normpath(p))
    check("真实资源管理器 Ctrl+C 写入 CF_HDROP（路径与源文件一致）",
          len(hdrop) == 1 and norm(hdrop[0]) == norm(src_file), f"hdrop={hdrop}")

    entry = wait_until(lambda: next((e for e in read_hist() if e.get("kind") == "file"
                                     and [norm(p) for p in e.get("paths", [])] == [norm(src_file)]), None),
                       timeout=6.0)
    check("轻贴捕获资源管理器复制为 file 条目（paths 一致）",
          entry is not None, f"entry={entry}")

    subprocess.Popen(["explorer.exe", dst_dir])
    dw = find_explorer("q13_dst_files", timeout=12.0)
    check("真实资源管理器目标文件夹窗口已打开且为空", dw != 0 and os.listdir(dst_dir) == [])
    if not dw:
        return
    focus_explorer(dw, click_content=True)

    panel = open_panel()
    check("目标资源管理器前台按 Alt+V 可呼出面板", panel != 0 and u.IsWindowVisible(panel) != 0)
    w, h, sc = b.geom(panel)
    b.move(panel, *b.row_center(0, w, sc))
    b.dblclick(panel, w / 2, b.row_center(0, w, sc)[1])
    time.sleep(0.8)
    dst_file = os.path.join(dst_dir, "q13_sample.txt")
    pasted = wait_until(lambda: os.path.isfile(dst_file), timeout=8.0, step=0.25)
    check("双击 file 条目后经 CF_HDROP 粘贴到真实资源管理器目标文件夹（文件落盘）",
          pasted, f"dst={os.listdir(dst_dir)}")
    dst_content = ""
    if pasted:
        try:
            dst_content = open(dst_file, encoding="utf-8").read()
        except Exception as e:
            print("  read dst failed", e)
    check("资源管理器目标文件内容与源文件一致（CF_HDROP 端到端生效）",
          dst_content == content, f"content={dst_content!r}")
    if dw:
        try:
            b.shot(dw, "v13_explorer_pasted")
        except Exception as e:
            print("  shot explorer failed", e)
    close_explorer("q13_src_files")
    close_explorer("q13_dst_files")


def phase_admin():
    print("\n== [3] 真实提权目标窗口：UIPI 分支 + 自动粘贴 ==")
    kill()
    clean_data()
    nph, npedit = b.start_target()
    check("自建目标窗口已启动", nph != 0 and npedit != 0)
    host_elev = current_token_elevation()
    target_pid = window_pid(nph)
    target_elev = process_token_elevation(target_pid)
    check("测试宿主进程 TokenElevation=1（真实管理员权限）", host_elev == 1, f"elev={host_elev}")
    check("真实目标窗口所属进程 TokenElevation=1（提权目标）", target_elev == 1, f"pid={target_pid} elev={target_elev}")

    # 3a) 非提权轻贴 + 提权目标：真实 UIPI 分支（不设置 QINGTIE_SIMULATE_UIPI）
    qpid = launch_restricted()
    q_elev = process_token_elevation(qpid)
    check("受限启动的轻贴 TokenElevation=0（真实非提权令牌，非 QINGTIE_SIMULATE_UIPI）",
          q_elev == 0, f"pid={qpid} elev={q_elev}")
    sample = "Q13 UIPI 目标窗口无法自动粘贴测试"
    b.set_text(sample)
    time.sleep(0.55)
    check("非提权轻贴已捕获文本到历史", any(e.get("text") == sample for e in read_hist()))

    b.focus_target()
    b.target_clear()
    panel = open_panel()
    check("非提权轻贴 Alt+V 呼出面板", panel != 0 and u.IsWindowVisible(panel) != 0)
    b.tap(0x24)  # Home 选中第 1 条
    b.tap(0x0D)  # Enter 直贴
    time.sleep(0.95)
    log_txt = read_debug()
    want_block = "restore: target_elevated=true self_elevated=false simulate=false"
    check("管理员窗口分支触发真实提权判断（debug.log: target_elevated=true self_elevated=false simulate=false）",
          want_block in log_txt, f"debug={log_txt.strip()[-240:]}")
    check("非提权轻贴不向提权目标自动粘贴（目标文本保持为空），剪贴板保留待粘贴内容",
          b.target_text().strip() == "" and b.get_text() == sample,
          f"target={b.target_text()!r} clip={b.get_text()!r}")
    check("UIPI 分支触发后主面板已隐藏", u.IsWindowVisible(panel) == 0)

    # 3b) 正常提权轻贴 + 提权目标：自动粘贴路径通过
    kill()
    clean_data()
    launch_normal()
    q2_hwnd = b.find_cls("QingTiePanel")
    q2_elev = process_token_elevation(window_pid(q2_hwnd))
    check("正常启动的轻贴 TokenElevation=1（提权自身）", q2_elev == 1, f"elev={q2_elev}")
    sample2 = "Q13 提权目标窗口自动粘贴成功"
    b.set_text(sample2)
    time.sleep(0.55)
    b.focus_target()
    b.target_clear()
    panel2 = open_panel()
    b.tap(0x24)
    b.tap(0x0D)
    time.sleep(0.95)
    log_txt2 = read_debug()
    want_ok = "restore: target_elevated=true self_elevated=true simulate=false"
    check("提权轻贴对真实提权目标判定为可自动粘贴（debug.log: target_elevated=true self_elevated=true simulate=false）",
          want_ok in log_txt2, f"debug={log_txt2.strip()[-240:]}")
    check("提权目标窗口自动粘贴成功（目标文本与样本一致，剪贴板一致）",
          b.target_text().strip() == sample2 and b.get_text() == sample2,
          f"target={b.target_text()!r} clip={b.get_text()!r}")
    if nph:
        u.PostMessageW(nph, 0x0010, 0, 0)  # WM_CLOSE


def phase_retention():
    print("\n== [4] 保留天数启动清理（缩短为 7 天阈值 + 旧时间戳种子） ==")
    kill()
    clean_data()
    os.makedirs(DATA, exist_ok=True)
    now = int(time.time() * 1000)
    old_entry = {
        "id": 910001, "kind": "text", "text": "OLD_RETENTION_ENTRY",
        "created_at": now - 8 * 86_400_000, "app": "test", "hash": 1,
    }
    fresh_entry = {
        "id": 910002, "kind": "text", "text": "FRESH_RETENTION_ENTRY",
        "created_at": now, "app": "test", "hash": 2,
    }
    with open(HIST, "w", encoding="utf-8") as f:
        json.dump([old_entry, fresh_entry], f, ensure_ascii=False)
    with open(CFG, "w", encoding="utf-8") as f:
        json.dump({"retention_days": 7}, f)
    launch_normal()
    time.sleep(0.5)
    texts = [e.get("text") for e in read_hist()]
    check("保留 7 天：启动清理删除 8 天前未置顶条目", "OLD_RETENTION_ENTRY" not in texts, f"texts={texts}")
    check("保留 7 天：当天条目保留", "FRESH_RETENTION_ENTRY" in texts, f"texts={texts}")


def main():
    if not os.path.isfile(EXE):
        print("找不到被测 exe:", EXE)
        return 2
    if current_token_elevation() != 1:
        print("本脚本需要在管理员/高完整性终端运行：管理员分支要创建真实提权目标与受限令牌轻贴。")
        return 2
    if os.environ.get("QINGTIE_SIMULATE_UIPI"):
        os.environ.pop("QINGTIE_SIMULATE_UIPI")
        print("已移除环境变量 QINGTIE_SIMULATE_UIPI（管理员分支必须走真实提权判断）")

    try:
        phase_jpeg()
        phase_explorer()
        phase_admin()
        phase_retention()
    finally:
        kill()
        try:
            close_explorer("q13_src_files")
            close_explorer("q13_dst_files")
        except Exception:
            pass

    print("\n==== RESULT ====")
    print("PASS", len(b.PASS), "FAIL", len(b.FAIL))
    for f in b.FAIL:
        print("  FAILED:", f)
    print("截图目录:", OUT)
    return 1 if b.FAIL else 0


if __name__ == "__main__":
    sys.exit(main())