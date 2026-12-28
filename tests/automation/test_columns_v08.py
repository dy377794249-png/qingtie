"""v0.8.0 验收（Issue #19）：面板单栏 / 双栏竖排切换、双栏命中与键盘导航、尺寸约束。

用法：QINGTIE_EXE=<副本> QINGTIE_OUT=<输出目录> python tests/automation/test_columns_v08.py
"""

import ctypes, ctypes.wintypes as wt, os, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import test_panel_v05 as b
import test_settings_v06 as s
import test_panel_v06 as p6

u = b.u
OUT = b.OUT


def hist_texts():
    return [e.get("text", "") for e in s.read_history()]


def dpi(hwnd):
    d = u.GetDpiForWindow(hwnd)
    return (d if d >= 72 else 96) / 96.0


def panel_logical(hwnd):
    l, t, r, bt = b.win_rect(hwnd)
    sc = dpi(hwnd)
    return (r - l) / sc, (bt - t) / sc, sc


def show_alt_v():
    s.hotkey(0x56, alt=True); time.sleep(0.7)
    return b.find_cls("QingTiePanel")


def cols_btn_click(hwnd):
    lw, lh, sc = panel_logical(hwnd)
    # v0.12.0-beta.2 顶部工具栏 34×34 图标按钮，间距 4；设置/扩展/分栏/密度中心距右缘 29/67/105/143，垂直中心 33
    b.click(hwnd, (lw - 105.0) * sc, 33.0 * sc)
    time.sleep(0.6)


def ext_btn_click(hwnd):
    lw, lh, sc = panel_logical(hwnd)
    b.click(hwnd, (lw - 67.0) * sc, 33.0 * sc)
    time.sleep(0.6)


def cell_center(j, col, cols, lw):
    inner_l, inner_r, gap = 8.0, lw - 8.0, 8.0
    cw = (inner_r - inner_l - gap * (cols - 1)) / cols
    left = inner_l + col * (cw + gap)
    return left + cw / 2.0, 98.0 + j * 60.0 + 30.0


def action_xy2(j, col, cols, lw, a):
    inner_l, inner_r, gap = 8.0, lw - 8.0, 8.0
    cw = (inner_r - inner_l - gap * (cols - 1)) / cols
    right = inner_l + col * (cw + gap) + cw
    area_right = right - 12.0
    d, ag = 28.0, 4.0
    r = area_right - (3 - a) * (d + ag)
    return r - d / 2.0, 98.0 + j * 60.0 + 30.0


def click_logical(hwnd, lx, ly, sc, dbl=False):
    # v0.12：整行单击仅选中，dbl=True 用双击触发粘贴
    if dbl:
        b.dblclick(hwnd, lx * sc, ly * sc)
    else:
        b.click(hwnd, lx * sc, ly * sc)


def main():
    if not os.path.isfile(b.EXE):
        print("找不到被测 exe:", b.EXE); return 2
    s.kill_app(); s.clear_data(); s.launch()
    time.sleep(0.6)
    # 造 25 条样本（最新在前）
    for i in range(1, 26):
        s.set_text(f"双栏样本 {i:02d}"); time.sleep(0.28)
    time.sleep(0.3)
    nph, npedit = b.start_target()
    b.focus_target()

    panel = show_alt_v()
    lw, lh, sc = panel_logical(panel)
    b.check("初始单栏：600 宽、7 行高（600×556）", abs(lw - 600) <= 2 and abs(lh - 556) <= 2, f"{lw:.0f}x{lh:.0f}")
    b.shot(panel, "v08_cols_01_single")

    # 1) 点「双栏」→ 920 宽，双栏行优先 7 行 × 2 列 = 14 条可见
    cols_btn_click(panel)
    lw, lh, sc = panel_logical(panel)
    cfg = s.read_config()
    b.check("点击「双栏」：面板 920×556，config.panel_cols=2 且尺寸记忆清零",
            abs(lw - 920) <= 2 and abs(lh - 556) <= 2 and cfg.get("panel_cols") == 2
            and cfg.get("panel_w", 0) == 0 and cfg.get("panel_h", 0) == 0,
            f"{lw:.0f}x{lh:.0f} cols={cfg.get('panel_cols')}")
    b.shot(panel, "v08_cols_02_double_920x556")

    # 2) 双栏右列最后一行（视觉行 6 右列 = 第 14 条）点击直贴
    texts = hist_texts()
    exp = texts[13]
    cx, cy = cell_center(6, 1, 2, lw)
    click_logical(panel, cx, cy, sc, dbl=True); time.sleep(0.8)
    b.check("双栏右列第 14 条双击命中正确（左列序号小、右列序号大）",
            b.target_text().strip() == exp.strip(), f"got={b.target_text()[:20]!r} exp={exp!r}")

    # 3) 重新呼出：右列悬停行内「仅复制」按钮命中
    panel = show_alt_v()
    lw, lh, sc = panel_logical(panel)
    texts = hist_texts()
    exp = texts[3]
    before_target = b.target_text().strip()
    cx, cy = cell_center(1, 1, 2, lw)
    b.move(panel, cx * sc, cy * sc); time.sleep(0.25)
    b.shot(panel, "v08_cols_03_hover_right_col")
    ax, ay = action_xy2(1, 1, 2, lw, 2)
    click_logical(panel, ax, ay, sc); time.sleep(0.6)
    b.check("双栏右列悬停操作区「仅复制」命中正确（写剪贴板为目标条）",
            b.get_text() == exp, f"clip={b.get_text()[:20]!r} exp={exp!r}")
    b.check("「仅复制」不覆盖目标编辑区", b.target_text().strip() == before_target,
            f"target={b.target_text()[:20]!r}")

    # 4) 键盘：↓ 一步跨两列步长（0 → 2），Enter 贴出第 3 条
    b.target_clear(); time.sleep(0.15)
    panel = show_alt_v(); lw, lh, sc = panel_logical(panel)
    texts = hist_texts()
    exp = texts[2]
    s.tap(0x28); time.sleep(0.2); s.tap(0x0D); time.sleep(0.8)
    b.check("双栏下 ↓ 在当前列下移一行（0→2），Enter 贴出对应条目",
            b.target_text().strip() == exp.strip(), f"got={b.target_text()[:20]!r} exp={exp!r}")

    # 5) 键盘：搜索框为空时 → 切到右列（0 → 1），Enter 贴出第 2 条
    b.target_clear(); time.sleep(0.15)
    panel = show_alt_v(); lw, lh, sc = panel_logical(panel)
    texts = hist_texts()
    exp = texts[1]
    s.tap(0x27); time.sleep(0.2); s.tap(0x0D); time.sleep(0.8)
    b.check("双栏下 → 切到同视觉行右列，Enter 贴出第 2 条",
            b.target_text().strip() == exp.strip(), f"got={b.target_text()[:20]!r} exp={exp!r}")

    # 6) PageDown 按双栏容量（14）翻页：选中 0 → 14，Enter 贴出第 15 条
    b.target_clear(); time.sleep(0.15)
    panel = show_alt_v(); lw, lh, sc = panel_logical(panel)
    texts = hist_texts()
    exp = texts[14]
    s.tap(0x22); time.sleep(0.25); s.tap(0x0D); time.sleep(0.8)
    b.check("双栏 PageDown 按容量 14 翻页并贴出第 15 条",
            b.target_text().strip() == exp.strip(), f"got={b.target_text()[:20]!r} exp={exp!r}")

    # 7) 滚轮 1 格按 2 行（4 条）滚动，点首行左列贴出 scroll+0 = 第 5 条
    b.target_clear(); time.sleep(0.15)
    panel = show_alt_v(); lw, lh, sc = panel_logical(panel)
    texts = hist_texts()
    exp = texts[4]
    p6.wheel(panel, -1); time.sleep(0.45)
    cx, cy = cell_center(0, 0, 2, lw)
    click_logical(panel, cx, cy, sc, dbl=True); time.sleep(0.8)
    b.check("双栏滚轮 1 格滚动 4 条，首行左列双击贴出第 5 条",
            b.target_text().strip() == exp.strip(), f"got={b.target_text()[:20]!r} exp={exp!r}")

    # 8) 再点分栏按钮：双栏 → 自动（v0.11 #35），再点一次 → 单栏 600×556
    panel = show_alt_v()
    cols_btn_click(panel)
    lw, lh, sc = panel_logical(panel)
    cfg = s.read_config()
    b.check("点击分栏按钮切到「自动」：920 宽且 config.panel_cols=0",
            abs(lw - 920) <= 2 and cfg.get("panel_cols") == 0,
            f"{lw:.0f}x{lh:.0f} cols={cfg.get('panel_cols')}")
    b.shot(panel, "v08_cols_02b_auto_920")
    cols_btn_click(panel)
    lw, lh, sc = panel_logical(panel)
    cfg = s.read_config()
    b.check("点击「单栏」切回 600×556 且 config.panel_cols=1",
            abs(lw - 600) <= 2 and abs(lh - 556) <= 2 and cfg.get("panel_cols") == 1,
            f"{lw:.0f}x{lh:.0f} cols={cfg.get('panel_cols')}")

    # 9) 双栏最小宽度约束 760：再切双栏后往左拖右边缘
    cols_btn_click(panel)
    lw, lh, sc = panel_logical(panel)
    p6.drag_right_edge(panel, -(920 - 700) * sc)
    time.sleep(0.5)
    lw, lh, sc = panel_logical(panel)
    cfg = s.read_config()
    b.check("双栏拖拽缩窄钳制到最小宽度 760 并写入 config",
            abs(lw - 760) <= 3 and cfg.get("panel_w") == 760, f"{lw:.0f} w={cfg.get('panel_w')}")
    b.shot(panel, "v08_cols_04_min_760")

    # 10) 双栏 + 扩展视图：920×828（本机工作区下 11 行 × 2 列）
    ext_btn_click(panel)
    lw, lh, sc = panel_logical(panel)
    wl_, wt_, wr_, wb_ = s.work_area()
    exp_h = min(828.0, (wb_ - wt_) / sc - 24.0)  # 扩展视图上限 = 工作区逻辑高 - 24（小工作区下收敛）
    b.check("双栏扩展视图：920 宽、高度收敛到工作区上限",
            abs(lw - 920) <= 2 and abs(lh - exp_h) <= 3, f"{lw:.0f}x{lh:.0f} exp_h={exp_h:.0f}")
    b.shot(panel, "v08_cols_05_extended_920x828")

    # 11) 从设置页「通用 → 列表分栏 → 单栏」切回，并验证恢复默认清空设置
    s.send(0x11); time.sleep(0.03); s.send(0xBC); time.sleep(0.03)
    s.send(0xBC, True); s.send(0x11, True); time.sleep(0.95)
    st = b.find_cls("QingTieSettings")
    if st:
        u.SetForegroundWindow(st); time.sleep(0.2)
    # v0.12.0-beta.2 设置窗默认 1100×720；下面设置页内行/分段坐标仍需对照新 settings.rs 布局现场复核
    sw, sh, ssc = 1100.0, 720.0, dpi(st) if st else 2.0
    b.check("从双栏扩展面板打开设置窗口", bool(st and u.IsWindowVisible(st)))
    if st:
        # 设置页通用组「列表分栏」第二段（双栏）当前选中；点第一段「单栏」
        # TODO(beta.2)：以下行号/行高坐标基于旧 660×540 布局，需按新 settings.rs（ROW_H=55、侧栏 238）复核
        x_cols0 = (sw - 24.0 - 14.0) - 3 * 64.0 + 32.0  # v0.11 #35：单栏 / 双栏 / 自动 三段，第一段中心
        y_cols = 78.0 + 6 * 44.0 + 22.0
        s.click_l(st, x_cols0, y_cols, ssc); time.sleep(0.5)
        cfg = s.read_config()
        b.check("设置页切换「单栏」写入 panel_cols=1", cfg.get("panel_cols") == 1, cfg.get("panel_cols"))
        b.shot(st, "v08_cols_06_settings_single_selected")
        # 切到存储与清理组恢复默认（双栏 + 位置已改时一并回默认）
        nav = s.nav_center(sw, 3)
        s.click_l(st, nav[0], nav[1], ssc); time.sleep(0.35)
        s.click_l(st, s.reset_x(sw), s.reset_cy(sw, 0), ssc); time.sleep(0.5)
        dlg = s.wait_dialog("恢复默认设置")
        if dlg:
            s.confirm_dialog(dlg); time.sleep(0.6)
        cfg = s.read_config()
        b.check("恢复默认清空 panel_cols / panel_ext / 尺寸记忆",
                cfg.get("panel_cols") == 1 and cfg.get("panel_ext") is False
                and cfg.get("panel_w", 0) == 0 and cfg.get("panel_h", 0) == 0, cfg)
        s.tap(0x1B); time.sleep(0.45)
        panel = show_alt_v()
        lw, lh, sc = panel_logical(panel)
        b.check("恢复默认后重新呼出为单栏 600×556", abs(lw - 600) <= 2 and abs(lh - 556) <= 2,
                f"{lw:.0f}x{lh:.0f}")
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