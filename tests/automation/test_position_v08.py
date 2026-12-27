"""v0.8.0 验收（Issue #20）：呼出位置四选项（居中 / 鼠标指针 / 左侧 / 右侧）。

用法：QINGTIE_EXE=<副本> QINGTIE_OUT=<输出目录> python tests/automation/test_position_v08.py
"""

import ctypes, ctypes.wintypes as wt, os, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import test_panel_v05 as b
import test_settings_v06 as s

u = b.u
OUT = b.OUT
SW, SH = 660.0, 540.0


def work_area():
    """主屏工作区（物理像素）"""
    r = wt.RECT()
    ok = u.SystemParametersInfoW(0x0030, 0, ctypes.byref(r), 0)
    if not ok:
        return 0, 0, 1920, 1080
    return r.left, r.top, r.right, r.bottom


def dpi(hwnd):
    d = u.GetDpiForWindow(hwnd)
    return (d if d >= 72 else 96) / 96.0


def panel_logical_rect(hwnd):
    l, t, r, bt = b.win_rect(hwnd)
    sc = dpi(hwnd)
    return l / sc, t / sc, (r - l) / sc, (bt - t) / sc, sc


def show_alt_v():
    s.hotkey(0x56, alt=True); time.sleep(0.7)
    return b.find_cls("QingTiePanel")


def open_settings_from_panel(panel):
    s.open_settings()
    st = b.find_cls("QingTieSettings")
    if st:
        u.SetForegroundWindow(st); time.sleep(0.25)
    return st


def click_pos(st, idx):
    """设置通用组「面板位置」四段之一：0 居中/1 鼠标/2 左侧/3 右侧"""
    l, t, r, bt = b.win_rect(st)
    sw = (r - l) / dpi(st)
    sc = dpi(st)
    # v0.10 起通用组新增「窗口形态」行（第 5 行），浮窗位置顺延到第 6 行（索引 5）
    x = 440.0 + idx * 52.0
    y = 320.0
    s.click_l(st, x, y, sc); time.sleep(0.45)


def press_esc_close_settings():
    s.tap(0x1B); time.sleep(0.5)


def main():
    if not os.path.isfile(b.EXE):
        print("找不到被测 exe:", b.EXE); return 2
    s.kill_app(); s.clear_data(); s.launch(); time.sleep(0.6)
    for i in range(1, 6):
        s.set_text(f"位置样本 {i}"); time.sleep(0.28)
    time.sleep(0.3)
    b.start_target(); b.focus_target()
    wl, wtp, wr, wb = work_area()
    sc0 = 2.0
    W, H = (wr - wl) / sc0, (wb - wtp) / sc0
    print(f"  work area 逻辑: {W:.0f}x{H:.0f}")
    cfg = s.read_config()
    b.check("默认配置 panel_pos=0（屏幕居中）", cfg.get("panel_pos", 0) == 0, cfg.get("panel_pos", 0))

    # 0) 屏幕居中
    panel = show_alt_v()
    x, y, pw, ph, sc = panel_logical_rect(panel)
    ex = wl / sc + (W - pw) / 2.0
    ey = wtp / sc + H * 0.18
    b.check("居中模式：水平居中 + 垂直约 18% 工作区高度",
            abs(x - ex) <= 2.0 and abs(y - ey) <= 3.0,
            f"x={x:.0f} y={y:.0f} exp=({ex:.0f},{ey:.0f})")
    b.shot(panel, "v08_pos_00_center")

    # 选「鼠标」：设置页点第 2 段
    st = open_settings_from_panel(panel)
    b.check("从居中面板打开设置窗口", bool(st and u.IsWindowVisible(st)))
    click_pos(st, 1)
    cfg = s.read_config()
    b.check("设置页点击「鼠标」写入 panel_pos=1", cfg.get("panel_pos") == 1, cfg.get("panel_pos"))
    b.shot(st, "v08_pos_05_settings_row")
    press_esc_close_settings()

    # 1) 鼠标指针位置（远离边缘）：指针右下方偏移 12 逻辑像素
    px, py = 300, 160
    u.SetCursorPos(int(px * sc), int(py * sc)); time.sleep(0.2)
    panel = show_alt_v()
    x, y, pw, ph, sc = panel_logical_rect(panel)
    b.check("鼠标模式：面板出现在指针右下方 12 逻辑像素处",
            abs(x - (px + 12)) <= 2 and abs(y - (py + 12)) <= 2,
            f"({x:.0f},{y:.0f}) exp=({px + 12},{py + 12})")
    b.shot(panel, "v08_pos_01_mouse")
    s.tap(0x1B); time.sleep(0.35)

    # 2) 鼠标指针靠近工作区右边缘：面板完整钳制在工作区内（不越界）
    px, py = 1400, 160
    u.SetCursorPos(int(px * sc), int(py * sc)); time.sleep(0.2)
    panel = show_alt_v()
    x, y, pw, ph, sc = panel_logical_rect(panel)
    cx = W - pw
    b.check("鼠标模式：指针靠近右边缘时钳制到工作区内（不越界）",
            abs(x - cx) <= 2 and abs(y - (py + 12)) <= 2,
            f"({x:.0f},{y:.0f}) exp=({cx:.0f},{py + 12})")
    b.shot(panel, "v08_pos_02_mouse_clamped")
    s.tap(0x1B); time.sleep(0.35)

    # 3) 左侧（先把指针移到屏幕中部，避免面板落在右下角被系统输入法浮条遮挡）
    u.SetCursorPos(int(500 * sc), int(300 * sc)); time.sleep(0.15)
    panel = show_alt_v()
    st = open_settings_from_panel(panel)
    click_pos(st, 2)
    cfg = s.read_config()
    b.check("设置页点击「左侧」写入 panel_pos=2", cfg.get("panel_pos") == 2, cfg.get("panel_pos"))
    press_esc_close_settings()
    u.SetCursorPos(int(700 * sc), int(400 * sc)); time.sleep(0.15)
    panel = show_alt_v()
    x, y, pw, ph, sc = panel_logical_rect(panel)
    ey = wtp / sc + (H - ph) / 2.0
    b.check("左侧模式：贴工作区左边缘 16 逻辑像素、垂直居中",
            abs(x - 16.0) <= 2 and abs(y - ey) <= 2,
            f"({x:.0f},{y:.0f}) exp=(16,{ey:.0f})")
    b.shot(panel, "v08_pos_03_left")
    s.tap(0x1B); time.sleep(0.35)

    # 4) 右侧
    panel = show_alt_v()
    st = open_settings_from_panel(panel)
    click_pos(st, 3)
    cfg = s.read_config()
    b.check("设置页点击「右侧」写入 panel_pos=3", cfg.get("panel_pos") == 3, cfg.get("panel_pos"))
    press_esc_close_settings()
    u.SetCursorPos(int(700 * sc), int(400 * sc)); time.sleep(0.15)
    panel = show_alt_v()
    x, y, pw, ph, sc = panel_logical_rect(panel)
    ex = W - 16.0 - pw
    b.check("右侧模式：贴工作区右边缘 16 逻辑像素、垂直居中",
            abs(x - ex) <= 2 and abs(y - ey) <= 2,
            f"({x:.0f},{y:.0f}) exp=({ex:.0f},{ey:.0f})")
    b.shot(panel, "v08_pos_04_right")
    s.tap(0x1B); time.sleep(0.35)

    # 5) 重启后保留右侧位置
    s.kill_app(); time.sleep(0.4); s.launch(); time.sleep(0.75)
    b.focus_target()
    panel = show_alt_v()
    x, y, pw, ph, sc = panel_logical_rect(panel)
    b.check("重启后仍按已保存的右侧位置呼出",
            abs(x - ex) <= 2 and abs(y - ey) <= 2, f"({x:.0f},{y:.0f})")

    # 6) 恢复默认设置：panel_pos 回到 0（居中）
    st = open_settings_from_panel(panel)
    click_pos(st, 2)  # 先改成左侧
    s.click_l(st, s.nav_center(SW, 3)[0], s.nav_center(SW, 3)[1], dpi(st)); time.sleep(0.35)
    s.click_l(st, s.reset_x(SW), s.reset_cy(SW, 0), dpi(st)); time.sleep(0.5)
    dlg = s.wait_dialog("恢复默认设置")
    if dlg:
        s.confirm_dialog(dlg); time.sleep(0.6)
    cfg = s.read_config()
    b.check("恢复默认设置将 panel_pos 复位为 0", cfg.get("panel_pos") == 0, cfg.get("panel_pos"))
    press_esc_close_settings()
    u.SetCursorPos(int(300 * sc), int(160 * sc)); time.sleep(0.15)
    panel = show_alt_v()
    x, y, pw, ph, sc = panel_logical_rect(panel)
    ex = wl / sc + (W - pw) / 2.0
    ey = wtp / sc + H * 0.18
    b.check("恢复默认后重新呼出回到屏幕居中位置",
            abs(x - ex) <= 2 and abs(y - ey) <= 3.0,
            f"({x:.0f},{y:.0f}) exp=({ex:.0f},{ey:.0f})")
    s.tap(0x1B); time.sleep(0.3)
    s.kill_app()
    print("\n==== RESULT ====")
    print("PASS", len(b.PASS), "FAIL", len(b.FAIL))
    for f in b.FAIL:
        print("  FAILED:", f)
    print("截图目录:", OUT)
    return 1 if b.FAIL else 0


if __name__ == "__main__":
    sys.exit(main())