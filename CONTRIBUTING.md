# 参与松烟墨

欢迎反馈输入法兼容性问题、补充设置项说明、改进交互和提交代码。一个 Issue 或 Pull Request 聚焦一个问题，方便复现和验证。

## 反馈问题

请在 GitHub Issues 中说明以下信息。

- 操作系统、松烟墨版本、输入法前端及版本。涉及插件时，附上相关模块及 librime 版本。无法确认的版本写「未知」即可。
- 所选输入方案、设置的写入范围、复现步骤，以及预期和实际结果。说明问题出现在编辑、部署还是部署后的输入阶段。
- 如需配置片段，使用虚构内容构造最小复现。公开前移除用户名、主机名、绝对路径、同步地址、令牌和输入记录。检查截图中的候选词、通知和其他窗口。

请勿上传整个 Rime 用户目录、真实个人词库、备份包或未经检查的日志。涉及敏感信息的问题请勿在公开 Issue 中粘贴原始材料。

## 提交修改

1. Fork 仓库，从默认分支创建主题分支。在[文档索引](docs/README.md)中查阅[产品约束](docs/product-definition.md)、[软件架构](docs/software-architecture.md)和[平台适配](docs/platform-adapters.md)。
2. 使用隔离的测试目录和合成数据。需要随仓库提交的虚构配置样本放在 `tests/fixtures/synthetic/`，不要把个人配置复制进去。
3. 行为发生变化时，按[文档维护约定](docs/README.md#文档维护约定)同步相关规则与验收记录。界面变更对照[交互说明](docs/design/README.md)，可在浏览器中打开本地 `docs/design/index.html` 检查交互。
4. 运行相关测试，在 Pull Request 中写明改动原因、验证步骤、覆盖的平台和未验证的部分。涉及设置项时，说明取值含义、作用域和上游依据。

### 构建与测试

安装 [rustup](https://rustup.rs/) 和 Python 3。在仓库根目录运行 `rustup show`，由 `rust-toolchain.toml` 选择 Rust 1.100.0、rustfmt 和 Clippy。Cargo 使用已锁定的 Slint 1.19.1。

| 系统 | 构建依赖 |
| --- | --- |
| Windows | 使用 MSVC Rust 目标，安装 Visual Studio Build Tools 的「使用 C++ 的桌面开发」工作负载及 Windows SDK。 |
| macOS | 安装 Xcode 或 Command Line Tools，可用 `xcode-select --install` 安装后者。 |
| Linux | 安装 C/C++ 工具链、`pkg-config` 和 X11、Wayland、Fontconfig 开发包。实际运行需要可用的 X11 或 Wayland 桌面会话。 |

Ubuntu 24.04 的依赖安装命令如下。

```sh
sudo apt-get update
sudo apt-get install build-essential pkg-config libx11-xcb-dev libxkbcommon-x11-dev libxcursor-dev libxi-dev libwayland-dev libfontconfig1-dev
```

从项目根目录构建和启动。没有已验证的 Rime 目标时，工作台仍可打开。使用 `--sample` 可在临时目录编辑合成配置并预览补丁。可选的 `--config-dir` 检查目录是否可读。

```sh
cargo build --workspace --locked
cargo run --locked -p rime-gui
cargo run --locked -p rime-gui -- --sample
```

在提交前运行以下检查。Rust 测试无需安装输入法或启动桌面会话。

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
python3 -m unittest discover -s docs/validation -p 'test_*.py'
python3 docs/validation/check-docs.py
```

若修改了报告收录的文档或字段，核对变更后执行 `python3 docs/validation/check-docs.py --write`，再运行一次检查并提交更新后的报告。静态检查只覆盖文档和数据的一致性，真实部署与恢复需要在对应平台单独验证。

## 公开前检查

首次提交前，请核对 Git 作者名和邮箱。希望隐藏个人邮箱时，可在 [GitHub 邮箱设置](https://github.com/settings/emails)中找到自己的 `noreply` 地址，按[提交邮箱说明](https://docs.github.com/en/account-and-profile/how-tos/email-preferences/setting-your-commit-email-address)配置。将下列占位文字换成你愿意公开的署名和地址，`--local` 仅影响当前仓库。

```sh
git config --local user.name "公开署名"
git config --local user.email "GitHub 提供的 noreply 地址"
```

每次提交前查看文件清单和实际内容。`.gitignore` 无法过滤文件内的隐私信息，也无法移除已跟踪的内容。

```sh
git diff --cached --stat
git diff --cached
```

首次推送前，在本机运行 `git log --format=fuller`，核对待公开提交的作者和提交者信息。修改本地配置只影响之后创建的提交。

## 许可

本项目采用 [MIT 许可证](LICENSE)。请确认你有权按此许可提交贡献。引入第三方代码、字体、词典、脚本或模型时，请注明来源、版本和许可证，并保留原有版权声明。
