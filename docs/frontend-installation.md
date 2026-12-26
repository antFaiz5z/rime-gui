# 前端安装管理与启动页

[交互设计稿 v1.8](design/index.html) · [平台适配](platform-adapters.md) · [实施和验收任务](../openspec/changes/manage-frontend-installations/tasks.md)

## 从哪里开始

- 每个本机应用资料档首次启动时展示一次提示，提供「查看启动步骤」和「稍后」。首次显示时持久记录已展示，后续启动直接进入工作台，未完成状态保留，切换目标只更新状态。
- 左侧「启动」Tab 固定在五个业务页上方。用户可按编号查看每步的状态和下一项操作，进入页面或切换目标时复检。步骤标题只显示操作名称，摘要显示还缺什么或准备就绪。顶部目标选择器可直达同一页，并提供「管理安装」，展示当前系统的前端实例、版本、来源、安装位置及可用动作。无已安装实例时也可进入。
- 首次检查、打开引导和刷新均为只读。安装、卸载、保存方案与重新部署分别由用户发起，并复用工作台的确认、历史和测试输入组件。

## 启动页结构

二级目录提供「准备步骤」「组件版本」，默认选中准备步骤并显示四个步骤跳转。组件版本在中央画布按前端与引擎、原生插件、配方与工具、脚本与模型分组，显示当前目标、来源与检测时间，提供重新读取和复制摘要。安装或卸载仍从「管理安装」执行。详见[版本与快捷键说明](design/about.md)。

## 最少需要做什么

| 步骤 | 核对项及完成条件 | 缺失或无法确认时 |
| --- | --- | --- |
| 1. 安装前端 | 当前系统发现相容前端实例，核对包记录、应用及版本。Linux 分别核对输入框架与 Rime 组件。 | 「管理安装」获取官方安装器或使用发行版软件源。交接后显示等待结果，可重新检测。 |
| 2. 准备方案 | 核对选中的用户目录及所需访问权限。至少有一个依赖齐全的相容方案，并出现在已保存的 `schema_list`。分别展示方案资源是否安装、是否启用。 | 优先复用已有方案。无方案时去安装，有文件但未启用时预览并保存启用修改。仅有草稿时显示「待保存」。 |
| 3. 启用输入源 | 当前用户已在系统或输入框架中启用该前端。能够探测当前选中状态时另外展示。 | 打开对应平台的设置或提供手动操作路径。复检能力不足时标明「待确认」，可单独记录用户确认。 |
| 4. 部署并试打 | 分别展示部署请求、编译产物或运行态核对结果、用户试打确认。当前已有可用配置时可直接试打。 | 复用目标部署能力或显示手动步骤，等待编译和运行态证据；切到目标输入源在共用测试框试打，随后由用户明确确认。 |

前两步齐备后，页面显示前端、目录和方案已就绪。系统输入源与部署试打可在进入工作台后按需操作。部署需要已选目标、可访问的用户目录、至少一个保存启用且依赖齐全的方案，以及可用的部署路径。试打时用户切到已启用的输入源。用户可使用已部署的配置继续试打，即使当前草稿还没有保存。独立可选词库、插件、模型和多端同步在进入工作台后按需配置。

每项同时显示状态文字和可用的证据，例如「已安装 · 系统软件包记录」「已启用 · 已保存方案列表」「待确认 · 输入源探测不可用」「用户已确认 · 在测试框中试打」。安装器退出、打开设置或提交部署请求后保留等待状态。注销或重启后的系统状态重新探测。试打确认属于当前目标和当时核对的配置，目标或部署版本变化后重新核对，测试文字不写入日志。

## 系统安装与卸载

| 平台 | 安装渠道 | 卸载及启用 |
| --- | --- | --- |
| macOS | 鼠须管官方 `.pkg` 交给系统安装器；已有 Homebrew `squirrel-app` 实例按其来源管理。 | 按已识别且已验收的安装渠道提供卸载，例如 Homebrew 的常规卸载。官方 PKG 没有可直接复用的完整卸载命令时，提供备份和可验证的手动指引。官方安装可能要求注销；复检当前用户输入源。 [鼠须管官方发布](https://github.com/rime/squirrel/releases/tag/1.1.2)、[Homebrew cask 规则](https://github.com/Homebrew/homebrew-cask/blob/95f7af321e295181c8442c7f5acc7e31b700f69a/Casks/s/squirrel-app.rb#L18-L31)、[Apple 输入源设置](https://support.apple.com/guide/mac-help/write-in-another-language-on-mac-mchlp1406/mac) |
| Windows | 小狼毫官方安装器交给系统，由用户处理管理员提示。 | 使用已验证的系统卸载记录，或打开 Windows 的应用卸载入口。复检安装范围、当前用户输入配置和是否需重启。 [小狼毫官方发布](https://github.com/rime/weasel/releases/tag/0.17.4)、[卸载器实现](https://github.com/rime/weasel/blob/9cc96e20dc71b80876b12f689bb5863c76c2a7ed/output/install.nsi#L389-L423)、[Windows 卸载说明](https://support.microsoft.com/en-us/windows/apps/uninstall-or-remove-apps-and-programs-in-windows) |
| Linux | 发行版的软件包渠道，分别探测 Fcitx5-Rime 和 IBus-Rime。 | 由管理对应实例的软件包渠道处理，预览框架和共享依赖的影响。启用通过 Fcitx5 输入法组或桌面环境的 IBus 输入源设置完成。COSMIC 的启用路径单独实测。 [Fcitx5-Rime 示例软件包](https://packages.ubuntu.com/noble/fcitx5-rime)、[IBus-Rime 示例软件包](https://packages.ubuntu.com/noble/ibus-rime)、[Fcitx5 配置器](https://fcitx-im.org/index.php?title=Configtool_(Fcitx_5)&oldid=46046)、[GNOME 输入源](https://help.gnome.org/gnome-help/keyboard-layouts.html) |

安装确认前展示来源、版本、目标实例、包校验结果、所需授权与可能的注销或重启。仅执行认可渠道的安装器或系统包操作。渠道未知、来源校验不明或不能可靠归属到当前实例时，收窄为链接和手动指引。

卸载预览列出目标实例、软件包及波及范围，提示正在使用时先切换到另一输入源。保留用户配置、学习词库、同步目录、备份和其他前端共享数据。无法确认第三方卸载器保留范围时，提供备份和手动指引；应用内不直接删除按目录名猜测的应用文件，也不以 `purge`、`zap` 或自动清理依赖代替常规卸载。卸载完成后复检目标和用户数据；目标已消失时重新选择可用目标或返回引导。

操作经系统授权后交接。取消、拒绝授权、失败、等待重启与结果未知分别记录；安装/卸载完成以同一实例的复检结果为准。外部安装事务有各自的恢复路径。松烟墨的配置快照用于恢复用户数据，应用本身由原渠道重新安装。

## 架构与阶段验收

### 当前实现进度（F1）

目标选择器已经提供「管理安装」，即使没有发现实例也能进入。页面按当前宿主列出可生成的安装计划，并把已发现实例单独列出卸载计划。核心计划复用 `frontend_discovery::Target` 的实例 ID、安装路径、用户目录和扫描代次，记录前端、架构、版本、渠道、依赖和资料保留范围。

计划、交接、复检和结果分别记录。四前端都可先生成核验计划。已有同版本实例可继续使用，只有同一计划出现新增的登记或可解释的版本变化时才确认本次安装。

### 鼠须管 1.1.2 渠道核验

| 核对项 | 固定证据与能力 |
| --- | --- |
| 官方包 | `Squirrel-1.1.2.pkg`，SHA-256 为 `614746013212937623d5bbab9901e9c43d1ec937aa32307d6b6092a05e308287`。下载样本通过 `pkgutil --check-signature`，签发者为 Developer ID Installer，Team ID 为 `28HU5A7B46`。 [官方发布](https://github.com/rime/squirrel/releases/tag/1.1.2) · [官方发布元数据](https://api.github.com/repos/rime/squirrel/releases/tags/1.1.2) |
| 系统要求和权限 | macOS 13 起，通用包包含 arm64 和 x86_64；系统安装器要求管理员授权，包声明安装后注销。 [固定打包源码](https://github.com/rime/squirrel/blob/876adebaf2f612951dcdca8a591de65401222b9a/package/make_package) |
| PKG 登记与应用 | 系统卷的 `im.rime.inputmethod.Squirrel` 登记，安装路径为 `/Library/Input Methods/Squirrel.app`。该包的版本字段为 `CFBundleVersion=1.1.2`。复检验证同一 Team ID 的主程序签名及官方包内主程序、`Info.plist` 的固定指纹。官方安装脚本会在 `SharedSupport` 生成方案文件。 [固定安装脚本](https://github.com/rime/squirrel/blob/876adebaf2f612951dcdca8a591de65401222b9a/scripts/postinstall) |
| 用户资料 | 以系统当前账号的主目录为准，资料路径为 `~/Library/Rime`。读取安装证据只需定位路径。 [固定用户目录实现](https://github.com/rime/squirrel/blob/876adebaf2f612951dcdca8a591de65401222b9a/sources/Main.swift#L12-L17) |
| Homebrew 与其他来源 | `squirrel-app` 使用同一官方 PKG，系统登记无法区分 Homebrew 与直接下载。确认 Homebrew 管理归属需要独立渠道证据；未知来源、登记缺失或不一致保持手动核验，自动卸载尚未开放。 [固定 cask 定义](https://github.com/Homebrew/homebrew-cask/blob/59abf557635db5ad942d447fd8a9d0e4ab1768bf/Casks/s/squirrel-app.rb#L1-L29) |

在「管理安装」生成鼠须管计划会先读取系统登记作为基线，已有实例也可以生成计划。用户打开固定版本发布页，手动完成安装，再点「复检本次安装」。只有在计划建立后出现更新的登记，且登记、应用路径、版本、签名和固定文件均匹配时，才确认本次安装。保留旧登记时，即使本机已有同版本，结果也保持待确认；版本不符会同时显示计划版本和实际版本。取消核验后该计划结束，后续扫描不能将它改为成功。

已在 macOS arm64 核对现有 1.1.2 的系统登记、双架构主程序、签名与官方包指纹。工作台回调读取该实例后仍显示待确认，取消后维持已取消。

### 小狼毫与 Linux 渠道核验

| 渠道 | 计划与确认依据 |
| --- | --- |
| Windows 小狼毫 0.17.4 | 固定官方 `weasel-0.17.4.0-installer.exe`，SHA-256 为 `cf509534a8f5f8af9c98ed7cbb8f135439f145a8cbe7e50ede42bb5b5ab45c29`。核对机器 Registry32 的 Rime 安装登记和已安装应用登记，比较确切路径、程序文件版本、PE 架构及当前用户资料目录。首装要求新增登记，升级可在同一安装根变更版本子目录。同版本重装缺少独立完成信号时保持待确认。默认资料目录为 `%APPDATA%\Rime`，可被 HKCU `RimeUserDir` 覆盖。 [官方发行](https://github.com/rime/weasel/releases/tag/0.17.4) · [固定安装脚本](https://github.com/rime/weasel/blob/9cc96e20dc71b80876b12f689bb5863c76c2a7ed/output/install.nsi) |
| Ubuntu 24.04 Fcitx5-Rime | 首批核验 Ubuntu 官方 APT archive/security/ports 的 amd64、arm64 索引和所选版本。复检目标插件的 dpkg 状态、版本、架构、具体文件归属、登记摘要及 Fcitx5 框架包。默认资料目录为 `$XDG_DATA_HOME/fcitx5/rime` 或 `~/.local/share/fcitx5/rime`。 [官方软件包](https://packages.ubuntu.com/noble/fcitx5-rime) |
| Ubuntu 24.04 IBus-Rime | 采用同一 APT 证据链，目标文件为发行版登记的 `ibus-engine-rime`，同时核对 IBus 框架包。默认资料目录为 `~/.config/ibus/rime`，当会话与已定位目录不一致时需另行核对。 [官方软件包](https://packages.ubuntu.com/en/noble/libs/ibus-rime) |

Linux 安装计划固定候选版本和架构，显示 APT 模拟的依赖变更。模拟涉及移除、索引来源不明或包归属不一致时提供手动核验。用户执行命令时仍须核对 APT 实际清单。DNF、Pacman、其他发行版和未识别来源保留手动处理路径。 [APT 签名与信任](https://manpages.ubuntu.com/manpages/noble/man8/apt-secure.8.html)

### 系统交接与卸载复检

- 鼠须管固定官方 PKG 核对 SHA-256 与开发者签名后可交给系统 Installer。小狼毫固定 EXE 的摘要与官方发行匹配，PE 证书目录为空，因此只在 Windows 资源管理器定位校验后的文件，由用户处理系统提示。Linux 提供带精确版本和架构的手动 APT 命令。安装完成仍以新的平台证据确认。
- 卸载预览绑定原安装位置与用户目录，记录资料目录首层条目的存在和类型。APT 模拟精确移除当前平台和架构的选中包时才提供手动命令。外部同步目录、备份内容和共享组件需在执行系统卸载前单独核对。
- 已核实归属的卸载计划写入本机应用资料档。重启后仅恢复复检，原路径及登记都消失时再确认程序移除，并单列资料路径核验。未确认归属的实例提供手动指引。

三平台端到端证据及 M6 入口见 [验收记录](validation/frontend-installation.md)。

现有平台探测负责发现实例、用户目录和可用能力，系统安装适配层负责按可信渠道生成计划、交接并复检。启动页消费同一份目标快照、方案启用列表和部署结果。方案、词库与插件仍使用 [资源事务](resource-management.md)；安装器、系统授权和包事务交给对应平台，应用发行包无需内置前端安装器或 `librime`。

实现按 F1–F5 推进，先验证计划生成与授权边界，再逐个平台验收安装、保留资料卸载、引导和真实输入。实机至少覆盖干净账号、已有可用配置、已有方案未启用、关闭首次弹窗后带未完成项冷启动、从 Tab 恢复操作、取消或拒绝授权、等待注销重启、来源不明、并存实例，以及卸载后配置和学习词库仍可用。每个发行声明的渠道和前端都须有对应证据。 [分阶段任务](TODO.md#前端安装与启动页实施顺序)
