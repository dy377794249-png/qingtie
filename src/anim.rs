//! 轻贴 v0.12 动效引擎：可中断、可反向的弹簧 / 缓动插值。
//!
//! 所有动画值都存在 `UiAnim` 里（按 key 索引），绘制层只读 `anim.get(key)`，
//! 交互层只写 `anim.set(key, target)` / `anim.set_from(key, from, target)`，
//! 定时器统一调用 `anim.step(dt)`。这样：
//! - 每个动画天然可中途反向（目标改了速度不清零，从当前值继续）；
//! - 只有 `any_active()` 为真时才需要跑 60Hz 定时器，静止即停，不空转 CPU；
//! - 系统开启“减少动画”时，`step` 直接把所有值对齐到目标，只保留淡入淡出由绘制层自行处理。

#![allow(dead_code)]

use std::collections::HashMap;

// ---------------------------------------------------------------------------
// 公共动画 key（面板 / 菜单 / 提示）
// ---------------------------------------------------------------------------

/// 浮窗呼出进度 0..1（0 = 完全隐藏，1 = 完全显示；用于淡入 / 侧栏滑入）
pub const K_PANEL: u32 = 1;
/// 浮窗呼出位移（物理像素，呼出时从若干 px 回到 0）
pub const K_PANEL_DY: u32 = 2;
/// 筛选分段滑块位置（以“段索引”为单位，浮点；整数表示对齐）
pub const K_SLIDER: u32 = 3;
/// 选中条顶部（物理像素，相对客户区）
pub const K_SEL_Y: u32 = 4;
/// 选中条高度（物理像素）
pub const K_SEL_H: u32 = 5;
/// 选中条不透明度 0..1
pub const K_SEL_A: u32 = 6;
/// 当前按压强度 0..1（≥1 表示按下，回弹到 0）
pub const K_PRESS: u32 = 7;
/// 底部状态胶囊可见度 0..1
pub const K_STATUS: u32 = 8;
/// 菜单出场进度 0..1
pub const K_MENU: u32 = 9;
/// 工具提示可见度 0..1
pub const K_TIP: u32 = 10;
/// 设置窗口：分组切换内容淡入 0..1
pub const K_SET_CONTENT: u32 = 11;
/// 设置窗口：导航淡蓝选中胶囊位置（组索引浮点）
pub const K_SET_NAV: u32 = 12;
/// 设置窗口：内容滚动位置（物理像素，浮点）
pub const K_SET_SCROLL: u32 = 13;
/// v0.12.0-beta.2：面板水平滑入位移（物理像素，侧边栏从屏幕边缘滑入用）
pub const K_PANEL_DX: u32 = 14;

/// 设置开关滑块位置 key（0 = 关，1 = 开）
pub fn toggle_key(id: u32) -> u32 {
    1000 + id
}

/// 设置分段选中滑块位置 key（以选项索引为单位）
pub fn seg_key(id: u32) -> u32 {
    2000 + id
}

// ---------------------------------------------------------------------------
// Spring
// ---------------------------------------------------------------------------

/// 二阶阻尼弹簧：`stiffness` 越大越快；`damping` 为阻尼比（<1 会回弹）。
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub value: f32,
    pub target: f32,
    pub velocity: f32,
    pub stiffness: f32,
    pub damping: f32,
}

impl Spring {
    pub fn new(value: f32) -> Self {
        Spring::with(value, DEFAULT_STIFFNESS, DEFAULT_DAMPING)
    }

    pub fn with(value: f32, stiffness: f32, damping: f32) -> Self {
        Spring {
            value,
            target: value,
            velocity: 0.0,
            stiffness,
            damping,
        }
    }

    pub fn snap(&mut self, v: f32) {
        self.value = v;
        self.target = v;
        self.velocity = 0.0;
    }

    /// 推进 `dt` 秒；用半隐式欧拉 + 3 个子步保证大步长也稳定。
    pub fn step(&mut self, dt: f32) -> bool {
        let dt = dt.clamp(0.0, 0.05);
        let steps = 3;
        let h = dt / steps as f32;
        for _ in 0..steps {
            let a = -self.stiffness * (self.value - self.target) - 2.0 * self.damping * self.stiffness.sqrt() * self.velocity;
            self.velocity += a * h;
            self.value += self.velocity * h;
        }
        if (self.value - self.target).abs() < EPS && self.velocity.abs() < EPS_V {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        true
    }

    pub fn settled(&self) -> bool {
        (self.value - self.target).abs() < EPS && self.velocity.abs() < EPS_V
    }
}

const DEFAULT_STIFFNESS: f32 = 170.0;
const DEFAULT_DAMPING: f32 = 0.78;
const EPS: f32 = 0.15;
const EPS_V: f32 = 0.5;

/// 弹性稍强（菜单 / 状态胶囊 / 侧栏）：轻微回弹
const BOUNCY_STIFFNESS: f32 = 210.0;
const BOUNCY_DAMPING: f32 = 0.68;
/// 跟手、几乎不回弹（滑块 / 选中条）
const CALM_STIFFNESS: f32 = 260.0;
const CALM_DAMPING: f32 = 0.92;

/// 根据 key 选择默认弹簧手感
pub fn profile_for(key: u32) -> (f32, f32) {
    match key {
        K_SLIDER | K_SEL_Y | K_SEL_H | K_SEL_A | K_SET_NAV => (CALM_STIFFNESS, CALM_DAMPING),
        K_PANEL | K_PANEL_DY | K_MENU | K_STATUS | K_TIP | K_PRESS => (BOUNCY_STIFFNESS, BOUNCY_DAMPING),
        _ => (DEFAULT_STIFFNESS, DEFAULT_DAMPING),
    }
}

// ---------------------------------------------------------------------------
// UiAnim
// ---------------------------------------------------------------------------

pub struct UiAnim {
    springs: HashMap<u32, Spring>,
    /// 系统“减少动画”（辅助功能 / 动画效果关闭）
    pub reduce_motion: bool,
    /// 系统“减少透明”（提高对比度 / 降低透明度）
    pub reduce_transparency: bool,
    pub high_contrast: bool,
}

impl UiAnim {
    pub fn new() -> Self {
        UiAnim {
            springs: HashMap::new(),
            reduce_motion: false,
            reduce_transparency: false,
            high_contrast: false,
        }
    }

    /// 读取动画值；不存在时返回 0。
    pub fn get(&self, key: u32) -> f32 {
        self.springs.get(&key).map(|s| s.value).unwrap_or(0.0)
    }

    /// 读取动画值；不存在时返回默认值。
    pub fn get_or(&self, key: u32, default: f32) -> f32 {
        self.springs.get(&key).map(|s| s.value).unwrap_or(default)
    }

    /// 是否存在该 key（用于区分“从未初始化”）
    pub fn has(&self, key: u32) -> bool {
        self.springs.contains_key(&key)
    }

    /// 设置目标值；首次出现时会以目标值对齐（不播放动画）。
    pub fn set(&mut self, key: u32, target: f32) {
        if let Some(s) = self.springs.get_mut(&key) {
            s.target = target;
            if self.reduce_motion {
                s.snap(target);
            }
        } else {
            let (k, d) = profile_for(key);
            self.springs.insert(key, Spring::with(target, k, d));
        }
    }

    /// 设置目标值，若 key 尚不存在则从 `from` 开始动画。
    pub fn set_from(&mut self, key: u32, from: f32, target: f32) {
        if let Some(s) = self.springs.get_mut(&key) {
            s.target = target;
            if self.reduce_motion {
                s.snap(target);
            }
        } else {
            let (k, d) = profile_for(key);
            let mut s = Spring::with(from, k, d);
            s.target = target;
            if self.reduce_motion {
                s.snap(target);
            }
            self.springs.insert(key, s);
        }
    }

    /// 直接对齐到某个值（不播放动画）。
    pub fn snap(&mut self, key: u32, value: f32) {
        if let Some(s) = self.springs.get_mut(&key) {
            s.snap(value);
        } else {
            let (k, d) = profile_for(key);
            self.springs.insert(key, Spring::with(value, k, d));
        }
    }

    /// 当前是否仍在动画中（任意 key）。
    pub fn any_active(&self) -> bool {
        self.springs.values().any(|s| !s.settled())
    }

    /// 某个 key 是否仍在动画中。
    pub fn active(&self, key: u32) -> bool {
        self.springs.get(&key).map(|s| !s.settled()).unwrap_or(false)
    }

    /// 推进所有弹簧 `dt` 秒，返回是否仍有动画在跑。
    pub fn step(&mut self, dt: f32) -> bool {
        if self.reduce_motion {
            for s in self.springs.values_mut() {
                if !s.settled() {
                    s.snap(s.target);
                }
            }
            return false;
        }
        let mut running = false;
        for s in self.springs.values_mut() {
            if s.step(dt) {
                running = true;
            }
        }
        running
    }

    /// 把所有弹簧直接对齐到目标（例如面板隐藏后重置）。
    pub fn settle_all(&mut self) {
        for s in self.springs.values_mut() {
            s.snap(s.target);
        }
    }

    /// 把所有弹簧重置回 0 并清空（主题切换 / 尺寸变化后重新初始化用）。
    pub fn reset(&mut self) {
        for s in self.springs.values_mut() {
            s.snap(0.0);
        }
    }
}

// ---------------------------------------------------------------------------
// 缓动函数（绘制层可直接用）
// ---------------------------------------------------------------------------

pub fn clamp01(t: f32) -> f32 {
    t.clamp(0.0, 1.0)
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = clamp01(t);
    1.0 - (1.0 - t).powi(3)
}

pub fn ease_in_out(t: f32) -> f32 {
    let t = clamp01(t);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

/// 轻微回弹的缓出（s 越大越弹，建议 1.2 ~ 1.7）
pub fn ease_out_back(t: f32, s: f32) -> f32 {
    let t = clamp01(t);
    let c3 = s + 1.0;
    let p = t - 1.0;
    1.0 + c3 * p * p * p + s * p * p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_and_stops() {
        let mut a = UiAnim::new();
        a.set_from(K_SLIDER, 0.0, 3.0);
        let mut frames = 0;
        while a.step(1.0 / 60.0) {
            frames += 1;
            assert!(frames < 600, "spring did not settle");
        }
        assert!((a.get(K_SLIDER) - 3.0).abs() < 0.01);
        assert!(!a.any_active());
    }

    #[test]
    fn spring_can_reverse_midway() {
        let mut a = UiAnim::new();
        a.set_from(K_SLIDER, 0.0, 4.0);
        for _ in 0..5 {
            a.step(1.0 / 60.0);
        }
        let mid = a.get(K_SLIDER);
        assert!(mid > 0.0 && mid < 4.0);
        a.set(K_SLIDER, 1.0);
        for _ in 0..240 {
            a.step(1.0 / 60.0);
        }
        assert!((a.get(K_SLIDER) - 1.0).abs() < 0.01);
    }

    #[test]
    fn set_without_from_snaps_first_time() {
        let mut a = UiAnim::new();
        a.set(K_PANEL, 1.0);
        assert_eq!(a.get(K_PANEL), 1.0);
        assert!(!a.any_active());
    }

    #[test]
    fn reduce_motion_jumps_to_target() {
        let mut a = UiAnim::new();
        a.reduce_motion = true;
        a.set_from(K_SLIDER, 0.0, 2.0);
        assert_eq!(a.get(K_SLIDER), 2.0);
        assert!(!a.any_active());
    }

    #[test]
    fn ease_out_back_overshoots_slightly() {
        let peak = (0..100)
            .map(|i| ease_out_back(i as f32 / 100.0, 1.4))
            .fold(0.0_f32, f32::max);
        assert!(peak > 1.0 && peak < 1.2, "peak={peak}");
        assert!((ease_out_back(1.0, 1.4) - 1.0).abs() < 1e-5);
    }
}