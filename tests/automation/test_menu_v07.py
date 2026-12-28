"""轻贴自绘上下文菜单与托盘菜单 v0.7.0 验收（Issue #8）。

覆盖：
    - 行右键菜单：自绘 QingTieMenu 出现、浅色/深色主题背景、首项高亮、尺寸（条目数一致）
    - 键盘：↑/↓ 选择、Enter 触发（置顶/仅复制/显示敏感内容/删除）、Esc 关闭
    - 鼠标：点击菜单项打开预览、点击菜单外部关闭且不穿透
    - 托盘菜单：WM_TRAY 触发自绘菜单、7 项 + 3 分隔线尺寸、Enter 打开轻贴、Esc 关闭
    - 静态核对：菜单文案与快捷键列、无原生 TrackPopupMenu/AppendMenuW 残留
    - 截图：v07_menu_*.png

用法：
    QINGTIE_EXE=... QINGTIE_OUT=... python tests/automation/test_menu_v07.py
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

WM_APP = 0x8000
WM_TRAY = WM_APP + 1
WM_RBUTTONUP = 0x0205
# 与 src/menu.rs 同步的逻辑像素常量
ITEM_H, PAD_Y, SEP_H = 34.0, 6.0, 9.0


def px(v, sc):
    # Rust f32::round 半入远离零（与 src/menu.rs 的 px() 一致）；Python round 是银行家舍入
    return int(v * sc + 0.5)


_PROC = None
def kill():
    global _PROC
    if _PROC is not None and _PROC.poll() is None:
        subprocess.run(["taskkill", "/PID", str(_PROC.pid), "/F"], capture_output=True)
        time.sleep(0.3)
    _PROC = None
    # 注意：不要随意放开下面这行（会误杀用户正在用的实例）；仅确认无其它实例保留时使用：
    # subprocess.run(["taskkill", "/IM", "qingtie.exe", "/F"], capture_output=True)
    # time.sleep(0.85)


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


def dpi_scale(hwnd):
    return u.GetDpiForWindow(hwnd) / 96.0


def win_size(hwnd):
    l, t, r, bt = b.win_rect(hwnd)
    return r - l, bt - t


def grab_client(hwnd):
    ox, oy = b.client_origin(hwnd)
    rc = wt.RECT(); u.GetClientRect(hwnd, ctypes.byref(rc))
    return ImageGrab.grab(bbox=(ox, oy, ox + rc.right, oy + rc.bottom), all_screens=True).convert("RGB")


def open_panel():
    for _ in range(4):
        b.hotkey(0x56, alt=True)
        time.sleep(0.7)
        panel = b.find_cls("QingTiePanel")
        if panel and u.IsWindowVisible(panel):
            return panel
        time.sleep(0.25)
    return b.find_cls("QingTiePanel")


def row_xy(panel, idx):
    l, t, r, bt = b.win_rect(panel)
    w = r - l
    sc = dpi_scale(panel)
    _, cy = b.row_center(idx, w, sc)
    return w * 0.5, cy


def open_row_menu(panel, idx):
    x, y = row_xy(panel, idx)
    b.move(panel, x, y)
    b.click(panel, x, y, right=True)
    time.sleep(0.55)
    m = b.find_cls("QingTieMenu")
    return m if (m and u.IsWindowVisible(m)) else 0


def open_tray_menu(main_hwnd, sx=900, sy=420):
    u.SetCursorPos(sx, sy)
    time.sleep(0.12)
    u.PostMessageW(main_hwnd, WM_TRAY, 0, WM_RBUTTONUP)
    time.sleep(0.55)
    m = b.find_cls("QingTieMenu")
    if m and u.IsWindowVisible(m):
        u.SetForegroundWindow(m)
        time.sleep(0.2)
        return m
    return 0


def menu_expected_h(items, seps, sc):
    """菜单按元素逐项 px() 取整后累加（与 src/menu.rs 一致），不能对总和取整。"""
    return 2 * px(PAD_Y, sc) + items * px(ITEM_H, sc) + seps * px(SEP_H, sc)


def item_center_y(idx, sep_index):
    """逻辑像素：第 idx 项中心 y；sep_index 为带 separator_before 的首项下标"""
    return PAD_Y + idx * ITEM_H + (SEP_H if idx >= sep_index else 0.0) + ITEM_H / 2


def close_menu_with_esc():
    b.tap(0x1B)
    time.sleep(0.35)


def main():
    if not os.path.isfile(EXE):
        print("找不到被测 exe:", EXE)
        return 2
    kill()
    clear()
    launch("light")
    b.start_target()
    b.focus_target()
    b.target_clear()
    # 最新在前：索引 0 = B，1 = A，2 = 手机号（敏感）
    for s, wait in [("13800138000", 0.5), ("菜单验收文本A", 0.5), ("菜单验收文本B", 0.55)]:
        b.set_text(s)
        time.sleep(wait)
    hist0 = read_hist()
    check("准备 3 条历史（含 1 条敏感手机号）",
          len(hist0) >= 3 and any(e.get("text") == "13800138000" and e.get("sensitive") for e in hist0),
          f"len={len(hist0)}")

    panel = open_panel()
    check("面板打开", panel != 0 and u.IsWindowVisible(panel) != 0)
    mw_norm, mh_norm = 0, 0

    # 1. 行右键菜单：浅色 + 首项高亮 + 尺寸
    menu = open_row_menu(panel, 0)
    check("行右键打开自绘 QingTieMenu", menu != 0, f"menu={menu}")
    if menu:
        sc = dpi_scale(menu)
        mw_norm, mh_norm = win_size(menu)
        check("行菜单尺寸符合 6 项 + 2 分隔线（234 逻辑像素）",
              abs(mh_norm - menu_expected_h(6, 2, sc)) <= 3,
              f"size={mw_norm}x{mh_norm} sc={sc}")
        img = grab_client(menu)
        bg = img.getpixel((mw_norm // 2, mh_norm - 6))
        sel = img.getpixel((mw_norm - px(8.0, sc), px(item_center_y(0, 4), sc)))
        check("浅色菜单背景与面板主题一致（白色）", min(bg) > 240, f"bg={bg}")
        check("首项默认高亮为主色蓝", sel[2] > 180 and sel[0] < 90, f"pixel={sel}")
        b.shot(menu, "v07_menu_01_row_light")
        close_menu_with_esc()
        check("Esc 关闭菜单且面板保留", not u.IsWindowVisible(menu) and u.IsWindowVisible(panel))

    # 2. 键盘 Enter 执行首项：置顶
    menu = open_row_menu(panel, 0)
    if menu:
        b.tap(0x0D)
        time.sleep(0.55)
        h = read_hist()
        hit = next((e for e in h if e.get("text") == "菜单验收文本B"), {})
        check("Enter 触发首项「置顶」", bool(hit.get("pinned")) and not u.IsWindowVisible(menu),
              f"pinned={hit.get('pinned')}")

    # 3. 键盘 ↓↓ + Enter：仅复制（第 3 项）
    b.target_clear()
    menu = open_row_menu(panel, 0)
    if menu:
        b.tap(0x28); time.sleep(0.08)
        b.tap(0x28); time.sleep(0.08)
        b.tap(0x0D)
        time.sleep(0.6)
        clip = b.get_text()
        tgt = b.target_text()
        check("↓↓ + Enter 触发「仅复制」写剪贴板且不粘贴",
              clip == "菜单验收文本B" and tgt == "" and not u.IsWindowVisible(menu),
              f"clip={clip[:20]!r} target={tgt!r}")
        check("仅复制后自动收起面板并恢复目标窗口",
              not u.IsWindowVisible(panel) and u.IsWindowVisible(b.TARGET_HWND[0]) != 0)

    # 4. 鼠标点击第 2 项：预览 / 编辑
    panel = open_panel()
    check("仅复制后可再次呼出面板", panel != 0 and u.IsWindowVisible(panel) != 0)
    menu = open_row_menu(panel, 0)
    check("预览测试前行右键菜单打开", menu != 0)
    if menu:
        sc = dpi_scale(menu)
        mw, mh = win_size(menu)
        b.click(menu, mw // 2, px(item_center_y(1, 4), sc))
        time.sleep(0.95)
        pv = b.find_cls("QingTiePreview")
        check("鼠标点击「预览 / 编辑…」打开预览并关闭菜单",
              pv != 0 and u.IsWindowVisible(pv) != 0 and not u.IsWindowVisible(menu))
        if pv:
            u.SetForegroundWindow(pv); time.sleep(0.15)
            b.tap(0x1B); time.sleep(0.45)
    # 预览后重新打开面板，测试点击菜单外部关闭
    b.focus_target(); b.target_clear()
    panel = open_panel()
    menu = open_row_menu(panel, 0)
    check("外部点击测试前行右键菜单打开", menu != 0)
    if menu:
        # 面板左侧空白（菜单在右侧）点击应只关闭菜单，不触发粘贴
        b.click(panel, px(36.0, dpi_scale(panel)), px(140.0, dpi_scale(panel)))
        time.sleep(0.35)
        check("点击菜单外部关闭菜单且不穿透到面板",
              not u.IsWindowVisible(menu) and u.IsWindowVisible(panel) and b.target_text() == "",
              f"target={b.target_text()!r}")

    # 5. 敏感条目：多出「显示/隐藏敏感内容」一项（6 项 + 1 分隔线 = 225 逻辑像素）
    panel = open_panel()
    idx_phone = 2
    menu = open_row_menu(panel, idx_phone)
    check("敏感条目右键打开菜单", menu != 0)
    if menu:
        sc = dpi_scale(menu)
        mw_s, mh_s = win_size(menu)
        check("敏感条目菜单多 1 项（268 逻辑像素）且高于普通菜单",
              abs(mh_s - menu_expected_h(7, 2, sc)) <= 3 and mh_s > mh_norm,
              f"size={mw_s}x{mh_s} normal_h={mh_norm}")
        b.shot(menu, "v07_menu_02_row_sensitive_light")
        # ↓↓↓ 选中第 4 项「显示敏感内容」并 Enter
        for _ in range(3):
            b.tap(0x28); time.sleep(0.07)
        b.tap(0x0D)
        time.sleep(0.4)
        check("键盘触发「显示敏感内容」后菜单关闭且条目保留",
              not u.IsWindowVisible(menu) and any(e.get("text") == "13800138000" for e in read_hist()))
        b.shot(panel, "v07_menu_03_panel_revealed_light")

    # 6. End + Enter 触发最后一项「删除」（危险项）
    n_before = len(read_hist())
    menu = open_row_menu(panel, idx_phone)
    if menu:
        b.tap(0x23); time.sleep(0.08)  # End
        b.tap(0x0D)
        time.sleep(0.5)
        h = read_hist()
        check("End + Enter 触发危险项「删除」",
              not u.IsWindowVisible(menu) and len(h) == n_before - 1
              and all(e.get("text") != "13800138000" for e in h),
              f"before={n_before} after={len(h)}")

    # 7. 托盘菜单（浅色）：6 项 + 3 分隔线 = 243 逻辑像素
    # 先把面板隐藏，确保托盘「打开轻贴」效果可验证
    if u.IsWindowVisible(panel):
        b.tap(0x1B); time.sleep(0.4)
    main_hwnd = panel
    menu = open_tray_menu(main_hwnd)
    check("托盘右键打开自绘 QingTieMenu", menu != 0)
    if menu:
        sc = dpi_scale(menu)
        tw, th = win_size(menu)
        check("托盘菜单尺寸符合 7 项 + 3 分隔线（277 逻辑像素）",
              abs(th - menu_expected_h(7, 3, sc)) <= 3,
              f"size={tw}x{th} sc={sc}")
        b.shot(menu, "v07_menu_04_tray_light")
        close_menu_with_esc()
        check("Esc 关闭托盘菜单", not u.IsWindowVisible(menu))

    # 8. 托盘菜单 Enter 触发「打开轻贴」
    menu = open_tray_menu(main_hwnd)
    if menu:
        b.tap(0x0D)
        time.sleep(0.65)
        check("托盘 Enter 触发「打开轻贴」呼出面板",
              u.IsWindowVisible(panel) != 0 and not u.IsWindowVisible(menu))
        b.tap(0x1B); time.sleep(0.4)

    # 9. 深色模式：菜单背景/首项高亮随主题切换
    kill()
    launch("dark")
    b.focus_target()
    panel = open_panel()
    check("深色模式面板打开", panel != 0 and u.IsWindowVisible(panel) != 0)
    menu = open_row_menu(panel, 0)
    check("深色模式行右键菜单打开", menu != 0)
    if menu:
        sc = dpi_scale(menu)
        dw, dh = win_size(menu)
        img = grab_client(menu)
        bg = img.getpixel((dw // 2, dh - 6))
        sel = img.getpixel((dw - px(8.0, sc), px(item_center_y(0, 3), sc)))
        check("深色菜单背景为深色主题（像素亮度 < 60）",
              bg[0] < 60 and bg[1] < 60 and bg[2] < 60, f"bg={bg}")
        check("深色菜单首项高亮为主色蓝", sel[2] > 180 and sel[0] < 80, f"pixel={sel}")
        b.shot(menu, "v07_menu_05_row_dark")
        close_menu_with_esc()
        if u.IsWindowVisible(panel):
            b.tap(0x1B); time.sleep(0.35)
    menu = open_tray_menu(panel)
    check("深色模式托盘菜单打开", menu != 0)
    if menu:
        b.shot(menu, "v07_menu_06_tray_dark")
        close_menu_with_esc()

    # 10. 静态核对：文案/快捷键一一对应，原生菜单 API 已移除
    root = os.path.abspath(os.path.join(HERE, "..", ".."))
    main_src = open(os.path.join(root, "src", "main.rs"), encoding="utf-8").read()
    menu_src = open(os.path.join(root, "src", "menu.rs"), encoding="utf-8").read()
    expected = ["置顶", "Ctrl+P", "预览 / 编辑…", "Ctrl+E", "仅复制", "Ctrl+Enter",
                "显示敏感内容", "Ctrl+R", "加入粘贴队列", "Ctrl+Q", "卡片密度：",
                "Ctrl+Shift+D", "删除", "Ctrl+D",
                "打开轻贴", "暂停监听", "清空历史…", "设置…", "关于轻贴", "退出"]
    missing = [s for s in expected if s not in main_src]
    check("行菜单/托盘文案与快捷键列在源码中逐项对应", not missing, f"missing={missing}")
    native = [s for s in ["TrackPopupMenu", "CreatePopupMenu", "AppendMenuW", "MF_STRING"] if s in main_src]
    check("原生 Win32 菜单 API 已从 main.rs 移除", not native, f"found={native}")
    check("menu.rs 实现键盘与点击外部关闭", "WM_KEYDOWN" in menu_src and "dismiss(app)" in menu_src)

    kill()
    print(f"\n合计 {len(b.PASS)} PASS / {len(b.FAIL)} FAIL")
    return 0 if not b.FAIL else 1


if __name__ == "__main__":
    sys.exit(main())