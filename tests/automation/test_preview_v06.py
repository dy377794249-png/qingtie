"""轻贴预览窗口 v0.6.0 验收（Issue #7：高度自适应、按钮与提示文案统一）。

用法：
    QINGTIE_EXE=... QINGTIE_OUT=... python tests/automation/test_preview_v06.py
环境变量同 test_panel_v05.py；脚本会清空被测 exe 同目录 data/ 下的 history/images/config。
"""

import ctypes, ctypes.wintypes as wt, subprocess, time, os, sys, json, shutil, io

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import test_panel_v05 as b
from PIL import Image

u = b.u
EXE, OUT = b.EXE, b.OUT
REPO = b.REPO
DATA = os.path.join(os.path.dirname(EXE), "data")
HIST = os.path.join(DATA, "history.json")
CFG = os.path.join(DATA, "config.json")
check = b.check

u.FindWindowExW.argtypes = [wt.HWND, wt.HWND, wt.LPCWSTR, wt.LPCWSTR]
u.FindWindowExW.restype = wt.HWND
u.GetDpiForWindow.argtypes = [wt.HWND]
u.GetDpiForWindow.restype = wt.UINT

# 与 src/preview.rs 同步
WIN_W, WIN_H, MIN_H = 740.0, 560.0, 240.0
PAD, CHROME_W = 18.0, 66.0
BTN_W_PASTE, BTN_W_COPY, BTN_W_CLOSE, BTN_H, GAP = 96.0, 66.0, 66.0, 32.0, 10.0
LINE_H, TEXT_PAD_H, MIN_CONTENT_H, MAX_CONTENT_H = 22.0, 16.0, 96.0, 442.0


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


def read_hist():
    from qt_history import read_history_file
    return read_history_file(HIST)


def dpi_scale(hwnd):
    return u.GetDpiForWindow(hwnd) / 96.0


def logical_size(hwnd):
    l, t, r, bt = b.win_rect(hwnd)
    sc = dpi_scale(hwnd)
    return (r - l) / sc, (bt - t) / sc, sc


def open_panel():
    b.hotkey(0x56, alt=True)
    time.sleep(0.75)
    panel = b.find_cls("QingTiePanel")
    if not u.IsWindowVisible(panel):
        b.hotkey(0x56, alt=True)
        time.sleep(0.75)
    return panel


def row_of(substr):
    texts = [e.get("text", "") for e in read_hist()]
    for i, t in enumerate(texts):
        if substr in t:
            return i
    return -1


def row_of_kind(kind):
    texts = read_hist()
    return next((i for i, e in enumerate(texts) if e.get("kind") == kind), -1)


def card_height_v11(entry):
    """v0.11 舒适档卡片高度：图片 88 / 文件 68；文本按 350 逻辑宽估算 1/2/3 行 → 56/74/92。"""
    kind = entry.get("kind", "text")
    if kind == "image":
        return 88.0
    if kind == "file":
        return 68.0
    units_per_line = 43
    lines = 0
    for raw in entry.get("text", "").split("\n"):
        raw = raw.rstrip("\r")
        used = 0
        any_ch = False
        for ch in raw:
            u_ = 1 if ord(ch) < 128 else 2
            if used > 0 and used + u_ > units_per_line:
                lines += 1
                used = 0
            used += u_
            any_ch = True
        if any_ch or raw == "":
            lines += 1
    lines = max(1, min(3, lines))
    return {1: 56.0, 2: 74.0}.get(lines, 92.0)


def open_preview_idx(idx):
    """聚焦目标窗口 → 呼出面板 → 点击第 idx 行的预览按钮 → 返回预览窗句柄"""
    b.focus_target()
    b.target_clear()
    panel = open_panel()
    l, t, r, bt = b.win_rect(panel)
    sc = dpi_scale(panel)
    w = r - l
    if idx < 0 or idx >= 7:
        return 0
    hs = [card_height_v11(e) for e in read_hist()]
    if idx >= len(hs):
        return 0
    cx, cy = b.row_center_h(hs, idx, w, sc)
    b.move(panel, cx, cy)
    ax, ay = b.action_xy_h(hs, idx, 1, w, sc)
    b.click(panel, ax, ay)
    time.sleep(0.85)
    return b.find_cls("QingTiePreview")


def open_preview(substr):
    return open_preview_idx(row_of(substr))


def btn_centers(w, h, sc):
    pad = PAD * sc
    bh = BTN_H * sc
    bottom = h - 14 * sc
    gap = GAP * sc
    right = w - pad
    close_l = right - BTN_W_CLOSE * sc
    copy_l = close_l - gap - BTN_W_COPY * sc
    paste_l = copy_l - gap - BTN_W_PASTE * sc
    y = bottom - bh + bh / 2
    return (paste_l + BTN_W_PASTE * sc / 2, y), (copy_l + BTN_W_COPY * sc / 2, y), (close_l + BTN_W_CLOSE * sc / 2, y)


def set_edit_text(pv, text):
    ed = u.FindWindowExW(pv, 0, "EDIT", None)
    if not ed:
        return False
    buf = ctypes.create_unicode_buffer(text)
    b.u.SendMessageW(ed, 0x000C, 0, ctypes.cast(buf, ctypes.c_void_p).value)  # WM_SETTEXT
    time.sleep(0.15)
    return True


def main():
    if not os.path.isfile(EXE):
        print("找不到被测 exe:", EXE)
        return 2
    kill()
    clear()
    global _PROC
    _PROC = subprocess.Popen([EXE], cwd=os.path.dirname(EXE))
    time.sleep(1.3)

    short = "短文本"
    long_text = "\n".join(f"长文本第 {i:02d} 行：用于验证长文本预览仍保持可滚动的编辑区域。" for i in range(1, 81))
    b.set_text(short); time.sleep(0.4)
    b.set_text(long_text); time.sleep(0.45)
    # 400×500 的图：200% 缩放下原图 1:1 显示对应 250 逻辑像素高 → 内容 250 + 外框 118 = 368
    im = Image.new("RGBA", (400, 500), (0, 0, 0, 0))
    for y in range(0, 500, 4):
        for x in range(0, 400, 4):
            im.putpixel((x, y), (30, 120, 220, 255))
    buf = io.BytesIO(); im.save(buf, "PNG")
    b.set_image_png(buf.getvalue(), 400, 500); time.sleep(0.6)
    f1 = os.path.join(OUT, "p1.txt"); f2 = os.path.join(OUT, "p2.txt")
    open(f1, "w").write("a"); open(f2, "w").write("b")
    b.set_files([f1, f2]); time.sleep(0.6)

    nph, npedit = b.start_target()

    # 1) 短文本：收敛到最小高度
    pv = open_preview(short)
    check("短文本预览窗口打开", pv != 0 and u.IsWindowVisible(pv) != 0)
    lw, lh, sc = logical_size(pv)
    check("短文本预览高度收敛到下限（不再占满 560）",
          abs(lh - MIN_H) <= 2 and abs(lw - WIN_W) <= 2, f"{lw:.0f}x{lh:.0f}")
    b.shot(pv, "v06_preview_01_short")
    b.tap(0x1B); time.sleep(0.4)

    # 2) 长文本：封顶 560
    pv = open_preview("长文本第 01 行")
    lw, lh, sc = logical_size(pv)
    check("长文本预览高度封顶 560（仍可滚动编辑）", pv != 0 and abs(lh - WIN_H) <= 2, f"{lw:.0f}x{lh:.0f}")
    b.shot(pv, "v06_preview_02_long")
    b.tap(0x1B); time.sleep(0.4)

    # 3) 图片：按原图尺寸收敛
    pv = open_preview_idx(row_of_kind("image"))
    lw, lh, sc = logical_size(pv)
    expect_img = 56.0 + 500.0 / sc + 62.0
    check("图片预览高度按原图尺寸收敛（400×500 → 368 逻辑高）",
          pv != 0 and abs(lh - expect_img) <= 3, f"{lw:.0f}x{lh:.0f} expect={expect_img:.0f}")
    b.shot(pv, "v06_preview_03_image")
    b.tap(0x1B); time.sleep(0.4)

    # 4) 文件列表：2 项短内容 → 收敛到下限
    pv = open_preview_idx(row_of_kind("file"))
    lw, lh, sc = logical_size(pv)
    check("文件列表预览高度收敛到下限（2 项）", pv != 0 and abs(lh - MIN_H) <= 2, f"{lw:.0f}x{lh:.0f}")
    b.shot(pv, "v06_preview_04_files")
    b.tap(0x1B); time.sleep(0.4)

    # 5) 「仅复制」路径：编辑后点仅复制 → 写回历史与剪贴板，不粘贴
    pv = open_preview(short)
    set_edit_text(pv, "短文本-已编辑")
    l, t, r, bt = b.win_rect(pv)
    w, h = r - l, bt - t
    sc = dpi_scale(pv)
    paste_c, copy_c, close_c = btn_centers(w, h, sc)
    b.click(pv, *copy_c)
    time.sleep(0.55)
    texts = [e.get("text", "") for e in read_hist()]
    check("「仅复制」路径：写回历史与剪贴板、不粘贴",
          "短文本-已编辑" in texts and b.get_text() == "短文本-已编辑" and b.target_text().strip() == ""
          and u.IsWindowVisible(pv) == 0,
          f"clip={b.get_text()!r} target={b.target_text()!r}")

    # 6) 「复制并粘贴」路径：编辑后点复制并粘贴 → 剪贴板 + 贴回目标 + 写回历史
    pv = open_preview("短文本-已编辑")
    set_edit_text(pv, "短文本-再编辑")
    l, t, r, bt = b.win_rect(pv)
    w, h = r - l, bt - t
    sc = dpi_scale(pv)
    paste_c, copy_c, close_c = btn_centers(w, h, sc)
    b.click(pv, *paste_c)
    time.sleep(1.0)
    texts = [e.get("text", "") for e in read_hist()]
    check("「复制并粘贴」路径：剪贴板、目标编辑区、历史三处一致",
          "短文本-再编辑" in texts and b.get_text() == "短文本-再编辑" and b.target_text().strip() == "短文本-再编辑",
          f"clip={b.get_text()!r} target={b.target_text()!r}")

    # 7) 直接 Esc 关闭不写回
    pv = open_preview("短文本-再编辑")
    set_edit_text(pv, "不应写回")
    b.tap(0x1B); time.sleep(0.45)
    texts = [e.get("text", "") for e in read_hist()]
    check("编辑后直接 Esc 关闭不写回历史（现有行为保持）",
          "不应写回" not in texts and "短文本-再编辑" in texts and b.get_text() == "短文本-再编辑",
          f"n={len(texts)}")

    # 8) 文案/按钮名静态核对：不得再出现旧文案「点『复制』」「粘贴」按钮
    src = open(os.path.join(REPO, "src", "preview.rs"), encoding="utf-8").read()
    ok_txt = ("点「仅复制」或「复制并粘贴」" in src and "点「复制并粘贴」立即贴回原窗口" in src
              and '"复制并粘贴"' in src and '"仅复制"' in src
              and "点「复制」" not in src and "点「粘贴」" not in src)
    check("提示文案与按钮名逐字一致（「仅复制」「复制并粘贴」，无旧「复制」「粘贴」措辞）", ok_txt)

    kill()
    print("\n==== RESULT ====")
    print("PASS", len(b.PASS), "FAIL", len(b.FAIL))
    for f in b.FAIL:
        print("  FAILED:", f)
    print("截图目录:", OUT)
    if b.TARGET_HWND[0]:
        u.PostMessageW(b.TARGET_HWND[0], 0x0010, 0, 0)
    return 1 if b.FAIL else 0


if __name__ == "__main__":
    sys.exit(main())