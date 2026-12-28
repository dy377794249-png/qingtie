"""v0.10.0 验收（富文本原格式 + 窗口形态左右侧边栏）。

用法：QINGTIE_EXE=<副本> QINGTIE_OUT=<输出目录> python tests/automation/test_v10_features.py

覆盖：
    A. 富文本捕获：剪贴板同时有 Unicode/HTML Format/RTF 时，history 加密落盘保存两份原文（base64 可还原）
    B. 卡片「原格式 / 纯文本」胶囊：点击切换只改粘贴格式，不触发粘贴；再点切回
    C. 原格式粘贴：剪贴板同时写回文本+HTML+RTF，目标收到的文本正确，原格式字节不变
    D. 纯文本粘贴：胶囊切到「纯文本」后只写 Unicode 文本；Shift+Enter 强制纯文本且不改持久设置
    E. 去重保留富文本：同文本以纯文本重新复制时，不丢原有富文本；超大 HTML（>512KiB）自动跳过只留纯文本
    F. 设置页「窗口形态」三段：切到左侧/右侧边栏，配置写入 window_mode=1/2
    G. 左侧边栏：贴左边全高、宽 360、边缘悬停唤出不抢焦点、移开自动收起、无焦点时点击卡片可直贴
    H. 固定按钮：点「固定」后鼠标移开不收起，再点取消固定恢复自动收起
    I. 宽度拖拽：拖内侧边写回 sidebar_w=420，并在重启、右侧边栏沿用
    J. 右侧边栏：贴右边全高、边缘唤出/自动收起；切回浮窗后 Alt+V 恢复居中 600 宽
"""

import base64
import ctypes
import ctypes.wintypes as wt
import os
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import test_panel_v05 as b
import test_settings_v06 as s
import qt_history

u = s.u
k = s.k
OUT = s.OUT
DATA = s.DATA
check = s.check

# ---------- 剪贴板富文本辅助 ----------
k.GlobalSize.argtypes = [wt.HGLOBAL]
k.GlobalSize.restype = ctypes.c_size_t
k.GlobalLock.argtypes = [wt.HGLOBAL]
k.GlobalLock.restype = ctypes.c_void_p
k.GlobalUnlock.argtypes = [wt.HGLOBAL]
k.GlobalUnlock.restype = wt.BOOL
u.GetClipboardData.argtypes = [wt.UINT]
u.GetClipboardData.restype = wt.HANDLE
u.RegisterClipboardFormatW.argtypes = [wt.LPCWSTR]
u.RegisterClipboardFormatW.restype = wt.UINT

CF_UNICODETEXT = 13
FMT_HTML = u.RegisterClipboardFormatW("HTML Format")
FMT_RTF = u.RegisterClipboardFormatW("Rich Text Format")


def make_html_format(fragment):
    """构造带标准 CF_HTML 头与字节偏移的 HTML Format 字节。"""
    pre = "<html><body><!--StartFragment-->"
    post = "<!--EndFragment--></body></html>"
    body = (pre + fragment + post).encode("utf-8")
    fmt = ("Version:0.9\r\nStartHTML:{:010d}\r\nEndHTML:{:010d}\r\n"
           "StartFragment:{:010d}\r\nEndFragment:{:010d}\r\n")
    dummy = fmt.format(0, 0, 0, 0).encode("ascii")
    start_html = len(dummy)
    start_frag = start_html + len(pre.encode("utf-8"))
    end_frag = start_frag + len(fragment.encode("utf-8"))
    end_html = start_html + len(body)
    header = fmt.format(start_html, end_html, start_frag, end_frag).encode("ascii")
    return header + body


def make_rtf(text):
    def esc(t):
        out = []
        for ch in t:
            o = ord(ch)
            if ch in "\\{}":
                out.append("\\" + ch)
            elif o < 128:
                out.append(ch)
            else:
                out.append("\\u%d?" % (o if o < 32768 else o - 65536))
        return "".join(out)
    return ("{\\rtf1\\ansi\\deff0{\\colortbl;\\red192\\green57\\blue43;}"
            "\\f0\\fs28\\cf1\\b " + esc(text) + "\\b0\\par}").encode("ascii")


def _alloc_bytes(data):
    h = k.GlobalAlloc(0x0002, len(data))
    p = k.GlobalLock(h)
    ctypes.memmove(p, data, len(data))
    k.GlobalUnlock(h)
    return h


def write_clipboard(text, html=None, rtf=None):
    if not b.clip_open():
        raise RuntimeError("OpenClipboard 失败")
    try:
        u.EmptyClipboard()
        data = (text + "\0").encode("utf-16-le")
        u.SetClipboardData(CF_UNICODETEXT, _alloc_bytes(data))
        if html is not None:
            u.SetClipboardData(FMT_HTML, _alloc_bytes(html + b"\0"))
        if rtf is not None:
            u.SetClipboardData(FMT_RTF, _alloc_bytes(rtf + b"\0"))
    finally:
        u.CloseClipboard()


def read_clipboard():
    """读取剪贴板当前文本与可选富文本原始字节（无则 None）。"""
    if not b.clip_open():
        return {"text": "", "html": None, "rtf": None}
    try:
        text = ""
        h = u.GetClipboardData(CF_UNICODETEXT)
        if h:
            hg = wt.HGLOBAL(h)
            ptr = k.GlobalLock(hg)
            if ptr:
                raw = ctypes.string_at(ptr, k.GlobalSize(hg))
                k.GlobalUnlock(hg)
                text = raw.decode("utf-16-le", "ignore").split("\0", 1)[0]
        out = {"text": text, "html": None, "rtf": None}
        for key, fmt in (("html", FMT_HTML), ("rtf", FMT_RTF)):
            h = u.GetClipboardData(fmt)
            if h:
                hg = wt.HGLOBAL(h)
                ptr = k.GlobalLock(hg)
                if ptr:
                    raw = ctypes.string_at(ptr, k.GlobalSize(hg))
                    k.GlobalUnlock(hg)
                    if raw.endswith(b"\0"):
                        raw = raw[:-1]
                    out[key] = raw
        return out
    finally:
        u.CloseClipboard()


def read_hist():
    return qt_history.read_history(DATA)


def entry_of(text):
    return next((e for e in read_hist() if e.get("text") == text), None)


def dpi_of(hwnd):
    d = u.GetDpiForWindow(hwnd)
    return (d if d >= 72 else 96) / 96.0


def logical_rect(hwnd):
    l, t, r, bt = b.win_rect(hwnd)
    sc = dpi_of(hwnd)
    return l / sc, t / sc, (r - l) / sc, (bt - t) / sc, sc


def work_area_phys():
    r = wt.RECT()
    u.SystemParametersInfoW(0x0030, 0, ctypes.byref(r), 0)
    return r.left, r.top, r.right, r.bottom


def is_visible(hwnd):
    return bool(hwnd and u.IsWindowVisible(hwnd))


def show_alt_v():
    s.hotkey(0x56, alt=True)
    time.sleep(0.65)
    return b.find_cls("QingTiePanel")


def click_logical(hwnd, lx, ly, sc, pause=0.35, dbl=False):
    # v0.12：整行单击仅选中，dbl=True 用双击触发粘贴
    if dbl:
        b.dblclick(hwnd, lx * sc, ly * sc)
    else:
        b.click(hwnd, lx * sc, ly * sc)
    time.sleep(pause)


def move_logical(hwnd, lx, ly, sc):
    """只移动鼠标到客户区逻辑坐标，不点击。"""
    b.move(hwnd, lx * sc, ly * sc)


def pill_xy(panel_w=600.0):
    """单栏第 0 行卡片「原格式/纯文本」胶囊中心（逻辑坐标）。"""
    content_r = panel_w - 8.0 - 12.0 - 102.0
    return content_r - 24.0, 98.0 + 2.0 + 9.0 + 9.0


def open_settings_from_panel(panel):
    _x, _y, lw, lh, sc = logical_rect(panel)
    # v0.12.0-beta.2：三种窗口形态的设置按钮都在顶部工具栏最右侧 34×34，中心距右缘 29、垂直中心 33
    sx = lw - 29.0
    click_logical(panel, sx, 33.0, sc, pause=0.9)
    st = b.find_cls("QingTieSettings")
    if st:
        u.SetForegroundWindow(st)
        time.sleep(0.25)
    return st


def click_mode_segment(st, idx):
    """设置通用组第 5 行「窗口形态」：0 浮窗 / 1 左侧边栏 / 2 右侧边栏"""
    sc = dpi_of(st)
    sw = s.client_size(st)[0] / sc
    x = (sw - 24.0 - 14.0) - 3 * 72.0 + idx * 72.0 + 36.0
    y = 78.0 + 4 * 44.0 + 22.0
    s.click_l(st, x, y, sc, pause=0.45)


def drag_sidebar_width(panel, new_w, sc):
    """拖左边栏右侧内边，从当前宽度拖到 new_w（逻辑像素）。"""
    l, t, r, bt = b.win_rect(panel)
    cur_w = (r - l) / sc
    y = t + int((bt - t) * 0.45)
    x1 = r - int(2 * sc)
    x2 = l + int(new_w * sc) - int(2 * sc)
    u.SetCursorPos(x1, y); time.sleep(0.18)
    u.mouse_event(0x0002, 0, 0, 0, None); time.sleep(0.12)
    steps = 12
    for i in range(1, steps + 1):
        u.SetCursorPos(int(x1 + (x2 - x1) * i / steps), y)
        time.sleep(0.035)
    time.sleep(0.12)
    u.mouse_event(0x0004, 0, 0, 0, None)
    time.sleep(0.6)


# ================= A~E 富文本 =================
def test_rich():
    print("\n==== A~E 富文本 ====")
    s.kill_app(); s.clear_data(); s.launch()
    time.sleep(0.5)
    for i in range(1, 5):
        s.set_text(f"v10 纯文本样本 {i}"); time.sleep(0.32)
    b.start_target(); b.focus_target()

    sample_text = "v10 富文本样例：春季新品发布会"
    html_frag = '<span style="color:#c0392b;font-weight:700">春季新品发布会</span>'
    html = make_html_format(html_frag)
    rtf = make_rtf("春季新品发布会")
    write_clipboard(sample_text, html, rtf); time.sleep(0.65)

    raw = open(os.path.join(DATA, "history.json"), "rb").read()
    check("history.json 仍为 DPAPI 密文（魔数 QTHISTE1）", raw.startswith(b"QTHISTE1"), raw[:8])
    e = entry_of(sample_text)
    ok_e = bool(e)
    check("富文本剪贴板被捕获为一条历史", ok_e, len(read_hist()))
    if not e:
        return
    check("富文本条目非纯文本 kind=text 且 rich_html/rich_rtf 非空",
          e.get("kind") == "text" and e.get("rich_html") and e.get("rich_rtf"),
          (e.get("kind"), len(e.get("rich_html", "")), len(e.get("rich_rtf", ""))))
    check("rich_html base64 可还原为原始 HTML Format 字节",
          base64.b64decode(e.get("rich_html", "")) == html)
    check("rich_rtf base64 可还原为原始 RTF 字节",
          base64.b64decode(e.get("rich_rtf", "")) == rtf)
    check("富文本默认 rich_plain=false（默认原格式粘贴）", e.get("rich_plain") is False)

    # B. 打开面板，胶囊切换
    panel = show_alt_v()
    _x, _y, lw, lh, sc = logical_rect(panel)
    b.shot(panel, "v10_01_rich_panel")
    b.target_clear(); time.sleep(0.15)
    px, py = pill_xy(lw)
    click_logical(panel, px, py, sc)
    e = entry_of(sample_text) or {}
    check("点击「原格式」胶囊切换为纯文本（rich_plain=true）且不触发粘贴",
          e.get("rich_plain") is True and is_visible(panel) and b.target_text().strip() == "",
          f"plain={e.get('rich_plain')} visible={is_visible(panel)} target={b.target_text()!r}")
    b.shot(panel, "v10_02_rich_plain_pill")
    click_logical(panel, px, py, sc)
    e = entry_of(sample_text) or {}
    check("再点「纯文本」胶囊切回原格式（rich_plain=false）",
          e.get("rich_plain") is False, e.get("rich_plain"))
    b.shot(panel, "v10_03_rich_original_pill")

    # C. 原格式粘贴
    n_before = len(read_hist())
    b.target_clear(); time.sleep(0.15)
    s.tap(0x0D); time.sleep(0.85)
    clip = read_clipboard()
    check("Enter 原格式粘贴：目标纯文本内容正确", b.target_text().strip() == sample_text,
          repr(b.target_text()[:40]))
    check("原格式粘贴剪贴板同时含文本 + 原始 HTML + 原始 RTF",
          clip["text"].strip() == sample_text and clip["html"] == html and clip["rtf"] == rtf,
          f"text={clip['text'][:16]!r} html={None if clip['html'] is None else len(clip['html'])} rtf={None if clip['rtf'] is None else len(clip['rtf'])}")
    check("粘贴写回自己的剪贴板不产生重复历史", len(read_hist()) == n_before, len(read_hist()))

    # D. 胶囊切纯文本后粘贴：只写文本
    panel = show_alt_v(); _x, _y, lw, lh, sc = logical_rect(panel)
    px, py = pill_xy(lw)
    click_logical(panel, px, py, sc)
    b.target_clear(); time.sleep(0.15)
    s.tap(0x0D); time.sleep(0.85)
    clip = read_clipboard()
    check("切到「纯文本」后 Enter：目标文本正确，剪贴板仅有 Unicode 文本（无 HTML/RTF）",
          b.target_text().strip() == sample_text and clip["text"].strip() == sample_text
          and clip["html"] is None and clip["rtf"] is None,
          f"html={clip['html'] is not None} rtf={clip['rtf'] is not None}")

    # 切回原格式，Shift+Enter 强制纯文本且不改持久设置
    panel = show_alt_v(); _x, _y, lw, lh, sc = logical_rect(panel)
    px, py = pill_xy(lw)
    click_logical(panel, px, py, sc)
    e = entry_of(sample_text) or {}
    check("胶囊再次切回原格式", e.get("rich_plain") is False)
    b.target_clear(); time.sleep(0.15)
    s.tap(0x0D, shift=True); time.sleep(0.85)
    clip = read_clipboard()
    e = entry_of(sample_text) or {}
    check("Shift+Enter 强制纯文本（剪贴板无 HTML/RTF）且 rich_plain 仍为 false",
          clip["text"].strip() == sample_text and clip["html"] is None and clip["rtf"] is None
          and e.get("rich_plain") is False and b.target_text().strip() == sample_text,
          f"plain={e.get('rich_plain')} html={clip['html'] is not None}")

    # E. 去重保留
    n_before = len(read_hist())
    s.set_text(sample_text); time.sleep(0.65)
    e = entry_of(sample_text) or {}
    check("同文本以纯文本重新复制去重并保留原有富文本",
          e.get("rich_html") and e.get("rich_rtf") and len(read_hist()) == n_before,
          f"count={len(read_hist())} html={bool(e.get('rich_html'))}")

    # 超大 HTML 跳过
    big_text = "v10 超大富文本样本"
    big_html = make_html_format("<p>" + "A" * 600000 + "</p>")
    write_clipboard(big_text, big_html, None); time.sleep(0.7)
    e = entry_of(big_text) or {}
    check("超过 512KiB 的 HTML Format 被跳过，仅保留纯文本",
          bool(e) and not e.get("rich_html") and not e.get("rich_rtf") and e.get("text") == big_text,
          f"html_len={len(e.get('rich_html', '')) if e else -1}")


# ================= F~J 侧边栏 =================
def test_sidebar():
    print("\n==== F~J 侧边栏 ====")
    s.kill_app(); s.clear_data(); s.launch()
    time.sleep(0.5)
    samples = [f"v10 侧栏样本 {i:02d}" for i in range(1, 17)]
    for t in samples:
        s.set_text(t); time.sleep(0.3)
    time.sleep(0.25)
    if not b.TARGET_HWND[0]:
        b.start_target()
    b.focus_target()
    wl, wt_, wr, wb = work_area_phys()
    # 按当前机器 DPI 换算逻辑工作区，避免写死 200%（v0.11 #34）
    sc0 = dpi_of(b.find_cls("QingTiePanel")) if b.find_cls("QingTiePanel") else 1.0
    W, H = (wr - wl) / sc0, (wb - wt_) / sc0
    print(f"  work area={wl},{wt_},{wr},{wb} logical={W:.0f}x{H:.0f}")

    # 打开设置切到左侧边栏
    panel = show_alt_v()
    check("浮窗默认存在（600 宽）", is_visible(panel) and abs(logical_rect(panel)[2] - 600) <= 2,
          logical_rect(panel)[2])
    st = open_settings_from_panel(panel)
    check("从浮窗打开设置窗口", is_visible(st))
    if not st:
        return
    click_mode_segment(st, 1)
    cfg = s.read_config()
    check("设置页点击「左侧边栏」写入 window_mode=1", cfg.get("window_mode") == 1, cfg.get("window_mode"))
    b.shot(st, "v10_04_settings_window_mode_left")
    s.tap(0x1B); time.sleep(0.45)
    # 设置关闭后把鼠标移离左边缘，确认面板不会自动弹出
    u.SetCursorPos(int((wl + W * 0.55) * sc0), int((wt_ + H * 0.5) * sc0)); time.sleep(0.5)
    panel = b.find_cls("QingTiePanel")
    check("切到侧边栏后不会沿用中间浮窗位置（关闭设置后处于隐藏态）", not is_visible(panel),
          is_visible(panel))

    # G. 左侧边缘悬停唤出（不抢焦点）
    b.focus_target(); time.sleep(0.2)
    target = b.TARGET_HWND[0]
    u.SetCursorPos(int((wl / sc0 + 1.0) * sc0), int((wt_ / sc0 + H * 0.5) * sc0))
    time.sleep(0.65)
    panel = b.find_cls("QingTiePanel")
    check("鼠标停在左边缘热区 ~120ms 后自动唤出左侧边栏", is_visible(panel))
    if not is_visible(panel):
        return
    x, y, pw, ph, sc = logical_rect(panel)
    check("左侧边栏贴左边缘、顶部对齐、宽 360、占满工作区高度",
          abs(x - wl / sc) <= 2 and abs(y - wt_ / sc) <= 2 and abs(pw - 360) <= 2 and abs(ph - H) <= 3,
          f"rect=({x:.0f},{y:.0f},{pw:.0f}x{ph:.0f})")
    check("边缘悬停唤出不抢目标窗口焦点", u.GetForegroundWindow() == target,
          f"fg={u.GetForegroundWindow()} target={target}")
    b.shot(panel, "v10_05_sidebar_left")

    # 点击第 0 行卡片直贴
    b.target_clear(); time.sleep(0.15)
    click_logical(panel, 180.0, 126.0, sc, pause=0.85, dbl=True)
    check("左侧边栏双击首张卡片可将最新样本贴入目标窗口",
          b.target_text().strip() == samples[-1], repr(b.target_text()[:24]))
    check("侧边栏粘贴后面板自动收起", not is_visible(panel), is_visible(panel))

    # 自动收起：进入后再移开
    u.SetCursorPos(int((wl / sc0 + 1.0) * sc0), int((wt_ / sc0 + H * 0.5) * sc0)); time.sleep(0.6)
    check("再次悬停左边缘可重新唤出", is_visible(panel))
    move_logical(panel, 120.0, 320.0, sc)  # 移到面板内部，不点击
    u.SetCursorPos(int((wl / sc0 + W * 0.5) * sc0), int((wt_ / sc0 + H * 0.5) * sc0)); time.sleep(0.8)
    check("未固定时鼠标移出面板约 320ms 自动收起", not is_visible(panel), is_visible(panel))

    # H. 固定 / 取消固定
    u.SetCursorPos(int((wl / sc0 + 1.0) * sc0), int((wt_ / sc0 + H * 0.5) * sc0)); time.sleep(0.6)
    panel = b.find_cls("QingTiePanel")
    check("准备测试固定：左侧边栏已再次唤出", is_visible(panel))
    lw, lh, sc = logical_rect(panel)[2], logical_rect(panel)[3], logical_rect(panel)[4]
    pin_x, pin_y = lw - 67.0, 33.0  # v0.12.0-beta.2 顶部工具栏：固定按钮在设置左侧第二个（中心距右缘 67）
    click_logical(panel, pin_x, pin_y, sc)
    b.shot(panel, "v10_06_sidebar_left_pinned")
    u.SetCursorPos(int((wl / sc0 + 150.0) * sc0), int((wt_ / sc0 + 300.0) * sc0)); time.sleep(0.18)
    u.SetCursorPos(int((wl / sc0 + W * 0.5) * sc0), int((wt_ / sc0 + H * 0.5) * sc0)); time.sleep(0.8)
    check("点「固定」后鼠标移开 320ms 仍保持展开", is_visible(panel), is_visible(panel))
    b.shot(panel, "v10_06b_sidebar_left_pinned_after_leave")
    # 再点固定取消
    click_logical(panel, pin_x, pin_y, sc)
    u.SetCursorPos(int((wl / sc0 + 150.0) * sc0), int((wt_ / sc0 + 300.0) * sc0)); time.sleep(0.18)
    u.SetCursorPos(int((wl / sc0 + W * 0.5) * sc0), int((wt_ / sc0 + H * 0.5) * sc0)); time.sleep(0.8)
    check("再次点击「已固定」取消固定后，鼠标移开恢复自动收起", not is_visible(panel), is_visible(panel))

    # I. 拖拽内侧边改宽度 360→420
    u.SetCursorPos(int((wl / sc0 + 1.0) * sc0), int((wt_ / sc0 + H * 0.5) * sc0)); time.sleep(0.6)
    panel = b.find_cls("QingTiePanel")
    check("准备拖拽宽度：左侧边栏已唤出", is_visible(panel))
    drag_sidebar_width(panel, 420.0, sc)
    x, y, pw, ph, sc = logical_rect(panel)
    cfg = s.read_config()
    check("拖内侧竖边到 420：宽约 420 且写回 config.sidebar_w，仍贴左全高",
          abs(pw - 420) <= 3 and abs(cfg.get("sidebar_w", 0) - 420) <= 3 and abs(x) <= 2 and abs(ph - H) <= 3,
          f"w={pw:.0f} config={cfg.get('sidebar_w')} rect=({x:.0f},{y:.0f},{pw:.0f}x{ph:.0f})")
    b.shot(panel, "v10_07_sidebar_left_resized_420")
    # 移开自动收起
    u.SetCursorPos(int((wl / sc0 + W * 0.55) * sc0), int((wt_ / sc0 + H * 0.5) * sc0)); time.sleep(0.8)
    check("拖拽结束后移开鼠标仍自动收起", not is_visible(panel), is_visible(panel))

    # 从侧边栏再打开设置切到右侧边栏
    u.SetCursorPos(int((wl / sc0 + 1.0) * sc0), int((wt_ / sc0 + H * 0.5) * sc0)); time.sleep(0.6)
    panel = b.find_cls("QingTiePanel")
    lw, lh, sc = logical_rect(panel)[2], logical_rect(panel)[3], logical_rect(panel)[4]
    check("收起后再次悬停左边缘仍可唤出（450 宽前为 420）", is_visible(panel) and abs(lw - 420) <= 3,
          f"w={lw:.0f}")
    st = open_settings_from_panel(panel)
    check("从侧边栏顶部工具栏设置按钮可打开设置", is_visible(st))
    if not st:
        return
    click_mode_segment(st, 2)
    cfg = s.read_config()
    check("设置页点击「右侧边栏」写入 window_mode=2", cfg.get("window_mode") == 2, cfg.get("window_mode"))
    check("侧边栏宽度配置在切换形态后保持 420", cfg.get("sidebar_w") == 420, cfg.get("sidebar_w"))
    s.tap(0x1B); time.sleep(0.45)
    u.SetCursorPos(int((wl / sc0 + W * 0.5) * sc0), int((wt_ / sc0 + H * 0.5) * sc0)); time.sleep(0.4)

    # J. 右侧边栏悬停唤出
    b.focus_target(); time.sleep(0.15)
    target = b.TARGET_HWND[0]
    u.SetCursorPos(int((wl / sc0 + W - 1.0) * sc0), int((wt_ / sc0 + H * 0.5) * sc0)); time.sleep(0.65)
    panel = b.find_cls("QingTiePanel")
    check("鼠标停在右边缘热区后自动唤出右侧边栏", is_visible(panel), is_visible(panel))
    if is_visible(panel):
        x, y, pw, ph, sc = logical_rect(panel)
        check("右侧边栏贴右边缘、顶部对齐、宽 420、占满工作区高度",
              abs((x + pw) - (wl / sc + W)) <= 2 and abs(y - wt_ / sc) <= 2
              and abs(pw - 420) <= 3 and abs(ph - H) <= 3,
              f"rect=({x:.0f},{y:.0f},{pw:.0f}x{ph:.0f}) right={x+pw:.0f} exp_right={wl/sc+W:.0f}")
        check("右侧边栏边缘唤出也不抢焦点", u.GetForegroundWindow() == target,
              f"fg={u.GetForegroundWindow()} target={target}")
        b.shot(panel, "v10_08_sidebar_right")
        # 自动收起（只移动鼠标到面板内，不点击卡片）
        move_logical(panel, 120.0, 320.0, sc)
        u.SetCursorPos(int((wl / sc0 + W * 0.5) * sc0), int((wt_ / sc0 + H * 0.5) * sc0)); time.sleep(0.8)
        check("右侧边栏未固定时移开自动收起", not is_visible(panel), is_visible(panel))

    # 重启后保留右侧形态与 420 宽
    s.kill_app(); time.sleep(0.4); s.launch(); time.sleep(0.7)
    b.focus_target(); time.sleep(0.2)
    cfg = s.read_config()
    check("重启后配置仍为 window_mode=2、sidebar_w=420",
          cfg.get("window_mode") == 2 and cfg.get("sidebar_w") == 420,
          (cfg.get("window_mode"), cfg.get("sidebar_w")))
    u.SetCursorPos(int((wl / sc0 + 1.0) * sc0), int((wt_ / sc0 + H * 0.5) * sc0)); time.sleep(0.25)
    # 移开边缘等一轮再贴右
    u.SetCursorPos(int((wl / sc0 + W * 0.5) * sc0), int((wt_ / sc0 + H * 0.5) * sc0)); time.sleep(0.2)
    u.SetCursorPos(int((wl / sc0 + W - 1.0) * sc0), int((wt_ / sc0 + H * 0.5) * sc0)); time.sleep(0.65)
    panel = b.find_cls("QingTiePanel")
    check("重启后右边缘悬停唤出仍为右侧 420 宽全高",
          is_visible(panel) and abs(logical_rect(panel)[2] - 420) <= 3
          and abs(logical_rect(panel)[0] + logical_rect(panel)[2] - (wl / sc0 + W)) <= 2,
          f"visible={is_visible(panel)} w={logical_rect(panel)[2]:.0f}")

    # 在侧边栏里打开设置切回浮窗
    if is_visible(panel):
        st = open_settings_from_panel(panel)
        check("重启后可从右侧边栏打开设置", is_visible(st))
        if st:
            click_mode_segment(st, 0)
            cfg = s.read_config()
            check("设置页点击「浮窗」写回 window_mode=0", cfg.get("window_mode") == 0, cfg.get("window_mode"))
            s.tap(0x1B); time.sleep(0.45)
            u.SetCursorPos(int((wl / sc0 + W * 0.5) * sc0), int((wt_ / sc0 + H * 0.5) * sc0)); time.sleep(0.35)
            b.focus_target(); time.sleep(0.15)
            panel = show_alt_v()
            x, y, pw, ph, sc = logical_rect(panel)
            check("切回浮窗后 Alt+V 恢复 600 宽并水平居中",
                  is_visible(panel) and abs(pw - 600) <= 2
                  and abs(x - wl / sc - (W - pw) / 2.0) <= 2,
                  f"rect=({x:.0f},{y:.0f},{pw:.0f}x{ph:.0f})")
            b.shot(panel, "v10_09_back_to_floating")
            s.tap(0x1B); time.sleep(0.3)


def main():
    if not os.path.isfile(b.EXE):
        print("找不到被测 exe:", b.EXE); return 2
    test_rich()
    test_sidebar()
    s.kill_app()
    print("\n==== RESULT ====")
    print("PASS", len(s.PASS), "FAIL", len(s.FAIL))
    for f in s.FAIL:
        print("  FAILED:", f)
    print("截图目录:", OUT)
    return 1 if s.FAIL else 0


if __name__ == "__main__":
    sys.exit(main())