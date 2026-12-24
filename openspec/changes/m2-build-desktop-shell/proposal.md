# Proposal

## Why

M1 配置核心阶段通过后，将既有 HTML 交互基线落为 Slint 原生工作台。先验证中文输入和窗口缩放，降低后续表单实现返工。

## What Changes

- 五项主导航、历史/备份/设置入口，石墨灰日夜主题和三平台宿主风格。配置树、设置行、检视栏、弹窗及全局部署与测试输入组件。
- 每阶段交付可复现的成功与异常验证及脱敏证据，前置阶段通过后进入实现。
- 依据 `docs/design/index.html` v1.3 与 `docs/design/design-system.md`，保持轻量桌面工具定位。

## Capabilities

### New Capabilities

- `desktop-workbench` — 桌面工作台与通用控件。

### Modified Capabilities

无。当前主规范目录为空。

## Impact

GUI 与视图模型、Slint 依赖和桌面输入事件。Rust 配置事务与资源后端分别复用 M1、M4，四前端实机适配由 M5 完成。

前置变更为 `m1-build-config-core`。规划文件齐备不代表实现或验证完成。
