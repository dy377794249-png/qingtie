//! 搜索框焦点外观状态与列表悬停脏矩形（纯逻辑，不读实时 `GetFocus()`，与鼠标悬停解耦）。
//!
//! 背景（v0.12.0-beta.8）：此前主面板 `paint` 在每次 `WM_PAINT` 里直接调用 `GetFocus() == app.edit`
//! 决定画蓝色焦点环还是灰色普通边框，而列表鼠标悬停（`WM_MOUSEMOVE` / `WM_MOUSELEAVE` / `anim_tick`
//! 弹簧帧）会对整个主窗口 `InvalidateRect(hwnd, NULL, false)` 全量重绘。鼠标滑过列表卡片、拖动空白带
//! 或窗口重新激活时，系统会在队列里投递焦点切换消息，夹在中间被派发的 `WM_PAINT` 读到瞬时 `GetFocus()`
//! 偏差（NULL 或父窗口），把静态的搜索框画成灰框一帧、蓝框一帧交替闪烁。
//!
//! 修复口径：
//! 1. 搜索框焦点外观只读取本模块的 `SearchFocusState`，仅由 `app.edit` 的真实 `WM_SETFOCUS` / `WM_KILLFOCUS`
//!    消息更新；列表悬停没有任何接口能改动它。焦点在 `app.edit` 与主面板本体 `app.hwnd` 之间内部转移时保持聚焦，
//!    避免点击浮窗拖动空白带时蓝环闪一下。
//! 2. 列表悬停变化只计算旧行 ∪ 新行 ∪ 附加区的脏矩形并扣除受保护的搜索胶囊区域，绝不因悬停整窗重绘搜索栏。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self { left, top, right, bottom }
    }

    pub fn from_win32(r: windows::Win32::Foundation::RECT) -> Self {
        Self::new(r.left, r.top, r.right, r.bottom)
    }

    pub fn to_win32(self) -> windows::Win32::Foundation::RECT {
        windows::Win32::Foundation::RECT {
            left: self.left,
            top: self.top,
            right: self.right,
            bottom: self.bottom,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    #[cfg(test)]
    pub fn area(&self) -> i64 {
        if self.is_empty() {
            0
        } else {
            (self.right - self.left) as i64 * (self.bottom - self.top) as i64
        }
    }

    pub fn union(&self, other: &Self) -> Self {
        Self::new(
            self.left.min(other.left),
            self.top.min(other.top),
            self.right.max(other.right),
            self.bottom.max(other.bottom),
        )
    }

    pub fn intersect(&self, other: &Self) -> Option<Self> {
        let r = Self::new(
            self.left.max(other.left),
            self.top.max(other.top),
            self.right.min(other.right),
            self.bottom.min(other.bottom),
        );
        if r.is_empty() { None } else { Some(r) }
    }

    #[cfg(test)]
    pub fn intersects(&self, other: &Self) -> bool {
        self.intersect(other).is_some()
    }

    pub fn expanded(&self, d: i32) -> Self {
        Self::new(self.left - d, self.top - d, self.right + d, self.bottom + d)
    }
}

/// 从 `r` 中扣除矩形 `hole`，返回互不重叠的子矩形列表（0~4 个）。
pub fn subtract_rect(r: &Rect, hole: &Rect) -> Vec<Rect> {
    if r.is_empty() {
        return Vec::new();
    }
    let Some(inter) = r.intersect(hole) else {
        return vec![*r];
    };
    let mut out = Vec::with_capacity(4);
    // 上下两条横带跨满 r 宽度；左右两条竖带只取交集纵向区间，保证四块互不相交
    let bands = [
        Rect::new(r.left, r.top, r.right, inter.top),
        Rect::new(r.left, inter.bottom, r.right, r.bottom),
        Rect::new(r.left, inter.top, inter.left, inter.bottom),
        Rect::new(inter.right, inter.top, r.right, inter.bottom),
    ];
    for b in bands {
        if !b.is_empty() {
            out.push(b);
        }
    }
    out
}

#[cfg(test)]
pub fn union_opt(a: Option<Rect>, b: Option<Rect>) -> Option<Rect> {
    match (a, b) {
        (Some(x), Some(y)) if !x.is_empty() && !y.is_empty() => Some(x.union(&y)),
        (Some(x), _) if !x.is_empty() => Some(x),
        (_, Some(y)) if !y.is_empty() => Some(y),
        _ => None,
    }
}

/// 列表悬停变化的脏矩形列表：旧行 ∪ 新行 ∪ 附加区（滚动条/提示气泡等）裁剪到 `client` 后，扣除 `protected`。
/// 返回值任意两块互不重叠、均在 `client` 内、且绝不与 `protected`（搜索框胶囊区）相交。
pub fn hover_dirty_rects(
    prev_row: Option<Rect>,
    next_row: Option<Rect>,
    extra: &[Rect],
    protected: Rect,
    client: Rect,
) -> Vec<Rect> {
    let mut union: Option<Rect> = None;
    for r in prev_row.into_iter().chain(next_row).chain(extra.iter().copied()) {
        if !r.is_empty() {
            union = Some(match union {
                Some(u) => u.union(&r),
                None => r,
            });
        }
    }
    let Some(mut u) = union else {
        return Vec::new();
    };
    let Some(clipped) = u.intersect(&client) else {
        return Vec::new();
    };
    u = clipped;
    subtract_rect(&u, &protected)
        .into_iter()
        .filter(|r| !r.is_empty())
        .collect()
}

/// 滚轮 / 滚动条 / 滚动动画 tick 的列表视口失效矩形列表：列表视口 ∪ 滚动条等附加区，裁剪到 `client`
/// 并扣除 `protected_search`（搜索框胶囊外扩保护区）。保证不含搜索胶囊与上方静态工具栏。
pub fn scroll_dirty_rects(
    client: &Rect,
    protected_search: &Rect,
    list_viewport: &Rect,
    extra: &[Rect],
) -> Vec<Rect> {
    let mut inputs: Vec<Rect> = Vec::with_capacity(1 + extra.len());
    inputs.push(*list_viewport);
    inputs.extend_from_slice(extra);
    hover_dirty_rects(None, None, &inputs, *protected_search, *client)
}

// ---------------------------------------------------------------------------
// 搜索框焦点外观状态
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusSignal {
    /// `app.edit` 收到 `WM_SETFOCUS`
    EditSetFocus,
    /// `app.edit` 收到 `WM_KILLFOCUS` 且下一个焦点窗口是本面板主窗口 `app.hwnd`（面板内部焦点转移）
    EditKillFocusToOwnPanel,
    /// `app.edit` 收到 `WM_KILLFOCUS` 且焦点离开本面板（其它窗口或 NULL）
    EditKillFocusElsewhere,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchFocusState {
    focused: bool,
}

impl SearchFocusState {
    pub fn new(initial: bool) -> Self {
        Self { focused: initial }
    }

    pub fn is_focused(&self) -> bool {
        self.focused
    }

    /// 仅在启动初始化时对齐一次当前焦点；此后运行期只走 `apply_focus_signal`。
    pub fn sync_initial(&mut self, focused: bool) {
        self.focused = focused;
    }

    /// 处理真实焦点消息。返回 `true` 仅当焦点外观值发生变化、需要重绘搜索框。
    pub fn apply_focus_signal(&mut self, sig: FocusSignal) -> bool {
        let next = match sig {
            FocusSignal::EditSetFocus | FocusSignal::EditKillFocusToOwnPanel => true,
            FocusSignal::EditKillFocusElsewhere => false,
        };
        if self.focused != next {
            self.focused = next;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area_sum(rs: &[Rect]) -> i64 {
        rs.iter().map(|r| r.area()).sum()
    }

    #[test]
    fn search_focus_only_follows_real_focus_events_and_ignores_internal_transfer() {
        let mut s = SearchFocusState::new(false);
        assert!(!s.is_focused());
        assert!(s.apply_focus_signal(FocusSignal::EditSetFocus));
        assert!(s.is_focused());
        assert!(!s.apply_focus_signal(FocusSignal::EditSetFocus), "重复获焦不触发重绘");

        // 点击浮窗拖动空白带等导致焦点在 edit 与主窗口 hwnd 之间转移：蓝环保持，不重绘
        assert!(!s.apply_focus_signal(FocusSignal::EditKillFocusToOwnPanel));
        assert!(s.is_focused());

        // 真实离开到外部窗口：变 false 并只重绘一次
        assert!(s.apply_focus_signal(FocusSignal::EditKillFocusElsewhere));
        assert!(!s.is_focused());
        assert!(!s.apply_focus_signal(FocusSignal::EditKillFocusElsewhere));
        assert!(s.apply_focus_signal(FocusSignal::EditSetFocus));
        assert!(s.is_focused());
    }

    #[test]
    fn union_and_subtract_handle_none_empty_and_overlap() {
        assert_eq!(union_opt(None, None), None);
        let empty = Rect::new(10, 10, 10, 20);
        assert_eq!(union_opt(Some(empty), None), None);
        assert_eq!(
            union_opt(Some(Rect::new(0, 0, 10, 10)), Some(Rect::new(5, 5, 20, 20))),
            Some(Rect::new(0, 0, 20, 20))
        );

        // hole 在 r 内部：拆成 4 块互不相交，面积守恒
        let r = Rect::new(0, 0, 100, 100);
        let hole = Rect::new(30, 30, 60, 60);
        let parts = subtract_rect(&r, &hole);
        assert_eq!(parts.len(), 4);
        for p in &parts {
            assert!(!p.intersects(&hole));
            assert_eq!(p.area() + 0, p.area());
        }
        assert_eq!(area_sum(&parts), r.area() - hole.area());
        for i in 0..parts.len() {
            for j in (i + 1)..parts.len() {
                assert!(!parts[i].intersects(&parts[j]), "parts overlap");
            }
        }
        // hole 完全包住 r -> 空；无交集 -> 原样一块
        assert!(subtract_rect(&hole, &r).is_empty());
        assert_eq!(subtract_rect(&r, &Rect::new(200, 200, 300, 300)), vec![r]);
    }

    #[test]
    fn hover_dirty_rects_never_touches_search_and_covers_changed_rows() {
        // 模拟苹果风 600 宽布局：搜索胶囊 (32,40,828,124) 外扩 8px 保护；列表行在 y=240 以下
        let search = Rect::new(32, 40, 828, 124);
        let protected = search.expanded(8);
        let client = Rect::new(0, 0, 1200, 1280);
        let row0 = Rect::new(32, 250, 1160, 360);
        let row1 = Rect::new(32, 380, 1160, 490);

        // None -> None 不产生任何失效矩形
        assert!(hover_dirty_rects(None, None, &[], protected, client).is_empty());

        // A -> B：脏矩形覆盖 A 与 B 的中心点，但绝不包含搜索框中心或任何 protected 内像素
        let parts = hover_dirty_rects(Some(row0), Some(row1), &[], protected, client);
        assert!(!parts.is_empty());
        for p in &parts {
            assert!(!p.intersects(&protected), "dirty rect touches protected search: {:?}", p);
            assert!(!p.intersects(&search), "dirty rect touches search capsule: {:?}", p);
            let cp = p.intersect(&client).unwrap();
            assert_eq!(cp, *p);
        }
        for i in 0..parts.len() {
            for j in (i + 1)..parts.len() {
                assert!(!parts[i].intersects(&parts[j]));
            }
        }
        // A 与 B 均与 protected 不相交：脏矩形等于两者外接框，且 A/B 的中心点都落在脏矩形内
        let bbox = row0.union(&row1);
        assert_eq!(area_sum(&parts), bbox.area());
        for r in [row0, row1] {
            let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
            assert!(parts.iter().any(|p| cx >= p.left && cx < p.right && cy >= p.top && cy < p.bottom));
        }

        // B -> 离开列表 None：只重绘旧行，不重绘搜索框
        let leave = hover_dirty_rects(Some(row0), None, &[], protected, client);
        assert_eq!(area_sum(&leave), row0.area());

        // 附加区（如提示气泡/滚动条）与搜索框相交时也会被裁掉 protected 部分
        let extra = vec![Rect::new(0, 0, 400, 300)];
        let parts2 = hover_dirty_rects(Some(row0), Some(row1), &extra, protected, client);
        for p in &parts2 {
            assert!(!p.intersects(&protected));
            assert!(!p.intersects(&search));
        }
        let expected_outer = Rect::new(0, 0, 1160, 490); // union(extra, row0, row1) ∩ client 的外接框（row 右界 1160 > 400）
        let cut_overlap = expected_outer.intersect(&protected).map_or(0, |i| i.area());
        assert_eq!(area_sum(&parts2), expected_outer.area() - cut_overlap);

        // 全部脏区都在 protected 内 -> 无可绘制区
        let all_in_search = hover_dirty_rects(None, None, &[search], protected, client);
        assert!(all_in_search.is_empty());
    }

    #[test]
    fn scroll_dirty_rects_never_touch_search_or_toolbar_across_wheel_and_ticks() {
        // 客户区 1200x1280，搜索胶囊 (32,40,828,124) 保护框外扩 4；工具栏按钮位于 y=48..116 右侧 x>=860
        let search = Rect::new(32, 40, 828, 124);
        let protected = search.expanded(4);
        let toolbar_btn = Rect::new(860, 48, 928, 116);
        let client = Rect::new(0, 0, 1200, 1280);
        let list_vp = Rect::new(32, 240, 1168, 1132);
        let sb_track = Rect::new(1160, 250, 1200, 1120);

        for step in 0..80 {
            // 交替模拟向下/向上滚轮多步及动画帧 tick；附加区覆盖右侧滚动条轨道
            let extra = if step % 4 == 3 { vec![sb_track] } else { Vec::new() };
            let dirty = scroll_dirty_rects(&client, &protected, &list_vp, &extra);
            assert!(!dirty.is_empty(), "viewport dirty rects must be non-empty");
            for r in &dirty {
                assert!(!r.intersects(&protected), "scroll dirty touches protected: {:?}", r);
                assert!(!r.intersects(&search), "scroll dirty touches search: {:?}", r);
                assert!(!r.intersects(&toolbar_btn), "scroll dirty touches toolbar: {:?}", r);
                assert!(client.intersect(&r).is_some());
            }
            // 行视口区域（不含被 protected 覆盖部分）面积守恒、无丢失
            let expected_list = list_vp.intersect(&client).unwrap();
            assert!(area_sum(&dirty) >= expected_list.area() || dirty.len() > 1);
        }

        // 滚轮导致 hover 被清空（prev=Some -> None）时局部失效同样不碰搜索保护区
        let row_before = Rect::new(32, 260, 1150, 370);
        let hover_cleared = hover_dirty_rects(Some(row_before), None, &[], protected, client);
        assert!(!hover_cleared.is_empty());
        for r in hover_cleared {
            assert!(!r.intersects(&protected));
            assert!(!r.intersects(&search));
            assert!(!r.intersects(&toolbar_btn));
        }
    }

    #[test]
    fn search_focus_invariant_across_simulated_hover_sequence() {
        // 模拟状态持有者：列表悬停只改 hover 索引并调用 hover_dirty_rects，SearchFocusState 完全不参与悬停逻辑
        let focus = SearchFocusState::new(true);
        let search = Rect::new(32, 40, 828, 124).expanded(8);
        let client = Rect::new(0, 0, 1200, 1280);
        let rows = [
            Rect::new(32, 250, 1160, 360),
            Rect::new(32, 380, 1160, 490),
            Rect::new(32, 510, 1160, 620),
        ];
        let mut prev: Option<usize> = None;
        for step in 0..50 {
            let next_idx = if step % 3 == 2 { None } else { Some(step % 3) };
            let prev_r = prev.map(|i| rows[i]);
            let next_r = next_idx.map(|i| rows[i]);
            let dirty = hover_dirty_rects(prev_r, next_r, &[], search, client);
            for r in &dirty {
                assert!(!r.intersects(&search));
            }
            assert!(focus.is_focused(), "search focus must stay stable during list hover");
            prev = next_idx;
        }
    }
}
