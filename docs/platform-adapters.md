# 平台适配、能力检测与部署契约

更新日期 2026-12-28。本文记录平台适配契约、固定版本源码证据和当前验证范围。配置字段见 [平台字段目录](catalogs/frontend-settings.md)。启动版本页与设置快捷键页的呈现契约见 [组件版本与常用快捷键](design/about.md)，配套 HTML v1.8。

系统前端安装管理复用目标发现，按安装来源选择官方安装器、系统注册的卸载入口或发行版软件包渠道。安装结果、系统输入源及部署结果分别复检。各渠道权限、保留范围和启动页状态见 [前端安装管理与启动页](frontend-installation.md)。

## 分工建议

共享 Rust 管理层负责目标实例选择、配置数据模型、源补丁修改、任务队列、变更计划、备份/恢复、资源清单与归属、依赖关系、日志和冲突。Slint 仅消费配置元数据及任务状态，不能拼接 shell 命令或判断某个 DLL 是否可加载。平台 adapter 提供发现、配置载体读写、能力报告、部署触发与完成证据；引擎验证服务独立提供试编译。

这是一份建议契约，不要求为每种动作包一层 CLI。Windows 可以执行官方工具，Linux 可以直接调用 D-Bus，macOS 可以执行目标 bundle 自带入口；统一的是管理层语义，不是命令形式。

| 建议接口 | 输入/输出 | 必须表达的边界 |
|---|---|---|
| discover_targets | 返回所有前端实例，稳定 ID、可执行文件、用户/共享目录、版本及发现证据 | 目录存在不等于前端安装，更不等于当前正在使用 |
| inspect_capabilities | 每项能力：available/unavailable/incompatible/unknown + 证据 + 版本/架构/目标 ID | 不把本 GUI 的引擎版本当目标前端版本 |
| read_frontend_settings | YAML 有效值/覆盖来源，或 Fcitx 配置 API 结果 | 系统 UI 和 Rime 插件配置载体分开 |
| plan_frontend_changes | 待写路径、旧值/新值、影响文件、冲突 | 检查外部修改；未知键必须保留 |
| request_deploy | 目标 ID、事务 ID → 已提交/拒绝/不可自动执行 | 返回成功不等于完成编译 |
| observe_deploy | 运行中/已验证成功/失败/超时/结果未知 + 证据 | 不允许仅等待固定秒数后显示成功 |
| open_native_settings | 精确目标的原生设置入口或帮助 | 不复制未核对的系统控制项 |
| open_upgrade_flow | 官方安装包/包管理器渠道与待升级能力 | 原生模块升级与资源安装不能混为一谈 |

## 组件版本证据与设置快捷键读取

「启动 → 组件版本」按当前管理目标显示组件清单。适配器向现有环境快照补充版本、项目链接、来源、证据状态与检测时间，复用目标发现逻辑。

| 对象 | 可采集的证据与显示规则 |
| --- | --- |
| Squirrel | 从精确选中的 bundle 元数据及受支持的诊断记录获取前端版本。bundle 版本与实际加载引擎版本分别显示 |
| Weasel | 核对选中安装实例的可执行文件版本或受支持的诊断信息。注册表和文件只证明对应安装，仍要标明运行态是否确认 |
| Fcitx5 / IBus | 分别记录输入法框架和 Rime 插件版本。包管理器记录注明安装来源；受发行版补丁影响时不据此推导精确上游提交 |
| librime 与可选模块 | 记录目标运行时证据或可核验的目标包清单。模块可用但没有独立版本信息时，显示“已检测到，版本未知” |
| 脚本、模型与安装工具 | 使用资源管理记录的来源版本、提交或摘要。与原生模块版本分列，Plum、rime-cli 和内置依赖注明各自归属 |

版本无法确认时保留未知状态，不能从 GUI 自带库或上游最新版本补齐。没有扫描到文件也不足以一概判定未安装。证据细则沿用下文“原生模块检测与资源边界”。

常用快捷键读取当前方案的已部署配置，结合默认/方案引用、条件和处理器能力解释。列表注明读取的是本级规则、合并后规则或已确认运行态。无法核对当前前端实际生效修订时显示“生效待确认”，无法读取时显示原因，不用内置常见值替代。方案切换快捷键、条件绑定和中西文切换键分别展示，左右修饰键保留原名。系统切换输入法快捷键仅在平台提供可靠读取能力时显示。

组件版本页刷新只读。结果绑定目标和检测批次，目标切换或新批次开始后，旧回调不能覆盖当前视图。禁止刷新触发安装、配置写入或部署；无须联网查询最新版本。项目链接指向已知上游，实际安装来源另列，未知来源保留说明。

当前工作台已接入本地安装发现和实例选择。组件版本页分列安装版本、现存编译记录、所选鼠须管配套工具的试编译引擎版本及匹配的运行映像。组件版本页和插件页消费同一份模块证据。发现模块文件或匹配的应用进程时，实际引擎版本与模块加载状态仍待单独核验。结果绑定安装实例、规范化目录和检测批次。 [M5 验收记录](validation/m5.md)

## 路径发现与多实例

| 平台/前端 | 上游/参考路径 | 发现与复核 |
|---|---|---|
| macOS / Squirrel | 常用用户目录 `~/Library/Rime`；bundle 自带 shared data | 扫描系统和用户 Input Methods 位置/已注册输入源；记录选中 bundle 及实际目录，允许用户定位自定义实例。不能只固定 `/Library/Input Methods/Squirrel.app` |
| Windows / Weasel | `HKCU\\Software\\Rime\\Weasel` 下 `RimeUserDir`；安装根位置通过相应注册表信息；fallback `%APPDATA%\\Rime` | 对注册表路径、可执行文件、用户目录交叉验证；处理不同安装/架构；路径含空格使用参数数组。此处路径规则有 rime-cli 参考，发布前需对真实 Weasel 安装器/注册表视图测试 |
| Linux / Fcitx5-rime | Fcitx `StandardPaths::PkgData/rime`；常见 `$XDG_DATA_HOME/fcitx5/rime`，默认 `~/.local/share/fcitx5/rime` | 用户进程环境、Flatpak 等容器可能改变路径。通过运行实例环境/配置 API 和目录标记核对，不从 GUI 自己的环境变量直接认定 |
| Linux / IBus-Rime | 核对提交 `rime_main.c` 使用 `$HOME/.config/ibus/rime` | 当前上游这里硬编码 HOME 路径，并未使用 XDG_CONFIG_HOME。发行版可打补丁，保留手选与目录验证 |

Fcitx 路径见 [rimeengine.cpp:287–303](https://github.com/fcitx/fcitx5-rime/blob/6ba1fa41f281b89f8b2e5596816af5bba6171c3c/src/rimeengine.cpp#L287)；IBus 见 [rime_main.c:23–27](https://github.com/rime/ibus-rime/blob/57fba74724611b3c21e36656123fb62cf10b759c/rime_main.c#L23)。Squirrel、Weasel 路径发现的补充实现参考：[rime-cli frontend.rs](https://github.com/lotem/rime-cli/blob/788eef56e1ba609a31cfa04947542f5ba086ac62/crates/rime-plum/src/frontend.rs)。该 CLI 对 IBus 的 XDG 路径推断与上述上游不一致，不能照搬。

实例选择应位于全局上下文，不增设复杂的顶层 Tab。显示“前端 · 用户目录 · 版本”；多实例时不按第一个存在目录静默操作。若两个实例共用目录，编辑/安装事务按规范化目录加锁，部署明确影响目标，不能假设互相隔离。`installation.yaml` 可供发现参考，但不是独立可信的运行能力证明。

## 部署的真实平台差异

### Squirrel

目标 bundle 的 `Contents/MacOS/Squirrel --reload` 发送 `SquirrelReloadNotification` 后返回；接收方执行停止/启动 Rime 并进行完整检查。退出成功只能标记“已请求部署”。通知回调有 start/success/failure，但目前核对接口未给 GUI 提供可靠跨进程事务完成确认；不能把桌面通知当结构化 IPC。

证据：[Main.swift:37–41](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/Main.swift#L37)、[SquirrelApplicationDelegate.swift:81](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelApplicationDelegate.swift#L81)、[通知处理:269](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelApplicationDelegate.swift#L269)。当前源码还存在 `--build`，但其调用未传播 deploy 布尔结果，不作为已验证的强确认替代。

工作台用所选安装包的 `rime_deployer` 隔离试编译默认候选排列，源补丁为 `squirrel.custom.yaml`。常用配置的「候选窗外观」和全部配置的「外观」共用草稿。默认排列可以设为逐行或单行，也可以移除本级覆盖。日间、夜间主题的同名字段优先。手动备份及历史恢复目前覆盖此受管文件，恢复默认选择首次写入前的版本。

重载前需要确认系统账号的用户目录和同用户唯一鼠须管运行映像。成功发出请求后核对 `build/squirrel.yaml` 的内容变化与默认排列。源补丁发生外部变化时保留待核对。可通过鼠须管菜单手动重新部署，再在部署下拉菜单核对编译产物。产物相容时仍显示运行态待确认。

### Weasel

执行选中安装实例的 `WeaselDeployer.exe /deploy`。当前实现使用互斥锁，进入服务维护状态，执行 Rime 部署与 `weasel.yaml` 部署，再恢复服务。**该提交忽略两个部署调用的布尔返回值，最后可返回 0，因此进程 0 退出仍不是充分的编译成功证明。** 应结合本次日志、预期编译结果和有效值检查；证据不足时显示“部署已执行，结果待确认”。

0.17.4 版的部署器初始化时会创建缺失的补丁，所以发现阶段只读注册表、文件与版本元数据。该版日志目录为 `%TEMP%\rime.weasel`。新提交中的 `/dict ...` 子命令须按安装版本验证。[部署入口](https://github.com/rime/weasel/blob/0.17.4/WeaselDeployer/WeaselDeployer.cpp#L59-L84)、[初始化及部署](https://github.com/rime/weasel/blob/0.17.4/WeaselDeployer/Configurator.cpp#L19-L151)、[日志目录](https://github.com/rime/weasel/blob/0.17.4/include/WeaselUtility.h#L33-L44)

工作台仅对通过安装登记和当前用户会话核验的 0.17.4 实例发出部署请求。核对编译产物时，需要同一运行实例、未变化的配置源文件，以及本次出现且包含预期行内预编辑值的 `build/weasel.yaml`。核对结果始终保留运行态待确认，实机验证进度见 [M5 验证记录](validation/m5.md#小狼毫部署入口与跨平台回归)。

### Fcitx5-rime

优先使用会话 D-Bus 专用配置动作：服务 `org.fcitx.Fcitx5`，对象 `/controller`，接口 `org.fcitx.Fcitx.Controller1.SetConfig`，配置路径 `fcitx://config/addon/rime/deploy`，空配置负载。维护者提供的 qdbus 示例如下；应用适配器已在 Debian VPS 的私有 X11 会话验证，示例本身不是完成证据：

```text
qdbus org.fcitx.Fcitx5 /controller org.fcitx.Fcitx.Controller1.SetConfig fcitx://config/addon/rime/deploy ''
```

`sync` 使用对应 `/sync` 路径。原生 Rust D-Bus 调用需按实时 introspection 验证签名，不能把 qdbus 命令参数的字符串形式直接当 wire 类型。

Linux 工作台已接入显式部署。适配器冻结当前会话总线地址与唯一所有者，复核进程、启动标识、账户、挂载命名空间、已加载的 Rime 插件文件及用户目录。用户目录取目标进程实际使用的 `FCITX_DATA_HOME`、`XDG_DATA_HOME` 或 `HOME`。随后通过 introspection 核对 `sv` 入参和空返回值，向该唯一所有者发送空字符串 variant。签名差异、所有者变化、目录解析、总线失败和请求受理已覆盖夹具；Debian 13.8 的私有 X11 会话进一步通过完整实例绑定、包归属、专用部署和无总线拒绝验证，正式桌面范围仍按矩阵补验。[Controller 实现](https://github.com/fcitx/fcitx5/blob/bb831a7d19bfee235f6c824d319b66c88ef39a27/src/modules/dbus/dbusmodule.cpp#L425-L448)、[StandardPaths 实现](https://github.com/fcitx/fcitx5/blob/bb831a7d19bfee235f6c824d319b66c88ef39a27/src/lib/fcitx-utils/standardpath.cpp#L127-L130)

`fcitx5-remote -r` 的配置重读不能等同专用部署动作。核对 5.1.10 修订 `9155bf3ffc5bb42460d87303332d0cf5b8481ecc`：`reloadConfig()` 读取 `conf/rime.conf` 后进入 `updateConfig()`，后者会 finalize 并调用 `rimeStart(false)`；`setSubConfig("deploy")` 则进入 `rimeStart(true)`。因此重读也可能改变编译产物，不能把产物变化直接归因于专用部署，更不能以重读替代部署和完成证据。[初始化与专用动作](https://github.com/fcitx/fcitx5-rime/blob/9155bf3ffc5bb42460d87303332d0cf5b8481ecc/src/rimeengine.cpp#L310-L387) · [重读入口](https://github.com/fcitx/fcitx5-rime/blob/9155bf3ffc5bb42460d87303332d0cf5b8481ecc/src/rimeengine.cpp#L640-L644) · [官方 D-Bus 文档](https://fcitx-im.org/wiki/DBus_Interface)。D-Bus 调用返回同样只证明动作受理；部署通知在插件进程内，跨进程完成检测仍需实测协议或产物/日志证据。

### IBus-Rime

源码提供 IBus 菜单属性 `deploy`：停止 Rime、以 full_check 重启、刷新引擎。**尚未核对到稳定、面向外部管理 GUI 的部署 CLI 契约**；首版降级为明确提示通过 IBus-Rime 菜单部署。不能发明 `ibus-rime --deploy`，也不能把重启整个 IBus 守护进程当无副作用的部署方式。私有 IBus 输入上下文的 `PropertyActivate` 已用于隔离验证，工作台仍保留手动菜单入口，真实桌面实例定位与鼠标操作需另行验收。

Linux 隔离验证脚本通过私有 IBus 输入上下文的 `PropertyActivate("deploy", …)` 进入菜单同一 handler，已通过部署、配置值及中文协议提交核对；这不等于人工点击真实桌面菜单，也未将此入口开放为工作台的外部部署契约。IBus 1.5.32 默认全局引擎模式下，驱动仅在本次私有总线上调用 `bus.set_global_engine("rime")`，不切换真实用户会话。[隔离环境与复现步骤](validation/linux-mira.md#原生-linux-隔离会话复验)

证据：[rime_engine.c:565–584](https://github.com/rime/ibus-rime/blob/57fba74724611b3c21e36656123fb62cf10b759c/rime_engine.c#L565)。

工作台的「手动部署」记录目标、配置来源和编译产物基线，再提示从 IBus-Rime 菜单重新部署。如果用户补丁显式设置了布尔值 `style/inline_preedit`，可通过「核对编译产物」检查新产物中的值。观察期间源配置发生变化会要求重新准备。找到相容产物时，运行态继续待确认。[IBus-Rime 1.5.0 设置](https://github.com/rime/ibus-rime/blob/1.5.0/rime_settings.c#L47-L86)、[原生菜单部署](https://github.com/rime/ibus-rime/blob/1.5.0/rime_engine.c#L531-L540)

Linux 工作台增加 `style/inline_preedit` 的真实编辑入口，写入文件为 `ibus_rime.custom.yaml`。读取优先采用所选用户目录的 `ibus_rime.yaml`，否则采用该目标已发现的共享目录；IBus 自身的共享路径由构建时 `RIME_DATA_DIR` 决定，常见路径不能单独证明当前会话加载了这份来源。[IBus 共享目录定义](https://github.com/rime/ibus-rime/blob/d525f18b45123869af0055cc8402d459ebdbb9e3/CMakeLists.txt#L30-L34)

编辑前使用 `/usr/bin/rime_deployer` 在独立工作目录试编译包含 `ibus_rime:/style` 的合成方案。检查本次新产物中的布尔值与显式修改一致，恢复继承时与没有该补丁的结果一致；缺工具、没有可核对的配置源、不可安全映射的值、`__patch` 导致 custom 未生效或试编译失败时保持原文件。工具身份只用于试编译绑定，不填入 IBus 运行引擎版本；版本页继续等待独立的目标证据。[librime 编译入口](https://github.com/rime/librime/blob/295cb2ab68f89ee9d3237c7d4b8033bda3f3b635/tools/rime_deployer.cc#L62-L77) · [custom 自动补丁与显式 patch](https://github.com/rime/librime/blob/295cb2ab68f89ee9d3237c7d4b8033bda3f3b635/src/rime/config/auto_patch_config_plugin.cc#L17-L34)

开关、恢复继承、撤销和重做共用同一份内存草稿，只有保存动作通过 `Store` 事务写入，保留未知键和注释，记录初始快照。备份回滚先检查工具外修改；配置包只迁移已支持的显式布尔覆盖，默认保留本地冲突。预览绑定安装实例、用户目录、工具和来源摘要，目标切换或来源变化后不能沿用旧结果。IBus 工作台在 Linux 的 `$XDG_STATE_HOME/rime-gui/targets`（缺省 `~/.local/state/rime-gui/targets`）保存恢复记录。

「仅保存」保留等待部署状态；「保存并部署」保存后记录本次产物基线并给出菜单操作指引。「重新部署」和「核对编译产物」也复用该实例的观察记录。新编译产物相容只证明文件结果，实际中文预编辑与会话是否加载仍需用户在 IBus 中验证。Fcitx5 的 `conf/rime.conf` 属于框架配置，不复用此 YAML 叶编辑接口。

采用 librime 默认构建目录时，小狼毫和 IBus 的前端产物分别为 `build/weasel.yaml` 和 `build/ibus_rime.yaml`。适配器可观察其中的预期有效值，运行态仍需对应会话证据。覆盖 `staging_dir` 的发行版需要另行校验。[librime 默认目录](https://github.com/rime/librime/blob/1.16.0/src/rime/setup.cc#L58-L65)、[IBus 初始化与部署](https://github.com/rime/ibus-rime/blob/57fba74724611b3c21e36656123fb62cf10b759c/rime_main.c#L23-L49)

## 有效配置与完成判定

建议管理层状态：`planned → staged → validated → committed → deploy_requested → verified`；另有 `failed / outcome_unknown / rollback_required`。保存成功、试编译成功、目标部署成功分开。

试编译使用临时用户目录和对应共享资源；普通递归字典合并不能模拟 `__include`、`__patch`、列表操作。GUI 内置 librime 与目标前端引擎不一致时，试编译结论只能写“本工具引擎验证通过”，不能声称目标兼容。部署后的 `build/*.yaml` 用于有效值和预期输出核对，不作为源编辑文件。

建议完成证据组合：本次任务日志时间范围、目标实例、预期产物变化、编译结果可解析、关键有效值相符、前端仍存活。文件 mtime 变化单独不足，因为其他任务也可能写文件；未变也不能直接判失败（可能没有内容变化）。适配层无可靠证据时保留“结果未知”，并允许查看日志/重试，不能伪造成功。

恢复源文件后通常仍需重新部署才能恢复运行态。备份覆盖事务实际修改的全部文件；不能只备份 default.custom.yaml 和前端 custom 文件。外部同时修改时按哈希检测冲突，不用回滚覆盖用户新修改。

## 原生模块检测与资源边界

能力报告至少区分：目标前端版本、实际加载 librime 版本/架构、原生模块能力、资源是否存在、当前方案是否引用、运行态是否启用。Lua 模块、Octagram/Predict 模块、Lua 脚本、模型/词库是不同对象。

librime C API 包含 `find_module` 与 `get_version`，见 [rime_api.h:424](https://github.com/rime/librime/blob/49c36d6d1b637962900ac0be4e9fc78b5c09ef33/src/rime_api.h#L424) 和 [483](https://github.com/rime/librime/blob/49c36d6d1b637962900ac0be4e9fc78b5c09ef33/src/rime_api.h#L483)。这些调用报告的是调用进程所加载的引擎；查询 GUI 自己链接的库不能推断 Squirrel/Weasel/Fcitx/IBus 进程。

建议按证据强度检测：目标公开诊断接口或实际运行日志 → 精确安装包/构建清单对应能力 → 可验证的目标库隔离探针。探针需匹配架构、模块加载路径、traits 与 ABI，且在子进程/临时目录运行；它能证明目标库可提供能力，但仍不完全等于前端当前运行态。仅见文件/符号或版本名是弱证据，不能自动标“启用可用”；无法确认时为 unknown。

| 检测结果 | 产品动作 |
|---|---|
| 目标模块已确认可用，资源已安装，尚未配置引用 | 启用（产生配置变更并部署） |
| 模块已确认可用，但脚本/模型/词典缺失 | 安装资源，然后启用 |
| 目标安装明确不含所需原生模块 | macOS 显示升级鼠须管；其他前端显示对应升级/包管理器操作 |
| 目标能力或安装来源无法确认 | 查看检测结果/选择目标；不误报已支持，也不直接判定必须升级 |

Squirrel 原生引擎不能以下载到用户 Rime 目录的方式任意替换。rime-cli 对 Squirrel 明确拒绝此自动操作，要求通过安装包更新；这与 app bundle 签名/分发方式相关。Windows 即使技术上可以替换 DLL，也需处理服务占用、架构、ABI、权限及恢复；Linux 应遵循发行版包管理器依赖，不向系统插件目录任意投放二进制。依据：[rime-cli get_rime.rs:165–223](https://github.com/lotem/rime-cli/blob/788eef56e1ba609a31cfa04947542f5ba086ac62/src/get_rime.rs#L165)。这是对现有工具行为的事实与产品边界建议，不承诺所有发行包都同样包含模块。

## 权限、沙盒与分发

- macOS：SCT 的 App Sandbox 是参考项目选择，不自动成为新 Rust + Slint 产品的既定约束。主架构需明确独立签名/公证分发还是沙盒发行。若沙盒化，目录访问授权、持久化访问、helper 签名和权限继承必须验证。Apple 明确要求 helper 的 sandbox/inherit 配置及签名；终端可以运行不代表 App 沙盒内可以运行。[Apple helper 文档](https://developer.apple.com/documentation/xcode/embedding-a-helper-tool-in-a-sandboxed-app)
- Windows：用户配置读写与安装目录/系统安装操作分离，按具体操作申请提升；不使整个 GUI 常驻管理员权限。真实安装器权限/注册表视图/签名验证需 Windows 验收。
- Linux：用户配置、会话 D-Bus 和系统包安装分离；GUI 不假定拥有 root，不假定宿主 D-Bus 在 Flatpak/Snap 内可用。Wayland 的应用标识和候选窗 UI 提供者需要单列测试。
- 通用：工具路径与参数由受控 adapter 构造，用户配置内容不能拼接成 shell 程序。资源包中的安装脚本不是普通数据；来源、执行范围及事务限制由资源管理层负责。

## 未验证事项与验收基线

鼠须管已在 macOS 用所选安装包工具验证配置读取、修改与隔离恢复。Debian 13.8 VPS 的私有 X11 会话已验证 Fcitx5 实例绑定、包归属、重读与专用部署差异、受理后编译失败和恢复，以及 IBus 布尔编辑、继承、菜单同 handler、中文提交、冲突与只读拒绝、事务恢复及 `.userdb` 哨兵保留。真实 Slint 窗口也完成空测试字段到“你好”的 XIM 提交，草稿与任务状态不变，另有 10 个布局宽度/主题场景和 Esc 焦点修复回归。[本轮证据与边界](validation/m5.md#2026-12-28-debian-vps-隔离-x11-复验)。IBus 鼠标手动菜单、物理候选窗、Wayland/COSMIC、多屏高 DPI、鼠须管真实运行态及沙盒授权仍待验证；Windows 实机暂缓。这些隔离结果不构成全部 Linux 桌面或最低支持版本承诺。

组件版本页另行验收目标切换、版本未知、刷新失败、包版本与运行态版本不同、模块无独立版本、草稿按键未显示及生效待确认提示。

每个平台最小验收：发现目标和版本 → 修改一个前端字段 → 保存源补丁 → 部署 → 检查有效值 → 恢复。补测：多实例共目录、只读目录、缺工具、前端未启动、部署失败/超时、外部并发修改、旧版字段缺失、原生模块存在但资源缺失、资源存在但模块缺失。验收证据应按前端版本/OS/架构记录，不能用 macOS 成功代表三平台支持。

## 多端同步适配

独立“同步”窗口连接普通或系统已同步文件夹、远程或局域网 HTTPS WebDAV。macOS 和 Windows 的 iCloud Drive 通过用户选择的可访问文件夹接入，Linux 使用实际可达目录或 WebDAV。占位、权限、传输完成和本机应用状态由对应适配器提供证据，凭据留在本机。

原生同步操作继续按所选前端版本和任务核对。首期可只读展示 `sync_dir`、安装标识和快照，GUI 托管空间独立。学习词库的锁、快照身份、合并及完成证据按各前端分别验收，具体版本与来源见 [调研](multi-device-sync-research.md)，产品契约见 [同步业务规则](multi-device-sync.md)。
