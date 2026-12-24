# Proposal

## Why

M2 工作台阶段通过后，把常用和全部配置接入 M1 的真实配置核心，落实枚举、作用域、自动部署和恢复的产品规则。

## What Changes

- 补齐 150 条前端中文标题并核实两项待审字段。实现多作用域、复杂规则引导、自动部署及备份交互、关于与快捷键。
- 每阶段交付可复现的成功与异常验证及脱敏证据，前置阶段通过后进入实现。
- 依据 `docs/design/index.html` v1.3 与 `docs/design/design-system.md`，保持轻量桌面工具定位。

## Capabilities

### New Capabilities

- `guided-settings` — 配置编辑与业务引导。

### Modified Capabilities

无。当前主规范目录为空。

## Impact

版本化字段元数据、设置编辑器、任务状态和关于页。依赖 M1 事务与备份恢复，M2 共用控件。M4 管理资源，M5 提供目标前端真实能力与生效证据。

前置变更为 `m2-build-desktop-shell`。规划文件齐备不代表实现或验证完成。
