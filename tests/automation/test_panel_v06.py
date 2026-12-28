"""轻贴主面板 v0.6.0 验收（Issue #6：拖拽缩放、尺寸记忆、高度推导行数、扩展视图）。

用法：
    python tests/automation/test_panel_v06.py

可选环境变量：QINGTIE_EXE / QINGTIE_OUT（同 test_panel_v05.py）。
脚本会结束正在运行的 qingtie.exe，并清空被测 exe 同目录 data/（history/images/config）。
"""

import ctypes, ctypes.wintypes as wt, subprocess, time, os, sys, json, shutil

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import test_panel_v05 as b  # 复用剪贴板/输入/截图/检查等基础工具

u = b.u
EXE, OUT = b.EXE, b.OUT
DATA = os.path.join(os.path.dirname(EXE), "data")
CFG = os.path.join(DATA, "config.json")
HIST = os.path.join(DATA, "history.json")

# 与 src/ui.rs 同步（v0.12.0-beta.2 逻辑像素）
PANEL_W = 600.0
MIN_W, MIN_H = 460.0, 220.0
MAX_W = 1100.0
EXT_W = 920.0
EXT_ROWS = 20
LIST_TOP, ROW_H, FOOTER_H, CARD_H = 98.0, 60.0, 38.0, 56.0
DEFAULT_ROWS = 7

check = b.check


# 仅跟踪本脚本自己启动的进程 PID；结束时只结束该 PID，不按映像名强杀所有 qingtie.exe。
_PROC = None

def kill():
    global _PROC
    if _PROC is not None and _PROC.poll() is None:
        subprocess.run(["taskkill", "/PID", str(_PROC.pid), "/F"], capture_output=True)
        time.sleep(0.3)
    _PROC = None
    # 注意：不要随意放开下面这行（会误杀用户正在用的实例）；仅确认无其它实例保留时使用：
    # subprocess.run(["taskkill", "/IM", "qingtie.exe", "/F"], capture_output=True)
    # time.sleep(0.5)


def clear():
    for f in (HIST, CFG):
        if os.path.isfile(f):
            os.remove(f)
    imgd = os.path.join(DATA, "images")
    if os.path.isdir(imgd):
        shutil.rmtree(imgd)


def launch(env_extra=None):
    global _PROC
    env = dict(os.environ)
    if env_extra:
        env.update(env_extra)
    _PROC = subprocess.Popen([EXE], cwd=os.path.dirname(EXE), env=env)
    time.sleep(1.3)


def read_cfg():
    try:
        return json.load(open(CFG, encoding="utf-8"))
    except Exception:
        return {}


def read_hist():
    from qt_history import read_history_file
    return read_history_file(HIST)


def dpi_scale(hwnd):
    try:
        return u.GetDpiForWindow(hwnd) / 96.0
    except Exception:
        return 1.0


def rect(hwnd):
    return b.win_rect(hwnd)


def origin(hwnd):
    return b.client_origin(hwnd)


def drag(p1, p2, steps=14):
    """从屏幕坐标 p1 拖到 p2（真实鼠标按下/移动/抬起，触发 WM_ENTERSIZEMOVE/WM_EXITSIZEMOVE）"""
    u.SetCursorPos(int(p1[0]), int(p1[1]))
    time.sleep(0.15)
    u.mouse_event(0x0002, 0, 0, 0, 0)
    time.sleep(0.1)
    for i in range(1, steps + 1):
        x = p1[0] + (p2[0] - p1[0]) * i / steps
        y = p1[1] + (p2[1] - p1[1]) * i / steps
        u.SetCursorPos(int(round(x)), int(round(y)))
        time.sleep(0.025)
    time.sleep(0.1)
    u.mouse_event(0x0004, 0, 0, 0, 0)
    time.sleep(0.5)


def drag_right_edge(hwnd, dx_px):
    l, t, r, bt = rect(hwnd)
    drag((r - 3, (t + bt) // 2), (r - 3 + dx_px, (t + bt) // 2))


def drag_bottom_edge(hwnd, dy_px):
    l, t, r, bt = rect(hwnd)
    drag(((l + r) // 2, bt - 3), ((l + r) // 2, bt - 3 + dy_px))


def wheel(hwnd, notches):
    ox, oy = origin(hwnd)
    l, t, r, bt = rect(hwnd)
    u.SetCursorPos(ox + (r - l) // 2, oy + min((bt - t) - 40, 200))
    time.sleep(0.15)
    step = 120 if notches > 0 else -120
    for _ in range(abs(notches)):
        u.mouse_event(0x0800, 0, 0, step, 0)
        time.sleep(0.18)
    time.sleep(0.25)


def ext_center(w, h, sc):
    # v0.12.0-beta.2 顶部工具栏 34×34 按钮：设置中心 w-29sc，扩展在其左侧 38sc；垂直中心 33sc
    return w - 67.0 * sc, 33.0 * sc


def settings_center(w, h, sc):
    return w - 29.0 * sc, 33.0 * sc


def find_dialog(title):
    res = []
    def cb(h, lp):
        buf = ctypes.create_unicode_buffer(256)
        u.GetWindowTextW(h, buf, 256)
        if buf.value == title and u.IsWindowVisible(h):
            res.append(h)
        return True
    u.EnumWindows(b.EnumWindowsProc(cb), 0)
    return res[0] if res else 0


def wait_dialog(title):
    for _ in range(40):
        d = find_dialog(title)
        if d:
            return d
        time.sleep(0.05)
    return 0


def open_panel():
    hotkey_ok = True
    b.hotkey(0x56, alt=True)
    time.sleep(0.75)
    panel = b.find_cls("QingTiePanel")
    if not u.IsWindowVisible(panel):
        b.hotkey(0x56, alt=True)
        time.sleep(0.75)
    return panel


def rows_from_h(h_px, sc):
    # 与 Rust ui::rows_for_height 一致：列表区可用物理像素 / 行高（+2px 容差），1..30 行
    avail = h_px - (LIST_TOP + FOOTER_H) * sc
    rows = int((avail + 2) // (ROW_H * sc)) if avail > 0 else 1
    return max(1, min(30, rows))


def main():
    if not os.path.isfile(EXE):
        print("找不到被测 exe:", EXE)
        return 2
    kill()
    clear()
    launch()
    samples = [f"面板缩放样本 {i:02d}" for i in range(1, 26)]
    for s in samples:
        b.set_text(s)
        time.sleep(0.34)

    panel = open_panel()
    check("面板窗口存在且可呼出", panel != 0 and u.IsWindowVisible(panel) != 0)
    sc = dpi_scale(panel)
    l, t, r, bt = rect(panel)
    w, h = r - l, bt - t
    print(f"  panel {w}x{h} scale={sc:.2f} rows={rows_from_h(h, sc)}")
    check("默认 600 宽、最多 7 行高（25 条只显示 7 行）",
          abs(w / sc - PANEL_W) <= 1 and abs(h / sc - (LIST_TOP + 7 * ROW_H + FOOTER_H)) <= 1.5,
          f"{w/sc:.0f}x{h/sc:.0f}")

    # 1) 拖右边缘缩窄：600 → 480
    drag_right_edge(panel, -80 * sc)
    l, t, r, bt = rect(panel)
    w, h = r - l, bt - t
    cfg = read_cfg()
    check("拖拽右边缘缩窄到 480 并写入 config",
          abs(w / sc - 480) <= 2 and cfg.get("panel_w") == 480 and cfg.get("panel_h") == 556,
          f"w={w/sc:.0f} cfg={cfg.get('panel_w')}x{cfg.get('panel_h')}")

    # 2) 拖下边缘压到 3 行高：556 → 316
    drag_bottom_edge(panel, -240 * sc)
    l, t, r, bt = rect(panel)
    w, h = r - l, bt - t
    cfg = read_cfg()
    check("拖拽下边缘压到 3 行高（316）并写入 config",
          abs(h / sc - 316) <= 2 and cfg.get("panel_h") == 316 and rows_from_h(h, sc) == 3,
          f"h={h/sc:.0f} rows={rows_from_h(h, sc)} cfg_h={cfg.get('panel_h')}")
    b.shot(panel, "v06_panel_01_resized_480x316")

    # 3) 3 行高下滚轮滚动 + 行命中：滚 2 格 scroll 0→4，点第 1 行应贴出 index 4（样本 21）
    b.tap(0x1B); time.sleep(0.3)
    nph, npedit = b.start_target()
    b.focus_target(); b.target_clear()
    panel = open_panel()
    w, h, sc = rrect(panel)
    # 捕获时间戳存在毫秒级抖动，可见顺序以 history.json 中保存的排序为准（默认按置顶+时间倒序）
    order_before = [e.get("text", "") for e in read_hist()]
    wheel(panel, -2)
    b.shot(panel, "v06_panel_02_scrolled_3rows")
    cx, cy = b.row_center(0, w, sc)
    b.dblclick(panel, cx, cy)
    time.sleep(0.9)
    got = b.target_text().strip()
    expect = order_before[4] if len(order_before) > 4 else ""
    check("3 行高下滚轮滚动生效（滚 2 格 scroll=4，双击首行贴出第 5 条）",
          expect != "" and got == expect and got != order_before[0], f"got={got!r} expect={expect!r} first={order_before[:1]}")

    # 4) 重启后尺寸记忆生效
    kill()
    launch()
    panel = open_panel()
    l, t, r, bt = rect(panel)
    w, h = r - l, bt - t
    check("重启后尺寸记忆生效（仍为 480×316）",
          abs(w / sc - 480) <= 2 and abs(h / sc - 316) <= 2, f"{w/sc:.0f}x{h/sc:.0f}")

    # 5) 缩放尺寸下行内按钮命中与绘制一致
    #    注意：步骤 3 直贴样本 21 后它被置顶到第 1 行（既有行为），当前顺序为 [21, 25, 24, 23, ...]，第 2 行应为样本 25
    w, h, sc = rrect(panel)
    cx, cy = b.row_center(1, w, sc)
    b.move(panel, cx, cy)
    b.shot(panel, "v06_panel_03_hover_action_resized")
    ax, ay = b.action_xy(1, 3, w, sc)
    n_before = len(read_hist())
    top2_before = [e.get("text", "") for e in read_hist()[:2]]
    b.click(panel, ax, ay)
    time.sleep(0.4)
    texts = [e.get("text", "") for e in read_hist()]
    expect_deleted = top2_before[1] if len(top2_before) > 1 else ""
    check("缩放后行内按钮命中与绘制一致（删除第 2 行，其余条目保留）",
          len(texts) == n_before - 1 and expect_deleted not in texts and top2_before[0] in texts,
          f"deleted={expect_deleted!r} n={len(texts)}")

    # 6) 扩展视图：真实工作区下宽 920、高度收敛到工作区（行数 > 7）
    w, h, sc = rrect(panel)
    ex, ey = ext_center(w, h, sc)
    b.move(panel, ex, ey)
    b.shot(panel, "v06_panel_04_topbar_ext_hover")
    b.click(panel, ex, ey)
    time.sleep(0.6)
    w, h, sc = rrect(panel)
    ext_rows = rows_from_h(h, sc)
    cfg = read_cfg()
    check("点击「扩展」进入扩展视图（宽 920、更多行、尺寸已清空预设）",
          abs(w / sc - EXT_W) <= 2 and ext_rows >= 8 and cfg.get("panel_ext") is True
          and cfg.get("panel_w", 0) == 0 and cfg.get("panel_h", 0) == 0,
          f"{w/sc:.0f}x{h/sc:.0f} rows={ext_rows} ext={cfg.get('panel_ext')}")
    b.shot(panel, "v06_panel_05_extended")

    # 7) 再点「标准」回到 600 宽、自动 7 行
    ex, ey = ext_center(w, h, sc)
    b.click(panel, ex, ey)
    time.sleep(0.6)
    w, h, sc = rrect(panel)
    cfg = read_cfg()
    check("再点「标准」回到 600 宽自动 7 行",
          abs(w / sc - PANEL_W) <= 2 and abs(h / sc - (LIST_TOP + 7 * ROW_H + FOOTER_H)) <= 2
          and cfg.get("panel_ext") is False,
          f"{w/sc:.0f}x{h/sc:.0f} ext={cfg.get('panel_ext')}")

    # 8) 最小约束 460×220
    drag_right_edge(panel, -400 * sc)
    drag_bottom_edge(panel, -400 * sc)
    w, h, sc = rrect(panel)
    cfg = read_cfg()
    check("最小尺寸约束 460×220",
          abs(w / sc - MIN_W) <= 2 and abs(h / sc - MIN_H) <= 2 and cfg.get("panel_w") == 460 and cfg.get("panel_h") == 220,
          f"{w/sc:.0f}x{h/sc:.0f} cfg={cfg.get('panel_w')}x{cfg.get('panel_h')}")
    b.shot(panel, "v06_panel_06_min_460x220")

    # 9) 最大约束：用 QINGTIE_FORCE_WORK_AREA=800x600 模拟较小工作区（max_w=784、max_h=576），拖到超界应被钳制
    kill()
    launch({"QINGTIE_FORCE_WORK_AREA": "800x600"})
    panel = open_panel()
    w, h, sc = rrect(panel)
    drag_right_edge(panel, 400 * sc)
    drag_bottom_edge(panel, 500 * sc)
    w, h, sc = rrect(panel)
    cfg = read_cfg()
    check("最大尺寸约束（工作区 800×600 → 宽钳到 784、高钳到 576）",
          abs(w / sc - 784) <= 2 and abs(h / sc - 576) <= 2 and cfg.get("panel_w") == 784 and cfg.get("panel_h") == 576,
          f"{w/sc:.0f}x{h/sc:.0f} cfg={cfg.get('panel_w')}x{cfg.get('panel_h')}")
    b.shot(panel, "v06_panel_07_max_784x576")

    # 10) 恢复默认设置会清掉面板尺寸记忆与扩展标志，面板回到 600×556
    sx, sy = settings_center(w, h, sc)
    b.click(panel, sx, sy)
    time.sleep(0.9)
    st = b.find_cls("QingTieSettings")
    if st:
        ssc = dpi_scale(st)
        ox, oy = origin(st)
        # TODO(beta.2)：下面导航项 x/y 与危险卡片「恢复默认」按钮坐标基于旧 660×540 布局，
        # 需按新 settings.rs（1100×720、侧栏 238、ROW_H=55）跑一次 GUI 回归后复核。
        # 左侧栏「存储与清理」（第 4 项，下标 3）
        u.SetCursorPos(ox + int(84 * ssc), oy + int((72 + 3 * 36 + 16) * ssc))
        time.sleep(0.15)
        u.mouse_event(2, 0, 0, 0, 0); u.mouse_event(4, 0, 0, 0, 0)
        time.sleep(0.45)
        # 危险操作卡片里的「恢复默认」
        u.SetCursorPos(ox + int((660 - 24 - 52) * ssc), oy + int((78 + 232 + 52 + 26) * ssc))
        time.sleep(0.15)
        u.mouse_event(2, 0, 0, 0, 0); u.mouse_event(4, 0, 0, 0, 0)
        dlg = wait_dialog("恢复默认设置")
        if dlg:
            u.PostMessageW(dlg, 0x0111, 6, 0)
            time.sleep(0.6)
    w, h, sc = rrect(panel)
    cfg = read_cfg()
    check("恢复默认设置清空面板尺寸记忆（回到 600×556、panel_ext=false）",
          abs(w / sc - PANEL_W) <= 2 and abs(h / sc - (LIST_TOP + 7 * ROW_H + FOOTER_H)) <= 2
          and cfg.get("panel_w", 0) == 0 and cfg.get("panel_h", 0) == 0 and cfg.get("panel_ext") is not True,
          f"{w/sc:.0f}x{h/sc:.0f} cfg={cfg.get('panel_w')}x{cfg.get('panel_h')} ext={cfg.get('panel_ext')}")
    # 关掉仍打开的设置窗，再收起面板
    b.tap(0x1B); time.sleep(0.4)
    if u.IsWindowVisible(st):
        b.tap(0x1B); time.sleep(0.4)
    kill()

    # 11) 大工作区（1600×1700 逻辑，经 QINGTIE_FORCE_WORK_AREA 模拟）下扩展视图达到 20 行，且 PageDown 可滚到末尾
    launch({"QINGTIE_FORCE_WORK_AREA": "1600x1700"})
    panel = open_panel()
    w, h, sc = rrect(panel)
    ex, ey = ext_center(w, h, sc)
    b.click(panel, ex, ey)
    time.sleep(0.7)
    l, t, r, bt = rect(panel)
    w, h = r - l, bt - t
    rows = rows_from_h(h, sc)
    cfg = read_cfg()
    check("大工作区下扩展视图达到 20 行（1600×1700 模拟）",
          abs(w / sc - EXT_W) <= 2 and rows == EXT_ROWS and cfg.get("panel_ext") is True,
          f"{w/sc:.0f}x{h/sc:.0f} rows={rows}")
    # 收起后重新呼出，重置选中与滚动；Home → PageDown(20) → Enter 应贴出可见顺序第 21 条
    b.tap(0x1B); time.sleep(0.35)
    b.focus_target(); b.target_clear()
    order2 = [e.get("text", "") for e in read_hist()]
    expect2 = order2[20] if len(order2) > 20 else ""
    panel = open_panel()
    b.tap(0x24); time.sleep(0.2)   # Home
    b.tap(0x22); time.sleep(0.3)   # PageDown
    b.tap(0x0D); time.sleep(0.9)   # Enter 直贴
    got = b.target_text().strip()
    check("20 行可见时 PageDown 翻页并贴出第 21 条", expect2 != "" and got == expect2, f"got={got!r} expect={expect2!r}")

    kill()
    print("\n==== RESULT ====")
    print("PASS", len(b.PASS), "FAIL", len(b.FAIL))
    for f in b.FAIL:
        print("  FAILED:", f)
    print("截图目录:", OUT)
    if b.TARGET_HWND[0]:
        u.PostMessageW(b.TARGET_HWND[0], 0x0010, 0, 0)
    return 1 if b.FAIL else 0


def rrect(hwnd):
    """返回 (宽, 高, 缩放)，宽高为物理像素"""
    l, t, r, bt = rect(hwnd)
    return r - l, bt - t, dpi_scale(hwnd)


if __name__ == "__main__":
    sys.exit(main())