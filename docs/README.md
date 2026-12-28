# 松烟墨（rime-gui） 产品与技术文档

- 版本：0.11 · 核对日期：2026-12-28。
- 已确认：Rust + Slint；Windows、macOS、Linux；轻量；石墨灰日间/夜间主题与三平台宿主贴合（macOS Cupertino / Windows Fluent / Linux COSMIC）；极简三栏工作台；五个业务主 Tab；全部配置按全局配置、当前方案、平台前端筛选作用域。
- [项目首页](../README.md)介绍产品功能和使用方法。[贡献指南](../CONTRIBUTING.md)说明如何反馈问题、提交变更和保护个人信息。
- 交互基线：树状虚线与缩进、交叉入口、全局重新部署与测试输入、状态样式和内存草稿/工作副本策略。
- 已采纳自动部署：默认关闭，编辑完成后合并、校验、自动应用与部署；保留手动模式。
- 左下角规划为「历史」「备份」「同步」「设置」。「备份」管理本机备份、导入导出和回滚，默认回滚到初始版本。「同步」管理设备间版本交换和冲突，应用前复用本机备份事务。自动模式保留低强调手动部署入口。
- HTML 设计稿使用示例数据。原生客户端已在隔离目录完成配置、试编译和备份回滚，鼠须管及 IBus 的限定字段已接入真实编辑入口，原生会话仍逐平台验收。资源管理归 M4，现有前端发现与部署归 M5，前端安装、卸载与启动页按 F1–F5 实施。 [阶段验收](TODO.md)

## 阅读入口

| 文档 | 内容 |
| --- | --- |
| [开发待办与阶段验收](TODO.md) | M0–M6、前端安装与启动页、多端同步的实施顺序及验收条件 |
| [发行形式与交付范围](release-preparation.md) | M6 分发路线、资料保护、测试环境与品牌／更新／帮助决策 |
| [性能预算与复测口径](performance-budget.md) | R03 的指定设备、合成样本、性能上限、统计口径及只读进程采样工具 |
| [HTML 交互设计稿 v1.8](design/index.html) | 五个业务页面、独立启动页 Tab、前端安装管理、同步入口及通用控件 |
| [前端安装管理与启动页](frontend-installation.md) | 三平台安装来源、保留资料的卸载、最小可用条件及分步骤核对 |
| [组件版本与常用快捷键](design/about.md) | 查看目标前端、librime、插件与工具版本和链接，区分工具操作与已部署输入法绑定 |
| [设置取值与含义](catalogs/value-guide.md) | 按目录 ID 查中文名称、实际值、效果、特殊值和兼容条件 |
| [设置项交互与复杂配置简化](design/setting-editors.md) | 写入范围、按键与应用例外、组合规则和下一批可简化的操作 |
| [设计规范与宿主贴合草图](design/README.md) | 石墨灰日夜主题、macOS/Windows/Linux 宿主基线与通用组件规范 |
| [产品定义与约束](product-definition.md) | 已确认决策、范围、非目标、验收要求和待定事项 |
| [页面蓝图](product-blueprint.md) | 五个业务主 Tab、共用上下文、词典分类、插件状态与操作 |
| [配置备份与回滚](configuration-backup-restore.md) | 初始版本、历史快照、配置包导入导出、回滚差异及自动模式协调 |
| [多端同步业务规则](multi-device-sync.md) | 同步入口、同步范围、合并覆盖、学习词库及阶段验收 |
| [个人配置与词库多端同步调研](multi-device-sync-research.md) | Rime 原生同步、iCloud Drive 与 WebDAV、合并覆盖策略和验证路线 |
| [自动部署与成本](auto-deployment.md) | 开关语义、触发合并、会话影响、增量编译边界及待测指标 |
| [交互与编辑生命周期](interaction-and-editing.md) | 配置树、交叉入口、未设置/只读样式、全局工具和文件策略 |
| [配置目录与呈现](configuration-presentation.md) | 配置描述模型、共用控件、草稿与有效值、完整覆盖口径 |
| [资源管理](resource-management.md) | plum / CLI 能力、格式、安装与安全移除、归属及恢复 |
| [软件架构](software-architecture.md) | Rust 核心、隔离验证、平台 adapter、任务事务与权限 |
| [平台适配](platform-adapters.md) | Squirrel / Weasel / Fcitx5 / IBus 的真实路径、部署与能力边界 |
| [文档检查记录](validation/design-docs-check.json) | 本轮链接、CSV、代码围栏及文件摘要检查；不代表应用运行验证 |

## 文档维护约定

业务逻辑调整时，**同一次变更同步所有受影响的文档、HTML 交互稿和验收记录**。当前规则以相应业务文档为准。历史评审只记录当时状态，不能作为新版本操作入口的依据。

| 改动内容 | 一起核对 |
| --- | --- |
| 目标、范围、入口和文案 | 产品定义、页面蓝图、交互稿、交接说明与项目首页中受影响的使用说明 |
| 设置项、取值和作用域 | 字段目录、取值表、配置呈现、编辑器说明与 HTML 内嵌数据 |
| 编辑、自动部署、备份与恢复 | 编辑生命周期、对应业务规则、架构状态与异常验收 |
| 平台能力、资源和版本探测 | 平台适配、资源管理、软件架构、组件版本页的版本证据和链接 |
| 快捷键、焦点与显示状态 | 命令实现、设置快捷键清单、设计规范、按键编辑器与已部署快照验收 |

提交前检查失效链接、过时承诺、菜单名称、演示与实际能力边界。涉及交互时在本轮评审记录保留可复核路径、版本指纹和未验证部分。

从项目根目录执行 `python3 docs/validation/check-docs.py`，检查当前交付与报告是否一致。核对业务语义及交互后，执行 `python3 docs/validation/check-docs.py --write` 更新[静态检查报告](validation/design-docs-check.json)。[检查脚本](validation/check-docs.py)只验证可机械核对的关系，界面行为与实际平台能力仍需单独验收。

## 字段清单

| 清单 | 记录数 | 范围 | 机器可读文件 |
| --- | ---: | --- | --- |
| [引擎与词典](catalogs/engine-settings.md) | 179 | 164 条引擎、15 条词典记录；固定字段、命名空间模板及待核对项 | [engine-settings.csv](catalogs/engine-settings.csv) |
| [平台前端](catalogs/frontend-settings.md) | 150 | 鼠须管 55、小狼毫 81、Fcitx5 9、IBus 5 | [frontend-settings.csv](catalogs/frontend-settings.csv) |
| [扩展与方案图标](catalogs/extension-settings.md) | 28 | Lua、Octagram、Predict 参数/接入/资源及 Weasel 方案图标 | [extension-settings.csv](catalogs/extension-settings.csv) |
| 合并目录 | 357 | 保留来源目录及其原始核对状态 | [settings-inventory.csv](catalogs/settings-inventory.csv) |

**357 是目录记录数，不是独立设置数、功能开关数或覆盖率。** 父容器、子字段、动态路径、资源位置和交叉入口分别计行；同一路径也可能因不同接入动作出现多次。目录记录 ID 不直接等于运行时设置 ID；真正写入时按目标、作用域、配置路径和组件实例绑定，共享同一个值与草稿。

清单所列 `control` 是 GUI 呈现建议，不表示已有对应控件实现。150 条前端记录均具备结构化中文 `label`，与合并目录、字段说明及 HTML 目录保持一致。中文标题用于显示与搜索，配置写入仍使用原始路径和类型。

### 核对状态

- 引擎/词典：91 条 `verified`、86 条 `template`、2 条 `needs-review`。
- 前端：102 条 `known-field`、48 条 `open-template`。
- 扩展：15 条 `source-confirmed`、8 条 `integration-template`、4 条 `resource-location`、1 条 `core-cross-reference`。

这些状态表达源码核对或模板类别，不是端到端实现状态。`needs-review` 不得在 UI 中标成已验证可写；动态模板仍须绑定当前组件和目标版本。

### 完整覆盖的验收边界

1. 按正式声明支持的版本维护官方字段目录，包括用户未写入的可选项。
2. 对已安装的合法值、列表与映射提供通用编辑；无法安全表达时保真保留、只读解释，并计为编辑缺口。
3. 对首批方案/插件提供语义化适配。任意 Lua 脚本可读取私有 key，不能自动穷举未出现的隐藏字段。
4. 目标版本的可写配置补齐控件并通过实际保存/编译/部署验收后，才声明该版本的全配置编辑覆盖。

## 固定源码基线

以下是本轮研究快照，不代表已发布稳定版、最低兼容版本或用户机器的已安装能力。逐字段源码链接及消费位置见各清单。

| 仓库 | 固定提交 |
| --- | --- |
| librime | [d729270](https://github.com/rime/librime/tree/d7292702c7177d080fca037bb372146c5fb4df5b) |
| Squirrel | [822ed90](https://github.com/rime/squirrel/tree/822ed9069eb1a5f7895dde18dbfb383561cb1a05) |
| Weasel | [e019e31](https://github.com/rime/weasel/tree/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5) |
| Fcitx5-rime | [6ba1fa4](https://github.com/fcitx/fcitx5-rime/tree/6ba1fa41f281b89f8b2e5596816af5bba6171c3c) |
| IBus-rime | [57fba74](https://github.com/rime/ibus-rime/tree/57fba74724611b3c21e36656123fb62cf10b759c) |
| plum | [8ce787d](https://github.com/rime/plum/tree/8ce787dd7655d31d625d89d62d99a59b94cc7a64) |
| rime-cli / rime-plum | [788eef5](https://github.com/lotem/rime-cli/tree/788eef56e1ba609a31cfa04947542f5ba086ac62) |
| librime-lua | [e4f42df](https://github.com/hchunhui/librime-lua/tree/e4f42df4b6fe12c448926cf6d0a46fe594d92d9f) |
| librime-octagram | [57d18b9](https://github.com/lotem/librime-octagram/tree/57d18b9f58e5284bd891d559f6bdd16cf60341e9) |
| librime-predict | [920bd41](https://github.com/rime/librime-predict/tree/920bd41ebf6f9bf6855d14fbe80212e54e749791) |

字段清单阶段已核对源码及操作边界，本轮补充交互、文件策略、可选自动部署及配置版本管理；没有修改用户正在使用的输入法，也没有完成 Windows/Linux 联调、实际部署、沙盒分发或全字段运行验证。文档结构、CSV 和链接检查不能替代这些验收。

## 待确定而未伪装成结论的事项

最低系统版本和 Linux 环境、首次发行支持的前端/引擎/方案版本、草稿跨重启保留策略、备份保留期限、存量资源认领、共享依赖自动清理、前端升级集成、Slint 渲染器/许可/分发验收仍待完成。M6 已建立[量化性能预算](performance-budget.md)，各项实际表现仍需在最终候选包上验证。

现阶段建议先做真实配置读写与部署反馈的小闭环，再补全通用控件和安全资源管理；不从五个空壳页面开始判断产品已完成。
