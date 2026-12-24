# Proposal

## Why

前三平台前端的部署、权限与完成证据不同，M0–M4 需要真实安装环境验证后才能形成兼容性承诺。

## What Changes

- 接入 Squirrel、Weasel、Fcitx5-Rime、IBus-Rime 的发现、版本、路径与部署。
- 以目标绑定的证据判定结果，提供未知状态及手动部署分支。
- 验证三平台中文输入、高 DPI、权限拒绝、并发冲突和恢复。
- 提供系统版本候选与签名权限实验记录，交给 M6 确认发行范围。

## Capabilities

### New Capabilities

- `frontend-integration` — 四种前端的目标发现、能力探测、部署证据与权限处理。

### Modified Capabilities

无。

## Impact

依赖 M4 阶段验证通过，消费 M1 的 adapter 契约、M2 原生输入控件、M3 关于页及部署状态、M4 资源管理。依据 `docs/platform-adapters.md`、`docs/software-architecture.md` 与 `docs/design/about.md`。关联 TODO N01、N04、N05、R01，验收 A01、A08–A10、A14、A15、A18–A20。macOS 分发和 helper 方案需验证，最终发行形式由 M6 确认。