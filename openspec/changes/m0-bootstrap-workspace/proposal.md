# Proposal

## Why

仓库已有交互设计和验收条目，尚无可编译的桌面程序。M0 提供三平台可复现的最小启动路径，使后续配置读写和界面工作可以在同一正式工程内验证。

## What Changes

- 建立 Rust Cargo workspace、Slint 桌面入口、无界面核心及自动化检查。
- 定义尚未选定输入法时的安全启动、关闭及错误反馈。首次启动无需安装 Rime。
- 在三平台构建，记录初始开销与依赖来源。此阶段不接入用户配置、安装器或部署命令。

## Capabilities

### New Capabilities

- `desktop-startup`：桌面应用在没有有效管理目标时可安全启动、提示并退出。

### Modified Capabilities

## Impact

首次引入 Rust 与 Slint 构建依赖，影响根清单、应用入口、核心模块、CI 与贡献指南。M0 无前置开发阶段，验收通过后 M1 使用同一工程验证配置事务。
