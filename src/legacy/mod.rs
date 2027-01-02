//! 0.11 Rust 极简 UI（源自 tag v0.11.1 / 421a2a5）。
//!
//! 与 0.12 苹果风 UI 共用同一份 `App` 状态、`Config` 与剪贴板/存储后端，
//! 仅窗口绘制、命中几何与交互风格不同。两套 UI 由 `Config::ui_style` 选择，
//! 默认 0.12 苹果风；本模块在 `ui_style == 1` 时使用。

pub mod menu;
pub mod preview;
pub mod rulesdlg;
pub mod settings;
pub mod ui;
