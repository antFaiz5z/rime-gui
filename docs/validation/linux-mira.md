# 经 Mira 空间组网执行 Linux 验证

2026-12-28 在 Debian 13 amd64 VPS 实测本地会话经 Mira 访问远端。这里只记录开发验证路径，不把无界面服务器当成 Fcitx5/IBus 桌面验收，也不替代 [M6 发行矩阵](m6.md)。

## 连接、权限与执行位置

通过当前会话的 Mira CLI 执行；不要在另一个账号、脱离会话的后台任务或猜测的本机端口里运行。先查询空间，复制实际返回的名称或节点 ID，再限定目标。示例中的路径都应按自己的环境替换：

```sh
M="${MIRASIM_HOME:-$HOME/.mirasim}/bin/mirasim"
"$M" ui-cli spaces list
"$M" ui-cli spaces status --on <VPS节点ID>
"$M" ui-cli spaces run --on <VPS节点ID> \
  --cmd 'pwd; id; uname -sm' --max-seconds 20
```

此次 `spaces run` 在远端以独立普通账号 `mira` 执行，无 SSH 端口转发。远端需保持 Mira 服务在线。`status: ok` 只说明请求送达，命令还要核对 `code: 0` 和实际输出；超时、离线或取消都不能写成构建通过。保持前台调用并等待原调用结果，不因暂未收到输出就重复执行安装或构建。

本轮组网实际获准。Mira 0.0.936 的 `spaces --help` 明确：个人自有电脑的组网受 Personal Plus（最多 10 台）约束，其他空间涉及 Space Plus；这是组网命令的权限，与手机手动切换主机不同。收到 `tier_required`、`forbidden`、`offline` 等拒绝时记录原因为阻塞，不能据此前手机连接成功承诺组网长期免费，也不切换他人身份绕过。

## 源码和会话分别处理

本轮在远端 `~/projects/rime-gui` 创建独立检出，固定到本地基线 `178c04bfaa19ba144b7fa4842b2ca7c8ef2e8c2a`。没有把远端目录挂到本机，也没有替换本机工作区。GitHub 直连拉取在 50 秒内未完成；用 VPS 已有的 loopback HTTP 代理仅给下载命令指定出口后，拉取成功。没有修改 Mira/Cove 的代理或服务配置。

已将这个目录登记为 VPS 的「rime-gui · Linux 验证」工作区，可以从 Mac/手机打开 VPS 空间后访问。文件采用明确的一次性快照传输，后续改动需再次同步，不能据此假定两边自动双向合并。

已提交源码由 Git 固定版本。新增的采样脚本和测试通过 `spaces write --content-file` 传输，写入后比较 SHA-256；其他未提交文档同样按文件传输。只复制本项目文件，不复制 `.git` 凭据、个人词库、应用状态、Codex 登录或完整会话历史。

```sh
"$M" ui-cli spaces write --on <VPS节点ID> \
  --path /home/<账号>/projects/rime-gui/docs/validation/measure-process.py \
  --content-file docs/validation/measure-process.py
"$M" ui-cli spaces run --on <VPS节点ID> \
  --cwd /home/<账号>/projects/rime-gui \
  --cmd 'git rev-parse HEAD; sha256sum Cargo.lock docs/validation/measure-process.py' \
  --max-seconds 20
```

`spaces task` 是另一种方式：在远端启动或续接一条对应的智能体会话，使用远端的模型来源和登录，返回 `sessionKey`、`continued`、`paid` 等信息。它不等于本地原生 Codex 历史自动同步。本轮用 `spaces run/write` 让本地 Codex 驱动 Linux 命令，未额外发起远端模型任务，也未迁移或导出任何登录。需要远端智能体继续开发时，应先核对远端模型可用性与费用，再显式交接源码修订、工作区路径和任务摘要。

## 环境准备与验证命令

本次 VPS 为 Debian 13.8 x86_64、2 个逻辑 CPU、约 3.6 GiB 可见内存。普通账号原先没有 Rust，已在自己的目录安装项目固定 Rust 1.100.0、rustfmt 和 Clippy，使用 `--no-modify-path` 保留原 shell 配置。Mira 0.0.936 服务和 Cove 服务没有被重启或替换。

本轮安装未结束时检查编译器触发了重复初始化，造成 `rust-std` 登记存在而文件缺失；首次构建返回 `E0463`。串行执行 `rustup component remove rust-std --toolchain 1.100.0` 和 `rustup component add rust-std --toolchain 1.100.0` 后，编译运行合成最小程序确认标准库可用，再用 `cargo test --workspace --locked --offline` 复验。初始化、工具链验证和工程构建之间必须等待前一步实际结束；不得用版本字符串单独证明编译器完整。

普通账号不能访问 Docker socket，也没有无交互 sudo。系统构建依赖由原有管理员 SSH 入口一次性补齐；这一步是管理操作，不是组网传输的端口转发。安装 `pkg-config`、`libx11-xcb-dev`、`libxkbcommon-x11-dev`、`libxcursor-dev`、`libxi-dev`、`libwayland-dev`、`libfontconfig1-dev`，不安装或切换输入法框架。`pkg-config` 实际读取 xkbcommon-x11 1.7.0、Fontconfig 2.15.0。

后续使用普通账号经 Mira 执行构建：

```sh
"$M" ui-cli spaces run --on <VPS节点ID> \
  --cwd /home/<账号>/projects/rime-gui --max-seconds 900 \
  --cmd 'export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_BUILD_JOBS=1
export CARGO_INCREMENTAL=0
cargo test --workspace --locked'
```

另运行 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked -- -D warnings`、Python 采样器测试及文档检查，并比较构建前后的 `Cargo.lock` 摘要。依赖下载的代理只传给相关命令，不写进共享仓库；2 核服务器以一个构建任务控制内存峰值，开发构建耗时不纳入桌面性能预算。

上述发行准备快照的远端复验已完成：206 项 Rust 测试、10 项 Python 测试及严格 Clippy 通过，锁文件摘要不变。Clippy 日志以 `Finished dev profile` 结束，耗时 11 分 07 秒，复查时已无 Cargo 进程。结果仅覆盖 `178c04b` 基线及 `fa7f5fc` 准备工作对应的 230 个文件，不覆盖后续 `97dbfaf` 的 IBus 编辑功能，也不构成 Linux 桌面验收。本地验证通过即可继续开发，不等待远程或 GitHub Actions。

## 原生 Linux 隔离会话复验

后续前端会话验证使用 `86c1118` 基线的新独立工作树，另同步本轮测试脚本和源码改动；它与前述 `178c04b` 的 230 文件快照分开记录，旧测试数量和 Clippy 结论不能用于证明新工作树通过。Windows 实机验证暂缓。

本轮使用同一 Debian 13.8 amd64 VPS、普通 `mira` 账号；原生包环境为 Fcitx5 框架 5.1.12、Rime 插件 5.1.10-2，IBus 框架 1.5.32、Rime 插件 1.5.1-3，librime 1.13.1+dfsg1-1。系统包由管理员安装，测试进程保持普通用户权限，不把包已安装写成测试通过。除前述编译依赖外，会话复现依赖可按下列方式安装；`gdbus` 来自 `libglib2.0-bin`，`xvfb-run` 需要 `xauth`，Python 驱动需要 GI 及 IBus typelib：

```sh
apt-get install --no-install-recommends \
  dbus-x11 xvfb xauth libglib2.0-bin python3-gi gir1.2-ibus-1.0 \
  fcitx5 fcitx5-rime ibus ibus-rime librime-bin rime-data-luna-pinyin
```

在新工作树中分别执行，命令也可通过前述 `spaces run` 调用，外层限时应留出脚本清理时间：

```sh
sh docs/validation/run-linux-sessions.sh ibus
sh docs/validation/run-linux-sessions.sh fcitx5
sh docs/validation/run-linux-sessions.sh layout
sh docs/validation/run-linux-sessions.sh native-input
sh docs/validation/run-linux-sessions.sh concurrency
sh docs/validation/run-linux-sessions.sh install-check
```

脚本先在稳定工具环境构建并从 Cargo JSON 选取唯一测试程序，再要求 Linux 普通账号，在一次性 `HOME`、XDG 数据/配置/状态/缓存/运行目录内启动独立 D-Bus 与禁用 TCP 监听的 Xvfb。每次会话限时 300 秒，原生输入另限 25 秒。退出时停止本次守护进程、移除临时目录；日志保存到忽略目录 `work/linux-validation/<场景>`，也可通过 `RIME_GUI_LINUX_EVIDENCE_DIR` 指定证据目录。复用 Cargo/Rust 缓存不代表复用用户输入法配置。原生输入还需 `xdotool`，字体检查使用 `fonts-noto-cjk`。

IBus 驱动调用隔离输入上下文的 `PropertyActivate("deploy", …)`，进入前端菜单同一 handler，不是鼠标点击菜单验收。IBus 1.5.32 默认全局引擎模式下，仅在私有总线上使用 `bus.set_global_engine("rime")`。协议层中文提交与 Slint 原生窗口输入、候选窗和焦点分别记录，前者不能替代后者；Xvfb 也不能替代真实桌面的 Wayland/COSMIC 和高 DPI 验收。实际通过情况及发现修复见 [M5 记录](m5.md#2026-12-28-debian-vps-隔离-x11-复验)。

部署并发场景验证同一目录的独占锁、外部修改阻断、未知结果暂停自动部署、前端实例切换、迟到任务保护和维护期间拒绝旧请求。`install-check` 只读取 Debian APT/dpkg 登记、索引信任、依赖模拟和文件归属，已有包复检会保持“安装前相同”，取消后不再复检，不执行系统安装或卸载。IBus Panel 在 Xvfb 中只能看到托盘窗口，缺少窗口管理器时无法可靠激活属性菜单，因此鼠标点击 `deploy` 仍未验收；现有 `PropertyActivate` 证据明确标为同 handler 自动化。

## 数据和清理

保留独立源码目录以供后续复验，测试输出放在其忽略的 `work/m6-validation` 中。下载的安装脚本和短时合成采样文件在完成后移除；需要保存的日志先归纳脱敏结果，禁止上传原始进程参数或身份令牌。Rust/Cargo 缓存属于后续验证环境，不混入分发包。无界面测试通过后仍不能勾选原生输入、候选窗、X11/Wayland/COSMIC、签名或完整安装生命周期。

最终构建、测试及清理结果见 [M6 本轮检查](m6.md#2026-12-28-准备工作与远程复验)。
