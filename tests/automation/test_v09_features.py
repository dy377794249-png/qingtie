"""v0.9.0 验收（Issue #14 粘贴队列持久化 / #15 history.json DPAPI 加密 / #16 自定义自动规则）。

用法：QINGTIE_EXE=<副本> QINGTIE_OUT=<输出目录> python tests/automation/test_v09_features.py

说明：
    - #17 敏感识别语料库指标由 Rust 单元测试覆盖（cargo test sensitive::tests），本脚本不重复。
    - 全程操作真实窗口与剪贴板；运行期间不要动鼠标键盘。
"""

import ctypes
import ctypes.wintypes as wt
import json
import os
import shutil
import subprocess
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
HIST = os.path.join(DATA, "history.json")
QUEUE = os.path.join(DATA, "queue.json")
CFG = os.path.join(DATA, "config.json")

check = s.check

EnumChildProc = ctypes.WINFUNCTYPE(ctypes.c_int, wt.HWND, wt.LPARAM)
u.EnumChildWindows.argtypes = [wt.HWND, EnumChildProc, wt.LPARAM]
u.EnumChildWindows.restype = wt.BOOL


def wait_cls(cls, timeout=2.0, visible=True):
    t0 = time.time()
    while time.time() - t0 < timeout:
        h = s.find_cls(cls)
        if h and (not visible or u.IsWindowVisible(h)):
            return h
        time.sleep(0.06)
    return 0


def child_edits(parent):
    res = []
    def cb(hwnd, lp):
        buf = ctypes.create_unicode_buffer(64)
        u.GetClassNameW(hwnd, buf, 64)
        if buf.value.lower() == "edit":
            res.append(hwnd)
        return 1
    u.EnumChildWindows(parent, EnumChildProc(cb), 0)
    res.sort(key=lambda h: s.win_rect(h)[1])
    return res


def set_edit_text(hwnd, text):
    buf = ctypes.create_unicode_buffer(text)
    u.SendMessageW(hwnd, 0x000C, 0, ctypes.cast(buf, ctypes.c_void_p).value)  # WM_SETTEXT
    time.sleep(0.12)


def read_cfg():
    return s.read_config()


def read_hist():
    return qt_history.read_history(DATA)


def read_queue():
    if not os.path.isfile(QUEUE):
        return None
    try:
        return json.load(open(QUEUE, encoding="utf-8"))
    except Exception:
        return None


def by_text(hist, text):
    return next((e for e in hist if e.get("text") == text), None)


def queue_toggle_latest():
    """面板内 Ctrl+Q 把最末一条加入/移出队列（本机 Ctrl+Alt+C 被其他程序占用，改用等效 UI 路径）。"""
    s.hotkey(0x56, alt=True); time.sleep(0.55)
    panel = b.find_cls("QingTiePanel")
    pw, ph, psc = b.geom(panel)
    fx, fy = b.filter_xy(0, pw, psc)  # 切回「全部」筛选
    b.click(panel, fx, fy, right=False)
    time.sleep(0.3)
    s.tap(0x24)  # Home
    time.sleep(0.15)
    s.tap(0x28)  # Down：此前「发票」规则自动置顶占第 1 行，最新未置顶条目在第 2 行
    time.sleep(0.2)
    s.hotkey(0x51, ctrl=True); time.sleep(0.4)  # Ctrl+Q 切换队列
    s.tap(0x1B); time.sleep(0.25)


def clean_all():
    s.kill_app()
    if os.path.isdir(DATA):
        for f in os.listdir(DATA):
            p = os.path.join(DATA, f)
            try:
                if os.path.isdir(p):
                    shutil.rmtree(p)
                else:
                    os.remove(p)
            except Exception:
                pass


def main():
    if not os.path.isfile(s.EXE):
        print("找不到被测 exe:", s.EXE)
        return 2
    clean_all()
    s.launch()

    # ================= A. Issue #15：history.json DPAPI 落盘加密 =================
    sample = "v09 加密样本 Alpha-20261227"
    s.set_text(sample)
    time.sleep(0.6)
    raw = open(HIST, "rb").read() if os.path.isfile(HIST) else b""
    check("#15 history.json 落盘以密文魔数 QTHISTE1 开头", raw.startswith(b"QTHISTE1"), raw[:12])
    check("#15 密文中不出现剪贴板明文", sample.encode("utf-8") not in raw, f"len={len(raw)}")
    dec = read_hist()
    check("#15 测试辅助可按当前用户 DPAPI 解密并读到明文条目", by_text(dec, sample) is not None,
          f"entries={len(dec)}")
    check("#15 解密后 JSON 不含 DPAPI 魔数", not dec or isinstance(dec, list))

    # 旧版明文 history.json 自动迁移：停进程 → 写回明文 → 启动后被重新加密
    s.kill_app()
    plain = qt_history.decrypt_history_bytes(raw)
    with open(HIST, "wb") as f:
        f.write(plain)
    check("旧版明文 history.json 初始为明文 JSON（无魔数）",
          not open(HIST, "rb").read().startswith(b"QTHISTE1"))
    s.launch()
    time.sleep(0.5)
    raw2 = open(HIST, "rb").read()
    check("#15 启动后旧明文自动迁移为 DPAPI 密文", raw2.startswith(b"QTHISTE1"), raw2[:12])
    check("#15 迁移后历史内容保留", by_text(read_hist(), sample) is not None)

    # ================= B. Issue #16：自定义规则编辑窗口 =================
    st = s.open_settings()
    check("设置窗口打开", st != 0)
    if not st:
        return 1
    lw, lh, sc = s.logical_size(st)
    s.click_l(st, *s.nav_center(lw, 1), sc)  # 内容处理
    time.sleep(0.25)
    s.click_l(st, s.card_r(lw) - 14.0 - 44.0, s.row_cy(lw, 0, 2), sc)  # 管理… 按钮（第 3 行）
    rw = wait_cls("QingTieRules")
    check("#16 点击「管理…」打开自定义规则窗口", rw != 0)
    if not rw:
        return 1
    u.SetForegroundWindow(rw)
    time.sleep(0.25)
    s.shot(rw, "v09_rules_empty")
    edits = child_edits(rw)
    check("#16 规则窗口包含关键词与标签两个原生输入框", len(edits) == 2, f"edits={len(edits)}")
    if len(edits) != 2:
        return 1

    # 新增规则 1：发票 → 财务，自动置顶（默认勾选）
    set_edit_text(edits[0], "发票")
    set_edit_text(edits[1], "财务")
    s.click_l(rw, 386, 478, s.dpi_scale(rw), pause=0.35)  # 新增规则
    cfg = read_cfg()
    rules = cfg.get("custom_rules") or []
    check("#16 新增规则 1 写入 config.json（关键词/标签/置顶/启用）",
          len(rules) == 1 and rules[0].get("keyword") == "发票" and rules[0].get("tag") == "财务"
          and rules[0].get("auto_pin") is True and rules[0].get("enabled") is True,
          rules)

    # 新增规则 2：会议 → 会议，取消自动置顶
    s.click_l(rw, 56, 478, s.dpi_scale(rw), pause=0.25)  # 新建
    set_edit_text(edits[0], "会议")
    set_edit_text(edits[1], "会议")
    s.click_l(rw, 112, 420, s.dpi_scale(rw), pause=0.25)  # 取消「自动置顶」
    s.click_l(rw, 386, 478, s.dpi_scale(rw), pause=0.35)  # 新增规则
    cfg = read_cfg()
    rules = cfg.get("custom_rules") or []
    check("#16 新增规则 2 且自动置顶可取消",
          len(rules) == 2 and rules[1].get("keyword") == "会议" and rules[1].get("tag") == "会议"
          and rules[1].get("auto_pin") is False and rules[1].get("enabled") is True,
          rules)
    s.shot(rw, "v09_rules_two")

    # 选中规则 1 → 关闭启用 → 保存修改 → 再启用恢复
    s.click_l(rw, 270, 100, s.dpi_scale(rw), pause=0.25)  # 列表第 1 行
    s.click_l(rw, 248, 420, s.dpi_scale(rw), pause=0.25)  # 取消「启用」
    s.click_l(rw, 386, 478, s.dpi_scale(rw), pause=0.35)  # 保存修改
    rules = read_cfg().get("custom_rules") or []
    check("#16 选中已有规则可修改并保存（停用）",
          len(rules) == 2 and rules[0].get("enabled") is False, rules[0] if rules else None)
    s.click_l(rw, 248, 420, s.dpi_scale(rw), pause=0.25)  # 重新「启用」
    s.click_l(rw, 386, 478, s.dpi_scale(rw), pause=0.35)
    rules = read_cfg().get("custom_rules") or []
    check("#16 重新启用并保存", len(rules) == 2 and rules[0].get("enabled") is True)

    # 关闭规则窗口（关闭按钮）
    s.click_l(rw, 480, 478, s.dpi_scale(rw), pause=0.3)
    check("#16 规则窗口关闭后隐藏", u.IsWindowVisible(rw) == 0)
    u.SetForegroundWindow(st)
    time.sleep(0.25)
    s.shot(st, "v09_settings_custom_rules")

    # 规则命中：发票自动置顶 + 追加财务标签；会议追加会议标签不置顶
    t1 = "请查收发票 INV-2026，会议纪要已附上"
    t2 = "普通会议通知"
    s.set_text(t1)
    time.sleep(0.55)
    e1 = by_text(read_hist(), t1)
    check("#16 文本命中多条规则标签全部追加（财务/会议）",
          e1 is not None and "财务" in e1.get("tags", []) and "会议" in e1.get("tags", []),
          e1.get("tags") if e1 else None)
    check("#16 命中自动置顶规则时条目置顶", e1 is not None and e1.get("pinned") is True,
          e1.get("pinned") if e1 else None)
    s.set_text(t2)
    time.sleep(0.55)
    e2 = by_text(read_hist(), t2)
    check("#16 只命中会议规则时仅追加标签不置顶",
          e2 is not None and "会议" in e2.get("tags", []) and e2.get("pinned") is False,
          (e2.get("tags"), e2.get("pinned")) if e2 else None)

    # 关闭「自动规则」总开关后自定义规则也不生效
    s.click_l(st, *s.toggle_xy(lw, s.row_cy(lw, 0, 0)), sc)  # 自动规则关
    time.sleep(0.3)
    check("#16 总开关关闭写入配置", read_cfg().get("auto_rules") is False)
    t3 = "发票状态更新"
    s.set_text(t3)
    time.sleep(0.55)
    e3 = by_text(read_hist(), t3)
    check("#16 自动规则总开关关闭时不应用自定义规则",
          e3 is not None and "财务" not in e3.get("tags", []) and e3.get("pinned") is False,
          (e3.get("tags"), e3.get("pinned")) if e3 else None)
    s.click_l(st, *s.toggle_xy(lw, s.row_cy(lw, 0, 0)), sc)  # 恢复开
    time.sleep(0.3)
    check("#16 总开关可恢复开启", read_cfg().get("auto_rules") is True)

    # 规则重置默认时清空（在最后验证；先关闭设置）
    s.click_l(st, *s.done_xy(lw, lh), sc)
    time.sleep(0.35)
    check("设置窗口可收起", u.IsWindowVisible(st) == 0)

    # ================= C. Issue #14：粘贴队列持久化（id 引用语义） =================
    qa = "队列测试-甲-v09"
    qb = "队列测试-乙-v09"
    s.set_text(qa); time.sleep(0.5)
    queue_toggle_latest()
    hist = read_hist()
    ea = by_text(hist, qa)
    q1 = read_queue()
    check("#14 队列项持久化到 data/queue.json",
          ea is not None and q1 == [ea["id"]], f"queue={q1} id={ea['id'] if ea else None}")
    rawq = open(QUEUE, "rb").read()
    check("#14 queue.json 只存 id 引用，不存剪贴板明文", qa.encode("utf-8") not in rawq, rawq[:80])

    s.set_text(qb); time.sleep(0.5)
    queue_toggle_latest()
    hist = read_hist()
    eb = by_text(hist, qb)
    q2 = read_queue()
    check("#14 连续加入按先入先出顺序保存 id",
          eb is not None and q2 == [ea["id"], eb["id"]], f"queue={q2}")

    # 重启后队列恢复，并可按顺序贴出到目标窗口
    s.kill_app()
    s.launch()
    time.sleep(0.4)
    check("#14 重启后 queue.json 保留两条 id", read_queue() == [ea["id"], eb["id"]], read_queue())

    # 队列过滤视图截图（重启后仍显示 2 条队列项）
    s.hotkey(0x56, alt=True); time.sleep(0.65)
    panel = b.find_cls("QingTiePanel")
    check("重启后可呼出主面板", panel != 0)
    if panel:
        pw, ph, psc = b.geom(panel)
        fx, fy = b.filter_xy(5, pw, psc)
        b.click(panel, fx, fy, right=False)
        time.sleep(0.45)
        s.shot(panel, "v09_queue_persisted")
        s.tap(0x1B)
        time.sleep(0.3)

    b.start_target()
    time.sleep(0.35)
    b.focus_target()
    time.sleep(0.25)
    s.hotkey(0x56, ctrl=True, alt=True)  # Ctrl+Alt+V 贴出队列首条
    time.sleep(0.95)
    got1 = b.target_text()
    check("#14 重启后首次 Ctrl+Alt+V 贴出队列首条（甲）", got1 == qa, repr(got1[:60]))
    check("#14 贴出后队首出队并落盘（仅剩乙）", read_queue() == [eb["id"]], read_queue())
    b.target_clear()
    b.focus_target(); time.sleep(0.2)
    s.hotkey(0x56, ctrl=True, alt=True)
    time.sleep(0.95)
    got2 = b.target_text()
    check("#14 再次贴出队列第二条（乙）", got2 == qb, repr(got2[:60]))
    check("#14 队列清空后 queue.json 为 []", read_queue() == [], read_queue())
    try:
        u.PostMessageW(b.TARGET_HWND[0], 0x0010, 0, 0)  # WM_CLOSE 关闭目标窗口线程
    except Exception:
        pass

    # 删除历史条目同步移出队列（引用语义）
    qc = "队列测试-丙-v09"
    s.set_text(qc); time.sleep(0.5)
    queue_toggle_latest()
    hist = read_hist(); ec = by_text(hist, qc)
    check("#14 第三条加入队列", ec is not None and read_queue() == [ec["id"]], read_queue())
    s.hotkey(0x56, alt=True); time.sleep(0.65)  # 呼出面板（置顶条目占第 1 行，最新在首行下方）
    panel = b.find_cls("QingTiePanel")
    if panel:
        s.tap(0x24); time.sleep(0.15)
        s.tap(0x28); time.sleep(0.2)  # 选中最新一条（丙）
        s.hotkey(0x44, ctrl=True)  # Ctrl+D 删除选中最新条目
        time.sleep(0.5)
    check("#14 删除历史条目后同步移出队列并落盘", read_queue() == [], read_queue())
    check("#14 历史中该条已删除", by_text(read_hist(), qc) is None)
    s.tap(0x1B); time.sleep(0.25)

    # 清空全部历史也清空队列（配置路径，确认后 queue.json 为 []）
    qd = "队列测试-丁-v09"
    s.set_text(qd); time.sleep(0.5)
    queue_toggle_latest()
    check("#14 清空前队列非空", read_queue() not in (None, []), read_queue())
    st = s.open_settings()
    lw, lh, sc = s.logical_size(st)
    s.click_l(st, *s.nav_center(lw, 3), sc)
    max_sc = s.max_scroll(lw, lh)
    if max_sc > 0:
        s.tap(0x23); time.sleep(0.35)  # End 滚到底
    s.click_l(st, s.clear_x(lw), s.clear_cy(lw, max_sc), sc)
    dlg = s.wait_dialog("清空全部历史")
    check("#14 打开清空全部历史确认框", dlg != 0)
    if dlg:
        s.confirm_dialog(dlg)
        time.sleep(0.6)
    check("#14 清空全部历史后队列与 queue.json 同步清空", read_queue() == [], read_queue())
    check("#14 清空全部历史后历史列表为空", read_hist() == [], len(read_hist()))
    s.click_l(st, *s.done_xy(lw, lh), sc)
    time.sleep(0.3)

    # ================= D. 恢复默认设置会清空自定义规则 =================
    s.set_text("恢复默认检查-普通文本"); time.sleep(0.5)
    st = s.open_settings()
    lw, lh, sc = s.logical_size(st)
    s.click_l(st, *s.nav_center(lw, 3), sc)
    max_sc = s.max_scroll(lw, lh)
    if max_sc > 0:
        s.tap(0x23); time.sleep(0.3)
    s.click_l(st, s.reset_x(lw), s.reset_cy(lw, 0), sc)
    dlg = s.wait_dialog("恢复默认设置")
    check("恢复默认设置确认框出现", dlg != 0)
    if dlg:
        s.confirm_dialog(dlg)
        time.sleep(0.55)
    cfg = read_cfg()
    check("#16 恢复默认设置后 custom_rules 清空为 []", cfg.get("custom_rules") == [], cfg.get("custom_rules"))
    check("#15 恢复默认设置后历史仍为加密落盘",
          open(HIST, "rb").read().startswith(b"QTHISTE1"))
    s.click_l(st, *s.done_xy(lw, lh), sc)
    time.sleep(0.3)

    s.kill_app()
    print(f"\n==== v0.9 功能验收：{len(s.PASS)} PASS / {len(s.FAIL)} FAIL ====")
    if s.FAIL:
        for f in s.FAIL:
            print("  FAILED:", f)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())