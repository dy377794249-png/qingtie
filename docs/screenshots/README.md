# 参考截图（v0.5.0 实拍 + v0.6.0 改版后）

供接手人未构建前了解当前界面状态。拍摄环境 Windows 11 x64、200% 缩放（2880×1800）。

| 文件 | 内容 |
| --- | --- |
| `panel-light.png` | 浅色面板整体：搜索框、分类分段、类型图标列、状态胶囊、footer |
| `panel-light-hover.png` | 悬停第二行，右端出现置顶/预览/仅复制/删除四个按钮 |
| `panel-dark-hover.png` | 深色面板悬停态，用于对比度核对 |
| `settings-current.png` | v0.5.0 设置窗口：单页平铺、无分组标题、固定 500×712（ROADMAP 第 1、2 项的改版对象） |
| `settings-v06-scroll.png` | v0.6.0 #2 后：窗口缩到 500×360 滚到底，右侧自绘滚动条、底部「完成」操作条固定，最后一张卡片无截断 |
| `settings-v06-small-workarea.png` | v0.6.0 #2 后：模拟 1366×768@125% 工作区（`QINGTIE_FORCE_WORK_AREA=1092x582`），窗口高度收敛到 566，出现滚动区 |

截图整体偏暖是拍摄机器的系统色彩设置所致，对比度判定以 `src/ui.rs` 的 `Theme` 令牌 hex 为准。