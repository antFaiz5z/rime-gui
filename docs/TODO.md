# 松烟墨 开发待办与阶段验收

这里跟踪仍需解决的产品问题和发行决策。每个阶段的 OpenSpec 提案说明交付范围，任务清单负责记录实施进度。验收依据见[产品定义 A01–A22](product-definition.md#10-验收基线)和[平台适配](platform-adapters.md)。

## 开发顺序

| 阶段 | 实施清单 | 通过条件摘要 | 验收状态 |
| --- | --- | --- | --- |
| [M0 工程初始化](../openspec/changes/m0-bootstrap-workspace/proposal.md) | [工程与 CI](../openspec/changes/m0-bootstrap-workspace/tasks.md) | 三平台构建，真实桌面无目标启动、按预期报错及退出，配置目录不变 | [11/11 · 三平台锁定构建及 macOS Release 启动通过](validation/m0.md) |
| [M1 配置核心](../openspec/changes/m1-build-config-core/proposal.md) | [读写与恢复](../openspec/changes/m1-build-config-core/tasks.md) | 隔离目录候选数 5→7→5，最小补丁、真实引擎对照编译、并发冲突与中断恢复均通过 | [配置核心已验收](validation/m1.md) |
| [M2 桌面工作台](../openspec/changes/m2-build-desktop-shell/proposal.md) | [窗口与组件](../openspec/changes/m2-build-desktop-shell/tasks.md) | 五项导航、共用控件、日夜主题、部署状态和至少一个真实桌面的中文组合输入通过 | [macOS 阶段已验收](validation/m2.md) |
| [M3 配置功能](../openspec/changes/m3-implement-settings/proposal.md) | [配置与交互](../openspec/changes/m3-implement-settings/tasks.md) | 目录、作用域、复杂编辑器、自动部署、关于、备份与恢复联验，使用可控部署结果 | [隔离阶段已验收](validation/m3.md) |
| [M4 资源管理](../openspec/changes/archive/2026-12-25-m4-manage-resources/proposal.md) | [方案、词库与扩展](../openspec/changes/archive/2026-12-25-m4-manage-resources/tasks.md) | 安装、启用、词库交换和移除可复现，失败可恢复，保护共享和手改文件 | [14/14 · 隔离验收通过，真实前端联验交 M5](validation/m4.md) |
| [M5 平台适配](../openspec/changes/m5-integrate-frontends/proposal.md) | [四前端联调](../openspec/changes/m5-integrate-frontends/tasks.md) | 四前端分别完成发现、修改、保存、部署、生效核对与恢复，三平台实测中文输入和权限 | [5/15 · Debian 隔离 X11 复验通过](validation/m5.md#2026-12-28-debian-vps-隔离-x11-复验)，[小狼毫部署已接入工作台](validation/m5.md#小狼毫部署入口与跨平台回归)。IBus 鼠标菜单及真实桌面待验收，Windows 构建与实机验证暂缓 |
| [F1–F5 前端安装与启动页](../openspec/changes/manage-frontend-installations/proposal.md) | [按阶段实施](../openspec/changes/manage-frontend-installations/tasks.md) | 当前系统前端安装与保留资料的卸载；从无安装到可部署、可输入的分步骤证据 | F1 渠道与计划完成；交接、卸载复检及启动页已接入，真实生命周期见 [验收记录](validation/frontend-installation.md) |
| [S1–S5 多端同步](../openspec/changes/add-multi-device-sync/proposal.md) | [按阶段实施](../openspec/changes/add-multi-device-sync/tasks.md) | 左下角独立「同步」入口。先验证本地合并、限定范围覆盖和恢复，再验证同步文件夹、WebDAV 与学习词库 | [业务规则与验收范围](multi-device-sync.md)已整理，待实施 |
| [M6 发布准备](../openspec/changes/m6-prepare-release/proposal.md) | [候选包验收](../openspec/changes/m6-prepare-release/tasks.md) | 对照 A01–A22 验证安装、升级、卸载、回归、许可与性能，产出本地候选包及结论 | [3/14 · 矩阵、性能预算及交付范围决策完成](validation/m6.md)，候选包实施和验收待 M5/F5 证据 |

各阶段按前置交付推进。M0 的 macOS 实测先交接 M1，三平台构建随后由 GitHub Actions 补齐。出现阻塞时，保留失败记录、修复后重测，未取得必需证据的阶段保持待验证或阻塞。M1–M4 可用合成目录和受控前端验证接口，M1 的引擎试编译及 M2 的原生输入检查须真实运行。四前端部署结果分别在 M5 验收。

- [x] **B01 · M0** Windows、Linux 和 macOS 的原生构建使用同一提交和锁文件，已核销 M0 的 3.1 与 4.2。 [构建证据](validation/m0.md#github-actions-构建复核)

## 前端安装与启动页实施顺序

F1 的隔离测试可与 M5 实机验证并行。三平台真实交接、部署与输入确认使用各自的 M5 证据。发行包里的前端渠道以 F5 验收清单为准。详细任务和逐阶段核对条件见 [OpenSpec](../openspec/changes/manage-frontend-installations/tasks.md)。

| 阶段 | 通过条件 |
| --- | --- |
| F1 · 探测与计划 | 空环境可进入管理安装，能按实例识别来源、权限和可执行动作，未知来源引导手动操作。 |
| F2 · 安装 | Debian 13 APT 只读交接、既有包待确认和取消终态已复验；真实授权、全新安装及卸载仍待平台环境。 |
| F3 · 卸载 | 可核对影响范围，保留用户数据和共享资源，失败后有恢复路径。 |
| F4 · 启动页 | 首次弹窗只展示一次。即使已关闭且必备项未齐，冷启动仍进入工作台，可从固定 Tab 复检、接着完成缺项。系统输入源与部署试打可跳过。 |
| F5 · 实机联验 | 候选渠道从干净账号走到可试打，再卸载与复检，分别记录安装、输入源、部署和数据保留证据。 |

## 多端同步实施顺序

S1 使用 M1–M4 已验收的配置事务与隔离样本，可与 M5 的实机矩阵并行。真实前端写入、学习词库和部署联验依赖各自的 M5 证据。含同步功能的候选包在完成 S5 后进入 M6 同步相关验收。

- [ ] **S1 · 本地同步闭环** 接入左下角独立「同步」窗口及词库直达入口，验证原有备份回滚和关闭焦点。两个隔离用户目录共用普通同步文件夹，完成预览、三方合并、按范围覆盖、发布版本、初始备份及恢复。覆盖外部修改、缺少共同基线、重复处理、显式删除与中断重试。
- [ ] **S2 · 系统同步文件夹** 支持用户选择普通文件夹及 iCloud Drive 文件夹，在 macOS 和受支持的 Windows 客户端验证占位、离线、增量到达、冲突副本与目录授权。Linux 核对普通同步目录。
- [ ] **S3 · HTTPS WebDAV** 同一入口覆盖远程服务器和局域网 NAS。验证认证、条件创建与冲突、断线恢复、证书处理、远端半成品及连接切换。
- [ ] **S4 · 学习词库** 独立授权，使用兼容引擎合并快照。验证词典身份、库占用、备份可读性、删除记录和重复快照。
- [ ] **S5 · 三端联验** 分别验证本地应用与真实部署结果，记录实际支持的前端及存储渠道。回归原有备份页、草稿保护、授权撤销、切换目标以及版本恢复。将同步验收记录写入 `docs/validation/multi-device-sync.md`。

## 配置项完整性

基线见[字段清单](README.md#字段清单)、[取值说明](catalogs/value-guide.md)和[复杂编辑器](design/setting-editors.md)。357 条目录记录中含模板、容器与交叉引用，不能直接用目录行数计算可写覆盖率。

- [x] **C01 · M3** 补齐 150 条前端记录的结构化中文标题。鼠须管 55、小狼毫 81、Fcitx5 9、IBus 5，中文搜索和原路径对应关系均有校验。 [目录验证](validation/m3.md)
- [ ] **C02 · M3，M5 复核** 已核实 `sync_dir` 和 `backup_config_files` 在 librime 1.16.0 下的读取和副作用。M5 检查各前端的重读时机、目录权限和恢复能力。保持只读并显示原因。 [隔离试验](validation/m3.md)
- [x] **C03 · M3** OpenCC 引导表单覆盖转换方向、目标实例、开关和资源依赖。缺资源时禁用完成，其他实例保持。 [隔离验证](validation/m3.md)
- [x] **C04 · M3** 隔离方案的按键表区分确定重复与可能截获，展示条件、来源和行序。点击冲突定位原绑定。 [隔离验证](validation/m3.md)
- [ ] **C05 · M3 → M4** 已用合成目录验证静态词典与学习库、循环引用、索引重建提示和数据保留。已通过受管静态词典挂载和原样导出联验，实际目标与学习库访问证据继续由 M5 验证。 [隔离验证](validation/m3.md)
- [x] **C06 · M3** 拼写表单覆盖有序规则、样例、错误定位和未知规则保留。全拼预设有明确资格，复杂规则交隔离引擎试编译。 [隔离验证](validation/m3.md)

## 原生技术验证

- [ ] **N01 · M2 → M5** 在 Slint 测试中文预编辑、选词、候选窗跟随、字体回退、高 DPI 和多屏切换。已有 macOS 桌面记录及 Debian Xvfb 私有 X11 的 Slint 中文提交、布局与 Esc 焦点回归；物理候选窗、Wayland/COSMIC、多屏高 DPI 及 Windows 仍待验证。 [M2 实测记录](validation/m2.md) · [Linux 隔离记录](validation/m5.md#2026-12-28-debian-vps-隔离-x11-复验)
- [x] **N02 · M1** 证明 YAML 最小修改保留注释、未知字段、顺序、引号和换行。覆盖新增、删除覆盖、文件并发变更与写入中断。 [验收记录](validation/m1.md)
- [x] **N03 · M1** 用兼容引擎对照编译 `__include`、`__patch`、列表追加及位置操作。试编译失败不得污染原目录、同步目录或学习库。 [验收记录](validation/m1.md)
- [ ] **N04 · M5** 分别实测 Squirrel、Weasel、Fcitx5-Rime、IBus-Rime 的部署触发、结果判断与恢复，明确已请求、成功、失败及待确认的证据差异。Debian 隔离 X11 已验证 Fcitx5 专用部署、受理后编译失败及恢复，IBus 菜单同 handler 与编辑恢复；IBus 鼠标手动菜单及其余平台会话证据仍待补齐。
- [ ] **N05 · M5 → M6** 核实 macOS 目录授权、撤销授权、辅助程序与签名，复测选定分发渠道的权限及签名、公证要求。
- [ ] **N06 · M0 → M6** 从引入依赖起记录版本与许可。按实际分发物核对 Slint、原生库、脚本、字体、词库和模型的分发条件与必要声明。

## 发行前决策

以下内容可后置。M6 需给出明确决策及依据，其中 R05–R07 可决定延期，并注明对用户的影响。

- [ ] **R01 · M5 → M6** 根据实测确定最低 Windows、macOS 版本和 Linux 支持环境、架构及前端版本。
- [ ] **R02 · M4 → M6** 已固定明月拼音、笔画、Prelude、Essay 与 Octagram 简繁模型候选。首批正式支持范围按安装、部署、资源许可与发布结果确认。 [候选版本](validation/m4.md)
- [ ] **R03 · M0 → M6** 已记录[首台设备、样本与性能预算](performance-budget.md)，最终候选包仍需复测冷启动、进程内存、空闲 CPU/GPU、编辑及编译峰值、包体和安装体积。
- [ ] **R04 · M6** 选择各平台安装包形式，验证干净环境安装、升级失败恢复、卸载和用户数据保留。
- [x] **R05 · M6** 沿用松烟墨（rime-gui）文字名称和现有图形素材，本轮不新增品牌图标或字体；实际随包素材的许可核对继续归 N06。[交付范围](release-preparation.md#r05-品牌范围)
- [x] **R06 · M6** 采用手动替换程序路线，暂缓自动更新；明确升级与故障恢复步骤，真实生命周期仍由 R04/M6 2.4 验收。[更新范围](release-preparation.md#r06-软件更新范围)
- [x] **R07 · M6** 沿用启动组件版本、设置快捷键和已知上游链接，暂缓独立帮助中心；随包离线说明和干净账号验证仍由 M6 2.4 交付。[帮助范围](release-preparation.md#r07-帮助范围)

## 如何记录验收

1. 开始阶段时核对前一阶段的报告。完成一项实施任务后，按对应 `tasks.md` 中的验证条件勾选。跨阶段 TODO 在最后一次必需验证通过后再勾选。
2. 每阶段执行末组“阶段验证”，在 `docs/validation/m0.md` 至 `docs/validation/m6.md` 和同步专项对应的记录中记录结果。准备报告前先移除账号、本机路径、真实输入、私有词库、凭据和签名材料。
3. 报告至少包含构建修订、系统与架构、前端与引擎版本、样本、命令或复现步骤、预期和实际结果、失败重测、未测项、关联编号及结论。标明模拟、隔离引擎和实机的证据来源。
4. 同步验收状态及受影响的文档，运行 `python3 docs/validation/check-docs.py --write` 和 `python3 docs/validation/check-docs.py`。归档时同步本页的提案和任务链接。
5. `openspec validate --all --strict` 检查规划文件。只有实际执行并通过必测用例后，才能把阶段标为通过。M6 验收完成后仍需单独确认公开发布。
