# Tasks

## 1. 正式工程

- [x] 1.1 建立根 Cargo workspace、应用包与无界面核心包，执行 `cargo metadata --no-deps --format-version 1` 核对成员、目标和依赖方向。
- [x] 1.2 固定 Rust 工具链、Slint 版本与所需特性，提交锁文件并用 `cargo build --workspace --locked` 复现。记录 N06 的依赖来源及待核对分发许可。
- [x] 1.3 在贡献指南写明三平台构建前置、启动和检查命令，在干净检出按说明完成一次本地构建，确认不需要个人配置。

## 2. 启动与错误处理

- [x] 2.1 接入最小正式窗口和无目标状态，测试缺少前端、目录不可访问时禁止写入、安装及部署，退出后合成输入法目录摘要不变。
- [x] 2.2 建立初始化失败反馈和退出流程，注入窗口创建失败并检查非零结果、脱敏错误及无残留进程。
- [x] 2.3 将核心测试与桌面启动分开，验证无显示器环境仍可执行核心测试，并在架构文档记录应用与核心边界。

## 3. 自动检查

- [x] 3.1 添加 Windows、macOS、Linux 原生构建检查，以各平台构建记录及锁文件无漂移为准，保留每个平台需要的原生依赖说明。
- [x] 3.2 配置格式、Clippy、单元测试及文档一致性检查。用隔离失败样例确认错误使检查失败，恢复后在干净检出重跑。

## 4. 阶段验证

- [x] 4.1 运行 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked -- -D warnings`、`cargo test --workspace --locked` 和 `python3 docs/validation/check-docs.py`，确认全部通过。
- [x] 4.2 核对三平台构建结果，至少在一个真实桌面完成 release 启动、无目标、错误反馈、退出和重启，记录 A10/R03 的初始体积、启动与空闲占用及测量条件。
- [x] 4.3 在 `docs/validation/m0.md` 记录工具链、版本、命令、预期与实际结果、失败重测及未测平台操作。macOS 本地检查已交接 M1。原生交互矩阵由 M2/M5 补齐。

> 三平台对同一提交 `a71b501` 通过锁定构建和锁文件复核。4.2 的真实桌面证据和性能基线取自 M0 的 macOS Release 实测。 [验收记录](../../../docs/validation/m0.md) · [GitHub Actions](https://github.com/antFaiz5z/rime-gui/actions/runs/51893978870)
