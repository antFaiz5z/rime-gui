# Proposal

## Why

方案、词典和扩展安装需要与 M3 设置编辑形成真实闭环。共享文件、个人学习数据和配方脚本需要清晰的归属、预览与失败恢复。

## What Changes

- 提供方案安装、启停、排序和安全移除。
- 区分静态词典、短语、用户词典和模型，提供对应导入导出与合并流程。
- 以目标模块能力决定插件资源安装和启用操作。
- 集成 Rust 库 `rime-plum` 解析 Plum 配方、依赖并准备安装文件。松烟墨负责变更预览、文件归属及恢复。

## Capabilities

### New Capabilities

- `resource-management` — 输入方案、词典及扩展的安装、数据交换和安全移除。

### Modified Capabilities

无。

## Impact

依赖 M3 阶段验证通过，复用 M1 事务和 worker、M2 组件。涉及三类资源页面、配方适配与安装清单。依据 `docs/resource-management.md` 与 `docs/software-architecture.md`。关联 TODO C05、R02，验收 A05、A07、A08、A11、A12、A16–A19。由 M4 锁定并验证 `rime-plum` 版本。用户可直接从界面安装受支持的配方资源，无需准备外部 `rime-cli` 或 Plum 安装脚本。最终资源支持清单由 M6 发布门槛确认。
