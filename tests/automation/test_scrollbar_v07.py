"""轻贴自绘滚动条 v0.7.0 验收（Issue #9）。

覆盖：
    - 面板：内容不足一屏不显示；超出一屏显示自绘细滚动条；悬停加宽；
      拖拽滑块到底、点击轨道上下翻页、滚轮滚动、End 键 ensure_visible 同步
    - 预览：编辑框移除 WS_VSCROLL；短文本不显示；长文本显示；
      拖拽滑块、点击轨道翻页、滚轮上下滚动
    - 深色模式：面板与预览滚动条可见（截图留档）
    - 设置窗口：复用同一 ui::draw_scrollbar / scrollbar_hit（拖拽、轨道翻页、滚轮由 test_settings_v06.py 覆盖）

用法：
    QINGTIE_EXE=... QINGTIE_OUT=... python tests/automation/test_scrollbar_v07.py
"""

import ctypes, ctypes.wintypes as wt, subprocess, time, os, sys, json, shutil
from PIL import ImageGrab

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import test_panel_v05 as b

u = b.u
EXE, OUT = b.EXE, b.OUT
DATA = os.path.join(os.path.dirname(EXE), "data")
HIST = os.path.join(DATA, "history.json")
CFG = os.path.join(DATA, "config.json")
check = b.check

# ---------- 与 src/ui.rs / src/preview.rs 同步的常量（v0.12.0-beta.2 逻辑像素） ----------
PANEL_W = 600.0
LIST_TOP, ROW_H, FOOTER_H = 98.0, 60.0, 38.0
DEFAULT_ROWS = 7
RAIL_W = 8.0
MIN_THUMB = 24.0
WIN_W, WIN_H, MIN_H = 740.0, 560.0, 240.0
PV_PAD, PV_CHROME_H = 18.0, 118.0
PV_GUTTER, PV_LINE_H = 14.0, 22.0
WHEEL_LINES = 3
EM_GETLINECOUNT = 0x00BA
EM_GETFIRSTVISIBLELINE = 0x00CE
EM_GETRECT = 0x00B2
EM_LINEINDEX = 0x00BB
EM_POSFROMCHAR = 0x00D6
GWL_STYLE = -16
WS_VSCROLL = 0x00200000

u.FindWindowExW.argtypes = [wt.HWND, wt.HWND, wt.LPCWSTR, wt.LPCWSTR]
u.FindWindowExW.restype = wt.HWND
u.GetDpiForWindow.argtypes = [wt.HWND]
u.GetDpiForWindow.restype = wt.UINT
u.GetWindowLongW.argtypes = [wt.HWND, ctypes.c_int]
u.GetWindowLongW.restype = ctypes.c_long


def px(v, sc):
    return int(round(v * sc))


def rnd(v):
    # Rust f32::round 半入远离零（这里均为正数）
    return int(v + 0.5)


_PROC = None
def kill():
    global _PROC
    if _PROC is not None and _PROC.poll() is None:
        subprocess.run(["taskkill", "/PID", str(_PROC.pid), "/F"], capture_output=True)
        time.sleep(0.3)
    _PROC = None
    # 注意：不要随意放开下面这行（会误杀用户正在用的实例）；仅确认无其它实例保留时使用：
    # subprocess.run(["taskkill", "/IM", "qingtie.exe", "/F"], capture_output=True)
    # time.sleep(0.8)


def clear():
    for f in (HIST, CFG):
        if os.path.isfile(f):
            os.remove(f)
    imgd = os.path.join(DATA, "images")
    if os.path.isdir(imgd):
        shutil.rmtree(imgd)


def launch(theme="light"):
    global _PROC
    env = dict(os.environ)
    # 先清掉父进程可能残留的主题开关；Rust 用 var_os().is_some() 判断，
    # 传空字符串仍会被认为“设置了”，所以不能靠空值覆盖。
    env.pop("QINGTIE_FORCE_LIGHT", None)
    env.pop("QINGTIE_FORCE_DARK", None)
    if theme == "dark":
        env["QINGTIE_FORCE_DARK"] = "1"
    else:
        env["QINGTIE_FORCE_LIGHT"] = "1"
    _PROC = subprocess.Popen([EXE], cwd=os.path.dirname(EXE), env=env)
    time.sleep(1.4)


def read_hist():
    from qt_history import read_history_file
    return read_history_file(HIST)


def hist_text(i):
    h = read_hist()
    return h[i]["text"] if 0 <= i < len(h) else "<missing>"


def dpi_scale(hwnd):
    return u.GetDpiForWindow(hwnd) / 96.0


def client_size(hwnd):
    rc = wt.RECT()
    u.GetClientRect(hwnd, ctypes.byref(rc))
    return rc.right - rc.left, rc.bottom - rc.top


def grab_client(hwnd):
    ox, oy = b.client_origin(hwnd)
    cw, ch = client_size(hwnd)
    return ImageGrab.grab(bbox=(ox, oy, ox + cw, oy + ch), all_screens=True).convert("RGB")


def open_panel():
    for _ in range(4):
        b.hotkey(0x56, alt=True)
        time.sleep(0.75)
        panel = b.find_cls("QingTiePanel")
        if panel and u.IsWindowVisible(panel):
            return panel
        time.sleep(0.3)
    return b.find_cls("QingTiePanel")


def open_preview_idx(idx):
    b.focus_target()
    b.target_clear()
    panel = open_panel()
    if not panel or not u.IsWindowVisible(panel) or idx < 0 or idx > 6:
        return 0
    l, t, r, bt = b.win_rect(panel)
    w = r - l
    sc = dpi_scale(panel)
    hs = [b.card_height_comfort(e) for e in read_hist()]
    if idx >= len(hs):
        return 0
    cx, cy = b.row_center_h(hs, idx, w, sc)
    b.move(panel, cx, cy)
    ax, ay = b.action_xy_h(hs, idx, 1, w, sc)
    b.click(panel, ax, ay)
    time.sleep(0.95)
    return b.find_cls("QingTiePreview")


def stable_max_scroll(heights, panel_h_logical):
    """按 v0.11 可变卡片高度迭代求底部最大滚动偏移（与 main.rs clamp_scroll 一致）。"""
    avail_bottom = panel_h_logical - FOOTER_H

    def rows_at(scroll):
        top = LIST_TOP
        rows = 0
        for j in range(20):
            idx = scroll + j
            if idx >= len(heights):
                break
            rh = heights[idx] + 4.0  # CARD_GAP_Y
            if top + rh > avail_bottom + 1.6:
                break
            top += rh
            rows += 1
        return max(1, rows)

    s = 0
    for _ in range(10):
        cap = rows_at(s)
        ns = max(0, len(heights) - cap)
        if ns == s:
            return s
        s = ns
    return s


def row_of(substr):
    for i, e in enumerate(read_hist()):
        if substr in e.get("text", ""):
            return i
    return -1


def drag_client(hwnd, p1, p2, steps=14):
    ox, oy = b.client_origin(hwnd)
    u.SetCursorPos(int(ox + p1[0]), int(oy + p1[1]))
    time.sleep(0.18)
    u.mouse_event(0x0002, 0, 0, 0, 0)
    time.sleep(0.1)
    for i in range(1, steps + 1):
        x = p1[0] + (p2[0] - p1[0]) * i / steps
        y = p1[1] + (p2[1] - p1[1]) * i / steps
        u.SetCursorPos(int(ox + round(x)), int(oy + round(y)))
        time.sleep(0.03)
    time.sleep(0.1)
    u.mouse_event(0x0004, 0, 0, 0, 0)
    time.sleep(0.45)


def pixel_brightness(p):
    return (p[0] * 299 + p[1] * 587 + p[2] * 114) // 1000


def median_bg(img, x0, x1, y):
    vals = sorted(pixel_brightness(img.getpixel((x, y))) for x in range(max(0, x0), min(img.width, x1)))
    return vals[len(vals) // 2] if vals else 255


def thumb_width_at(img, cx, y, bg_x0, bg_x1):
    """测量水平行上围绕 cx 的滚动条滑块可见宽度（按亮度与背景差 > 18 的连续像素计）"""
    bg = median_bg(img, bg_x0, bg_x1, y)
    xs = range(max(0, cx - 24), min(img.width, cx + 25))
    hit = [abs(pixel_brightness(img.getpixel((x, y))) - bg) > 18 for x in xs]
    best = cur = 0
    for h in hit:
        cur = cur + 1 if h else 0
        best = max(best, cur)
    return best, bg


def scroll_pixels_in_strip(img, x0, x1, y0, y1):
    """统计轨道留白内与背景亮度差 > 18 的像素数量（用于判断滚动条是否出现）"""
    x0, x1 = max(0, int(x0)), min(img.width, int(x1))
    y0, y1 = max(0, int(y0)), min(img.height, int(y1))
    sample_y = max(y0 - 1, 0)
    bg = median_bg(img, x0, x1, sample_y)
    cnt = 0
    for y in range(y0, y1):
        for x in range(x0, x1):
            if abs(pixel_brightness(img.getpixel((x, y))) - bg) > 18:
                cnt += 1
    return cnt, bg


def panel_geom(w, h, sc, total):
    cap = DEFAULT_ROWS
    rows = DEFAULT_ROWS
    track = {
        "l": w - px(RAIL_W, sc),
        "r": w,
        "t": px(LIST_TOP + 4.0, sc),
        "b": px(LIST_TOP, sc) + rows * px(ROW_H, sc) - px(4.0, sc),
    }
    track_h = track["b"] - track["t"]
    min_thumb = min(px(MIN_THUMB, sc), track_h)
    thumb_h = max(min_thumb, min(track_h, rnd((cap / total) * track_h)))
    return track, track_h, thumb_h, cap


def thumb_top(track, track_h, thumb_h, total, cap, scroll):
    max_scroll = max(1, total - cap)
    max_top = max(0, track_h - thumb_h)
    return track["t"] + rnd((max(0, min(max_scroll, scroll)) / max_scroll) * max_top)


def preview_geom(w, h, sc, total, page, first):
    content = {
        "l": px(PV_PAD, sc),
        "t": px(56.0, sc),
        "r": w - px(PV_PAD, sc),
        "b": h - px(62.0, sc),
    }
    track = {
        "l": content["r"] - px(PV_GUTTER, sc),
        "r": content["r"] - px(2.0, sc),
        "t": content["t"] + px(4.0, sc),
        "b": content["b"] - px(4.0, sc),
    }
    track_h = track["b"] - track["t"]
    min_thumb = min(px(MIN_THUMB, sc), track_h)
    thumb_h = max(min_thumb, min(track_h, rnd((page / total) * track_h)))
    max_scroll = max(1, total - page)
    max_top = max(0, track_h - thumb_h)
    top = track["t"] + rnd((max(0, min(max_scroll, first)) / max_scroll) * max_top)
    return track, track_h, thumb_h, top


def send(ed, msg, wparam=0, lparam=0):
    return u.SendMessageW(ed, msg, wparam, lparam)


def edit_page(ed, sc):
    """与 src/preview.rs 一致：用 EM_GETRECT 高度 ÷ EDIT 实际行高（第 1 行与第 0 行 y 差）。"""
    rc = wt.RECT()
    send(ed, EM_GETRECT, 0, ctypes.addressof(rc))
    line_h = px(PV_LINE_H, sc)
    li1 = send(ed, EM_LINEINDEX, 1, 0)
    if li1 > 0:
        y0 = (send(ed, EM_POSFROMCHAR, 0, 0) >> 16) & 0xFFFF
        y1 = (send(ed, EM_POSFROMCHAR, li1, 0) >> 16) & 0xFFFF
        if y1 > y0:
            line_h = y1 - y0
    return max(1, (rc.bottom - rc.top) // max(1, line_h))


def main():
    if not os.path.isfile(EXE):
        print("找不到被测 exe:", EXE)
        return 2
    kill()
    clear()
    launch()
    nph, npedit = b.start_target()

    short_text = "短预览文本"
    long_text = "\n".join(f"滚动验收第 {i:02d} 行：用于检查预览编辑区自绘滚动条。".replace("。", "，") + "这一行需要足够长以便确认换行与滚动行为正常。" for i in range(1, 81))
    b.set_text(short_text); time.sleep(0.45)
    b.set_text(long_text); time.sleep(0.5)  # history[0]=long, [1]=short

    # ================= A. 面板滚动条 =================
    # A1. 内容不足一屏不显示
    panel = open_panel()
    check("面板打开（2 条）", panel != 0 and u.IsWindowVisible(panel) != 0)
    l, t, r, bt = b.win_rect(panel)
    w, h, sc = r - l, bt - t, dpi_scale(panel)
    img = grab_client(panel)
    cnt, bg = scroll_pixels_in_strip(img, w - px(RAIL_W, sc) + 2, w - 4, px(LIST_TOP + 6.0, sc), h - px(FOOTER_H, sc) - 4)
    check("条目不足一屏时面板不显示滚动条", cnt == 0, f"diff_pixels={cnt} bg={bg}")
    b.shot(panel, "v07_scroll_01_panel_no_bar")
    b.tap(0x1B); time.sleep(0.45)

    # 短文本预览：在只有 2 条时测，避免短文本排到第一屏之外（此时 idx=1）
    idx_short = row_of(short_text)
    pv = open_preview_idx(idx_short)
    check("短文本预览打开", pv != 0 and u.IsWindowVisible(pv) != 0, f"idx={idx_short}")
    if pv:
        ed = u.FindWindowExW(pv, 0, "EDIT", None)
        style = u.GetWindowLongW(ed, GWL_STYLE) if ed else 0
        check("预览编辑框已移除系统 WS_VSCROLL", ed != 0 and (style & WS_VSCROLL) == 0, f"style=0x{style:x}")
        pw, ph = client_size(pv)
        s2 = dpi_scale(pv)
        cont_r, cont_t, cont_b = pw - px(PV_PAD, s2), px(56.0, s2), ph - px(62.0, s2)
        imgs = grab_client(pv)
        cnts, bgs = scroll_pixels_in_strip(
            imgs, cont_r - px(PV_GUTTER, s2) + 2, cont_r - px(4.0, s2), cont_t + px(8.0, s2), cont_b - px(8.0, s2)
        )
        check("短文本预览内容不足一屏时不显示滚动条", cnts == 0, f"diff_pixels={cnts} bg={bgs}")
        b.shot(pv, "v07_scroll_04_preview_short_no_bar")
        u.SetForegroundWindow(pv); time.sleep(0.15)
        b.tap(0x1B); time.sleep(0.5)

    # 增加 18 条，共 20 条，重新打开面板
    for i in range(18):
        b.set_text(f"滚动条目 {i:02d}"); time.sleep(0.4)
    time.sleep(0.35)
    b.focus_target(); b.target_clear()
    panel = open_panel()
    l, t, r, bt = b.win_rect(panel)
    w, h, sc = r - l, bt - t, dpi_scale(panel)
    total = len(read_hist())
    track, track_h, thumb_h, cap = panel_geom(w, h, sc, total)
    cx = (track["l"] + track["r"]) // 2
    ttop = thumb_top(track, track_h, thumb_h, total, cap, 0)
    y_mid = ttop + thumb_h // 2
    # 先把鼠标移到面板中部（不悬停滚动条）
    b.move(panel, w * 0.3, h * 0.5)
    time.sleep(0.25)
    img_normal = grab_client(panel)
    w_normal, bg0 = thumb_width_at(img_normal, cx, y_mid, w - px(RAIL_W, sc) - 30, w - px(RAIL_W, sc) - 4)
    b.shot(panel, "v07_scroll_02_panel_normal")
    # 悬停滚动条
    b.move(panel, cx, y_mid)
    time.sleep(0.35)
    img_hover = grab_client(panel)
    w_hover, bg1 = thumb_width_at(img_hover, cx, y_mid, w - px(RAIL_W, sc) - 30, w - px(RAIL_W, sc) - 4)
    b.shot(panel, "v07_scroll_03_panel_hover")
    check(
        "面板滚动条出现（常态约 6 逻辑像素宽）",
        thumb_h > 0 and px(5.0, sc) <= w_normal <= px(7.0, sc),
        f"width={w_normal}px thumb_h={thumb_h} total={total}",
    )
    check(
        "鼠标悬停滚动条时滑块加宽（8 逻辑像素）",
        w_hover >= w_normal + 2 and w_hover >= px(7.0, sc),
        f"normal={w_normal}px hover={w_hover}px",
    )

    # A2. 拖拽滑块到底
    b.target_clear()
    drag_client(panel, (cx, y_mid), (cx, track["b"] + 40))
    b.click(panel, w * 0.4, b.row_center(0, w, sc)[1])
    time.sleep(0.95)
    got = b.target_text()
    heights_now = [b.card_height_comfort(e) for e in read_hist()]
    ms = stable_max_scroll(heights_now, h / sc)
    expect = hist_text(ms)
    check(
        "拖拽滑块到底后首行滚到最大偏移",
        expect in got,
        f"expect_index={ms} got={got[:24]!r}",
    )

    # A3. 点击轨道向下翻一页
    b.focus_target(); b.target_clear()
    panel = open_panel()
    b.click(panel, cx, track["b"] - 10)
    b.click(panel, w * 0.4, b.row_center(0, w, sc)[1])
    time.sleep(0.95)
    got = b.target_text()
    check(
        "点击滚动条轨道下方翻页（一屏 7 条）",
        hist_text(cap) in got,
        f"expect_index={cap} got={got[:24]!r}",
    )

    # A4. 点击轨道向上翻一页
    b.focus_target(); b.target_clear()
    panel = open_panel()
    b.click(panel, cx, track["b"] - 10)  # 先翻到第 7 条
    t7 = thumb_top(track, track_h, thumb_h, total, cap, cap)
    b.click(panel, cx, track["t"] + 12)  # 在滑块上方点击，翻回顶部
    time.sleep(0.15)
    b.click(panel, w * 0.4, b.row_center(0, w, sc)[1])
    time.sleep(0.95)
    got = b.target_text()
    check(
        "点击滚动条轨道上方翻回上一页（回到首条）",
        hist_text(0) in got,
        f"expect_index=0 got={got[:24]!r} thumb7_top={t7}",
    )

    # A5. 滚轮（单栏一格滚动 2 条）
    b.focus_target(); b.target_clear()
    panel = open_panel()
    ox, oy = b.client_origin(panel)
    u.SetCursorPos(ox + w // 2, oy + px(220.0, sc))
    time.sleep(0.15)
    u.mouse_event(0x0800, 0, 0, -120, 0)
    time.sleep(0.35)
    b.click(panel, w * 0.4, b.row_center(0, w, sc)[1])
    time.sleep(0.95)
    got = b.target_text()
    check(
        "滚轮向下一格滚动 2 条（滚动条同步）",
        hist_text(2) in got,
        f"expect_index=2 got={got[:24]!r}",
    )

    # A6. End 键 ensure_visible 仍同步
    b.focus_target(); b.target_clear()
    panel = open_panel()
    b.tap(0x23)  # End
    time.sleep(0.25)
    b.tap(0x0D)  # Enter 直贴最后一条
    time.sleep(0.95)
    got = b.target_text()
    check(
        "End 键选中最后一条并同步滚动（ensure_visible 未被破坏）",
        hist_text(total - 1) in got,
        f"expect_index={total - 1} got={got[:24]!r}",
    )

    # ================= B. 预览滚动条 =================
    # B2. 长文本：出现自绘滚动条，可拖拽 / 轨道翻页 / 滚轮
    b.set_text(long_text + "\n末行追加"); time.sleep(0.5)  # 最新一条，面板第 0 行
    pv = open_preview_idx(0)
    check("长文本预览打开", pv != 0 and u.IsWindowVisible(pv) != 0)
    if pv:
        ed = u.FindWindowExW(pv, 0, "EDIT", None)
        pw, ph = client_size(pv)
        s2 = dpi_scale(pv)
        total_lines = send(ed, EM_GETLINECOUNT)
        first0 = send(ed, EM_GETFIRSTVISIBLELINE)
        page = edit_page(ed, s2)
        cont_r, cont_t, cont_b = pw - px(PV_PAD, s2), px(56.0, s2), ph - px(62.0, s2)
        imgl = grab_client(pv)
        cntl, bgl = scroll_pixels_in_strip(
            imgl, cont_r - px(PV_GUTTER, s2) + 2, cont_r - px(4.0, s2), cont_t + px(8.0, s2), cont_b - px(8.0, s2)
        )
        check(
            "长文本预览显示自绘滚动条",
            total_lines > page and cntl > 60,
            f"lines={total_lines} page={page} diff_pixels={cntl} bg={bgl}",
        )
        b.shot(pv, "v07_scroll_05_preview_long_top")
        track_p, track_hp, thumb_hp, top_p = preview_geom(pw, ph, s2, total_lines, page, first0)
        pcx = (track_p["l"] + track_p["r"]) // 2
        # 拖拽滑块到底
        drag_client(pv, (pcx, top_p + thumb_hp // 2), (pcx, track_p["b"] + 40))
        first1 = send(ed, EM_GETFIRSTVISIBLELINE)
        check(
            "预览拖拽滑块到底（首行滚到最大偏移附近）",
            first1 >= total_lines - page - 2 and first1 > first0,
            f"first={first1} max={total_lines - page}",
        )
        b.shot(pv, "v07_scroll_06_preview_long_dragged")
        # 点击轨道上方翻回一页
        track_p, track_hp, thumb_hp, top_p = preview_geom(pw, ph, s2, total_lines, page, first1)
        b.click(pv, pcx, track_p["t"] + 8)
        time.sleep(0.25)
        first2 = send(ed, EM_GETFIRSTVISIBLELINE)
        check(
            "预览点击滚动条轨道上方翻回一页",
            abs((first1 - first2) - page) <= 2,
            f"before={first1} after={first2} page={page}",
        )
        # 滚轮在编辑区上：下滚 3 行、上滚 3 行
        ox, oy = b.client_origin(pv)
        erc = wt.RECT(); u.GetClientRect(ed, ctypes.byref(erc))
        u.SetCursorPos(ox + pw // 2, oy + (erc.bottom + erc.top) // 2 + px(56.0, s2))
        time.sleep(0.2)
        u.mouse_event(0x0800, 0, 0, -120, 0); time.sleep(0.35)
        first3 = send(ed, EM_GETFIRSTVISIBLELINE)
        u.mouse_event(0x0800, 0, 0, 120, 0); time.sleep(0.35)
        first4 = send(ed, EM_GETFIRSTVISIBLELINE)
        check(
            "预览滚轮一格拉 3 行（下滚 +3）",
            first3 - first2 == WHEEL_LINES,
            f"before={first2} after={first3}",
        )
        check(
            "预览滚轮一格拉 3 行（上滚 -3）",
            first4 - first3 == -WHEEL_LINES,
            f"before={first3} after={first4}",
        )
        u.SetForegroundWindow(pv); time.sleep(0.15)
        b.tap(0x1B); time.sleep(0.5)

    # ================= C. 深色模式截图 =================
    kill()
    launch("dark")
    b.focus_target()
    panel = open_panel()
    check("深色模式面板打开", panel != 0 and u.IsWindowVisible(panel) != 0)
    if panel:
        l, t, r, bt = b.win_rect(panel)
        w, h, sc = r - l, bt - t, dpi_scale(panel)
        total = len(read_hist())
        track, track_h, thumb_h, cap = panel_geom(w, h, sc, total)
        b.move(panel, w * 0.3, h * 0.5)
        time.sleep(0.3)
        imgd = grab_client(panel)
        cnt_d, bg_d = scroll_pixels_in_strip(
            imgd, w - px(RAIL_W, sc) + 2, w - 4, px(LIST_TOP + 6.0, sc), h - px(FOOTER_H, sc) - 4
        )
        b.move(panel, (track["l"] + track["r"]) // 2, thumb_top(track, track_h, thumb_h, total, cap, 0) + thumb_h // 2)
        time.sleep(0.3)
        b.shot(panel, "v07_scroll_07_panel_dark_hover")
        check("深色模式面板滚动条可见", cnt_d > 80, f"diff_pixels={cnt_d} bg={bg_d}")
        b.tap(0x1B); time.sleep(0.45)
    pv = open_preview_idx(0)
    if pv:
        b.shot(pv, "v07_scroll_08_preview_dark_long")
        u.SetForegroundWindow(pv); time.sleep(0.15)
        b.tap(0x1B); time.sleep(0.4)
        check("深色模式长文本预览滚动条截图完成", True)
    else:
        check("深色模式长文本预览打开", False)

    kill()
    print(f"\n合计 {len(b.PASS)} PASS / {len(b.FAIL)} FAIL")
    return 0 if not b.FAIL else 1


if __name__ == "__main__":
    sys.exit(main())