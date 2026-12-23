"""v0.8.0 验收（Issue #18）：快捷键三预设（Alt+V / Alt+Q / Win+V）+ 自定义录制保留。

用法：QINGTIE_EXE=<副本> QINGTIE_OUT=<输出目录> python tests/automation/test_hotkey_v08.py
"""

import ctypes, ctypes.wintypes as wt, os, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import test_panel_v05 as b
import test_settings_v06 as s

u = b.u
u.GetForegroundWindow.restype = wt.HWND
u.GetForegroundWindow.argtypes = []

# 设置窗口（默认 660×540，宽模式）通用组几何（逻辑像素）
SW = 660.0
ROW_H = 44.0
CT = 78.0
Y_PRESET = CT + 3 * ROW_H + ROW_H / 2.0      # 232
CARD_R = SW - 24.0
SEG_R = CARD_R - 14.0
X_ALT_V = SEG_R - 3 * 60.0 + 30.0            # 472
X_ALT_Q = SEG_R - 2 * 60.0 + 30.0            # 532
X_WIN_V = SEG_R - 60.0 + 30.0                # 592
X_HOTKEY = SEG_R - 70.0                      # 552
Y_HOTKEY = CT + ROW_H / 2.0                  # 100


def press_win_v():
    s.send(0x5B); time.sleep(0.05)
    s.send(0x56); time.sleep(0.06)
    s.send(0x56, True); time.sleep(0.05)
    s.send(0x5B, True); time.sleep(0.25)


def panel_visible():
    p = b.find_cls("QingTiePanel")
    return bool(p and u.IsWindowVisible(p))


def open_settings_current():
    """面板当前可见时按 Ctrl+, 打开设置（不依赖固定像素点）"""
    s.send(0x11); time.sleep(0.03)
    s.send(0xBC); time.sleep(0.03)
    s.send(0xBC, True); time.sleep(0.03)
    s.send(0x11, True); time.sleep(0.95)
    st = b.find_cls("QingTieSettings")
    if st:
        u.SetForegroundWindow(st); time.sleep(0.2)
        return st if u.IsWindowVisible(st) else 0
    return 0


def settings_logical(st):
    d = u.GetDpiForWindow(st)
    sc = (d if d >= 72 else 96) / 96.0
    cw, ch = s.client_size(st)
    return cw / sc, ch / sc, sc


def main():
    if not os.path.isfile(b.EXE):
        print("找不到被测 exe:", b.EXE); return 2
    s.kill_app(); s.clear_data(); s.launch()
    time.sleep(0.5)

    # 1) 默认配置 + 打开设置
    st = s.open_settings()
    b.check("设置窗口正常打开", st != 0)
    cfg = s.read_config()
    b.check("默认快捷键为 Alt+V（mods=1, vk=0x56），预设/位置/分栏为默认值",
            cfg.get("hotkey_mods", 1) == 1 and cfg.get("hotkey_vk", 0x56) == 0x56
            and cfg.get("panel_pos", 0) == 0 and cfg.get("panel_cols", 1) == 1, cfg)
    sw, sh, ssc = settings_logical(st)
    b.shot(st, "v08_hotkey_01_settings_default")

    # 2) 点击 Alt+Q 预设
    s.click_l(st, X_ALT_Q, Y_PRESET, ssc)
    time.sleep(0.45)
    cfg = s.read_config()
    b.check("点击「Alt+Q」预设后写入 config（mods=1, vk=0x51）",
            cfg.get("hotkey_mods") == 1 and cfg.get("hotkey_vk") == 0x51, cfg.get("hotkey_vk"))
    b.shot(st, "v08_hotkey_02_altq_selected")

    # 3) 关闭设置：旧热键 Alt+V 失效、Alt+Q 可呼出
    s.tap(0x1B); time.sleep(0.45)
    s.hotkey(0x56, alt=True); time.sleep(0.45)
    b.check("旧热键 Alt+V 已失效（面板不出现）", not panel_visible())
    s.hotkey(0x51, alt=True); time.sleep(0.65)
    b.check("Alt+Q 可呼出面板", panel_visible())
    s.tap(0x1B); time.sleep(0.4)

    # 4) 再次打开设置（Alt+Q → 面板 → 设置），切到 Win+V 预设
    s.hotkey(0x51, alt=True); time.sleep(0.65)
    st = open_settings_current()
    b.check("Alt+Q 呼出后可进入设置", st != 0)
    s.click_l(st, X_WIN_V, Y_PRESET, ssc)
    time.sleep(0.5)
    cfg = s.read_config()
    b.check("点击「Win+V」预设后写入 config（mods=8, vk=0x56）",
            cfg.get("hotkey_mods") == 8 and cfg.get("hotkey_vk") == 0x56, cfg.get("hotkey_mods"))
    b.shot(st, "v08_hotkey_03_winv_selected")
    s.tap(0x1B); time.sleep(0.45)

    # 5) Win+V 接管：注入 Win+V 呼出面板，且系统面板/开始菜单不抢前台
    press_win_v(); time.sleep(0.6)
    pv = panel_visible()
    panel = b.find_cls("QingTiePanel")
    fg = u.GetForegroundWindow()
    b.check("Win+V 接管：注入 Win+V 呼出轻贴面板", pv, f"visible={pv}")
    b.check("Win+V 接管：触发后轻贴仍在前台（开始菜单/系统剪贴板未弹出）",
            pv and fg == panel, f"fg={fg} panel={panel}")
    if pv:
        b.shot(panel, "v08_hotkey_04_winv_panel")
    s.tap(0x1B); time.sleep(0.45)

    # 6) 自定义录制仍可用：Win+V 呼出 → 设置 → 点热键框录 Alt+K
    press_win_v(); time.sleep(0.6)
    st = open_settings_current()
    b.check("Win+V 呼出后可进入设置", st != 0)
    s.click_l(st, X_HOTKEY, Y_HOTKEY, ssc)
    time.sleep(0.35)
    s.hotkey(0x4B, alt=True); time.sleep(0.45)
    cfg = s.read_config()
    b.check("自定义录制 Alt+K 生效（mods=1, vk=0x4B）",
            cfg.get("hotkey_mods") == 1 and cfg.get("hotkey_vk") == 0x4B, cfg.get("hotkey_vk"))
    s.tap(0x1B); time.sleep(0.45)
    s.hotkey(0x56, alt=True); time.sleep(0.4)
    old_v = panel_visible()
    s.hotkey(0x4B, alt=True); time.sleep(0.65)
    b.check("自定义 Alt+K 可呼出、Win+V 旧热键不再触发", (not old_v) and panel_visible(), f"old_v={old_v}")

    # 7) 恢复默认：热键回到 Alt+V，新字段同时复位
    st = open_settings_current()
    time.sleep(0.2)
    # 切到「存储与清理」分组并恢复默认
    nav = s.nav_center(sw, 3)
    s.click_l(st, nav[0], nav[1], ssc)
    time.sleep(0.35)
    s.click_l(st, s.reset_x(sw), s.reset_cy(sw, 0), ssc)
    time.sleep(0.5)
    dlg = s.wait_dialog("恢复默认设置")
    if dlg:
        s.confirm_dialog(dlg); time.sleep(0.6)
    cfg = s.read_config()
    b.check("恢复默认后热键回到 Alt+V，新字段回默认",
            cfg.get("hotkey_mods") == 1 and cfg.get("hotkey_vk") == 0x56
            and cfg.get("panel_pos", 0) == 0 and cfg.get("panel_cols", 1) == 1, cfg)
    b.shot(st, "v08_hotkey_05_after_reset")
    s.tap(0x1B); time.sleep(0.4)
    s.hotkey(0x4B, alt=True); time.sleep(0.4)
    k_old = panel_visible()
    s.hotkey(0x56, alt=True); time.sleep(0.65)
    b.check("恢复默认后 Alt+K 失效、Alt+V 立即生效", (not k_old) and panel_visible(), f"k_old={k_old}")
    s.tap(0x1B); time.sleep(0.3)
    s.kill_app()
    print("\n==== RESULT ====")
    print("PASS", len(b.PASS), "FAIL", len(b.FAIL))
    for f in b.FAIL:
        print("  FAILED:", f)
    print("截图目录:", b.OUT)
    return 1 if b.FAIL else 0


if __name__ == "__main__":
    sys.exit(main())