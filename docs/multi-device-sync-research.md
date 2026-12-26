# 个人配置与词库多端同步调研

调研日期 2026-12-25。本文记录上游行为、存储渠道和产品建议。当前项目的同步相关能力见 [资源管理](resource-management.md)、[配置备份与回滚](configuration-backup-restore.md) 和 [M5 验收记录](validation/m5.md)。

## 建议方向

多端同步从左下角独立的「同步」入口进入，与「备份」平级。备份承担本机版本保存与恢复，同步承担设备间连接与版本交换。首批连接类型采用「同步文件夹」和「WebDAV」。前者覆盖普通目录、iCloud Drive，以及已经由用户配置好同步的其他文件夹。后者覆盖可从三平台访问的远程服务器和局域网 NAS。两类连接使用相同的数据格式和差异预览。当前产品设计见 [多端同步业务规则](multi-device-sync.md)。

配置默认按上次共同基线合并。双方修改同一字段时，允许逐项保留本机值或采用选定设备的值。亦可明确选择以某一端的版本覆盖**选中且受管的配置范围**。学习词库单独开关，先提供 Rime 兼容的快照合并。精确替换学习库需单独验证独占访问和可恢复性。

## 1. 原生同步的复用边界

| 项目 | 固定版本源码所示行为 | 对 GUI 的影响 |
| --- | --- | --- |
| 鼠须管动作 | Squirrel 1.1.2 的 `--sync` 发送分布式通知。鼠须管接收后调用 `sync_user_data()`。librime 1.16.0 清理输入会话，调度安装信息更新、配置备份和用户词典同步 | 可以接入原生动作。命令退出只能记录请求已发出，实际任务和上传分别核对。需要提醒正在进行的组合输入可能受影响。 [鼠须管通知入口](https://github.com/rime/squirrel/blob/876adebaf2f612951dcdca8a591de65401222b9a/sources/Main.swift#L80-L82)、[引擎同步入口](https://github.com/rime/librime/blob/a251145d3aafa33871824a40bbec04c966bd8b56/src/rime_api_impl.h#L138-L145) |
| `sync_dir` 与设备身份 | 从 `installation.yaml` 读取同步目录和 `installation_id`。快照写入 `<sync_dir>/<installation_id>/`。同一目录内各安装应使用不同标识 | 将现有安装标识和绝对路径视为设备本地数据。已有原生同步目录可识别和预览，变更位置前需要处理旧快照和路径权限。 [安装信息读取](https://github.com/rime/librime/blob/a251145d3aafa33871824a40bbec04c966bd8b56/src/rime/lever/deployment_tasks.cc#L93-L144)、[设备目录计算](https://github.com/rime/librime/blob/a251145d3aafa33871824a40bbec04c966bd8b56/src/rime/deployer.cc#L150-L152)、[项目隔离实验](validation/m3.md) |
| 配置备份 | `backup_config_files` 控制配置备份。引擎复制用户目录顶层符合条件的 `.yaml` 和 `.txt`，跳过带 `customization` 标记的部分生成副本 | 原生动作可以产出配置备份。跨设备导入、键级合并和应用由 GUI 另行处理。同步范围应单独声明，尤其是子目录资源与本机路径。 [配置备份实现](https://github.com/rime/librime/blob/a251145d3aafa33871824a40bbec04c966bd8b56/src/rime/lever/deployment_tasks.cc#L527-L585) |
| 学习词库 | 枚举本机已有的用户词典，读取同步目录的直接子目录中同名 `.userdb.txt`，执行合并并重新备份本机词典 | 优先用兼容引擎处理快照。接收设备需要可用且相容的词典。对新设备缺失的方案或词典，先列出依赖。 [快照恢复](https://github.com/rime/librime/blob/a251145d3aafa33871824a40bbec04c966bd8b56/src/rime/lever/user_dict_manager.cc#L73-L105)、[同步与词典枚举](https://github.com/rime/librime/blob/a251145d3aafa33871824a40bbec04c966bd8b56/src/rime/lever/user_dict_manager.cc#L178-L223) |

`.userdb.txt` 除了词条和编码，还含原生学习值与数据库元数据。普通词典交换 TSV 导出词条、编码和提交次数，并跳过已删除记录。迁移学习状态时使用快照，人员可编辑的词条交换仍使用 TSV。原生合并按带符号提交计数的绝对值和衰减后的动态权重处理。同一词条的提交计数绝对值相等时保留本机记录，因此本机 `+5` 与另一端 `-5` 的合并结果取决于合并方向。首版应明确删除传播和重复导入的验证边界。 [快照格式](https://github.com/rime/librime/blob/a251145d3aafa33871824a40bbec04c966bd8b56/src/rime/dict/user_db.cc#L53-L139)、[合并实现](https://github.com/rime/librime/blob/a251145d3aafa33871824a40bbec04c966bd8b56/src/rime/dict/user_db.cc#L182-L238)、[删除与恢复输入](https://github.com/rime/librime/blob/a251145d3aafa33871824a40bbec04c966bd8b56/src/rime/dict/user_dictionary.cc#L442-L456)

四个前端已有可继续验证的原生入口。小狼毫 0.17.4 提供 `/sync`，部署器的同步分支等待维护线程退出，逐词典的执行结果仍需核对。Fcitx5-Rime 固定源码提供 `sync` 专用动作。IBus-Rime 1.5.0 提供同步菜单。GUI 应沿用 M5 的实例绑定和结果分层，并为实际版本分别验证调用和恢复。 [小狼毫命令](https://github.com/rime/weasel/blob/0.17.4/WeaselDeployer/WeaselDeployer.cpp#L93-L96)、[小狼毫执行](https://github.com/rime/weasel/blob/0.17.4/WeaselDeployer/Configurator.cpp#L198-L231)、[Fcitx5 动作](https://github.com/fcitx/fcitx5-rime/blob/6ba1fa41f281b89f8b2e5596816af5bba6171c3c/src/rimeengine.cpp#L357-L369)、[IBus 菜单](https://github.com/rime/ibus-rime/blob/1.5.0/rime_engine.c#L541-L550)

## 2. 存储渠道

| 渠道 | 三端可用性 | 适用场景与限制 |
| --- | --- | --- |
| 普通同步文件夹 | macOS、Windows、Linux 均可选本机可读写目录 | 两个独立目录可先验证同步逻辑。选择 NAS 挂载或第三方已同步目录时，端到端时效取决于对应服务。 |
| iCloud Drive 文件夹 | macOS 和已安装官方 iCloud 客户端的 Windows。Apple 当前设置页要求 Windows 11 或更新版本。Linux 可通过网页访问文件，官方设置页未列出 Linux 桌面同步客户端 | 连接时由用户选择文件夹。处理占位、未下载、离线和等待上传。本机写入成功时显示「已写入同步文件夹」，接收设备读到完整版本后再显示已发现。 [Apple 设置说明](https://support.apple.com/en-us/118443)、[macOS 文件状态](https://support.apple.com/en-ie/guide/mac-help/mchlc994344b/27/mac/27)、[Windows 保持下载](https://support.apple.com/guide/icloud-windows/keep-files-downloaded-icw8531ad6b7/icloud) |
| 远程 HTTPS WebDAV | GUI 可在三平台用同一协议连接兼容服务器 | 可接托管 Nextcloud、自建服务器或已授权远程访问的 NAS。需验证认证、目录创建、条件写入、配额和断网重试。 [Nextcloud WebDAV](https://docs.nextcloud.com/server/stable/developer_manual/client_apis/WebDAV/basic.html) |
| 局域网 HTTPS WebDAV | 三端在网络可达时使用同一 WebDAV 接入 | 可连接家庭 NAS。证书不受信、主机名不符和网络不可达各自提示。离开局域网后的可用性取决于用户的网络配置。 [Synology WebDAV](https://kb.synology.com/en-global/DSM/help/WebDAVServer/webdav_server) |
| 应用专属 CloudKit | 需要应用容器、认证及平台配置，有原生和 Web 接口 | 适合另行评估应用级 iCloud 服务。首批直接使用用户选择的 iCloud Drive 文件夹，先验证目录授权、占位和冲突。 [CloudKit 应用配置](https://developer.apple.com/documentation/cloudkit/enabling-cloudkit-in-your-app)、[CloudKit API Token](https://developer.apple.com/documentation/cloudkit/obtaining-an-api-token-for-an-icloud-container) |

同一同步空间使用一种连接。远程和局域网共用 WebDAV 设置页。若接入系统已同步文件夹，GUI 的工作范围是本机目录读写与版本校验。GUI 对 WebDAV 上传的成功判定也仅覆盖服务端已接收本次版本，另一台设备是否已应用由该设备的处理记录决定。

## 3. 同步范围和合并策略

| 数据范围 | 默认合并 | 覆盖边界 |
| --- | --- | --- |
| 通用配置及方案补丁 | 对已支持的可移植设置，用共同基线、本机保存值和选中版本做三方合并。仅一端变化时采用该变化，双方同改为同值时自动合并，同路径改成不同值时逐项确认 | 「采用选定版本」只替换预览里的受管项。缺失字段保持本机现状。删除必须由版本显式记录，并列在确认清单里。保留原注释和未知配置。 |
| 平台前端配置 | 鼠须管、小狼毫、Fcitx5、IBus 分开管理。相同前端和适用版本下可同步已验收字段 | 同一设置的跨平台映射需有明确契约。应用标识、字体、系统键位、本机路径默认留在设备上。 |
| 自定义短语及自制静态词典 | 短语用带编码的稳定标识。保留有业务意义的行顺序、权重及扩展列。静态词典先支持选定文件的版本比较和变更预览 | 只有用户明确选中的受管文件可按完整版本替换。未知表结构和解析失败时保留原样，由用户选择。 |
| 方案、插件与词库依赖 | 首先记录方案 ID、来源与版本或摘要，接收时提示缺失依赖 | 自动下载与安装走既有资源计划。原生二进制、模型和编译产物留给对应平台与资源管理流程。 |
| 个人学习词库 | 显式开启后，按相容的用户词典身份调用原生 `.userdb.txt` 合并，应用前为目标词典生成可读备份 | 首期只显示「合并学习数据」。未来若配置精确还原，必须独立校验关闭占用、独占访问、快照兼容性和还原后结果，并说明后续原生同步可能重新引入旧记录。 |

只有实际支持的字段进入同步计划。列表重排、`__include`、`__patch` 和列表索引语义由现有配置模型处理。无法安全定位的结构保留为文件级冲突。发生基础配置或引用依赖变化时，按接收端引擎重新试编译再提交。 [现有配置事务和平台边界](software-architecture.md)

首次连接时由用户选择「以本机建立同步空间」或「比较并合并已有数据」。缺少共同基线时预览差异并确认。日常可选择「合并」「采用选定版本到本机」和「发布本机选中配置」。发布生成一个新版本，各设备在下一次预览或执行时采用自己的应用规则。旧版本保持可恢复。

如果后续提供「以某台设备的学习数据重置所有设备」，还须验证如何隔离重置前的快照，要求离线设备重新确认基线。否则这些设备重新上线后仍可能把旧词合并回来。这个操作与「本机恢复某个快照」分开验收。

例如，两台设备从相同版本开始，一台调整每页候选数，另一台修改个人短语，可保留双方变更。若两台设备把同一处每页候选数改成不同值，预览显示共同基线与两边的值。用户按每个冲突选择后再保存和部署。鼠须管专属的候选窗外观在小狼毫上只显示为该设备的专属数据。

## 4. 轻量实现路径

**版本交换。** 同步空间登记独立的配置空间 ID 和设备 ID。每次发布生成不可变版本，记录版本格式、父版本、发布设备、数据范围、受管路径、文件大小和摘要。配置与学习词库分开提交。接收方必须等到本版声明的所有内容完整并通过校验。同步文件夹可用同目录临时文件和重命名提交本机版本，云端文件到达顺序由同步服务决定。发现并发版本就保留各分支，按共同基线处理。首期可省去所有设备都要更新的全局指针，避免共享文件夹的冲突副本覆盖发布记录。

**WebDAV 并发条件。** 创建不可变版本用 `If-None-Match: *`，同一请求可凭版本标识查重。如果以后更新可变指针，服务端需实测支持强 ETag 与 `If-Match`。收到 `412` 刷新版本并重新比较。为 `MOVE` 或 `LOCK` 单独验证能力，跨文件的完成以清单校验为准。 [HTTP 条件请求](https://www.rfc-editor.org/rfc/rfc9110.html#section-13.1.1)、[WebDAV MOVE 与 Overwrite](https://www.rfc-editor.org/rfc/rfc4918.html#section-9.9)

**本地应用。** 远端内容先进入临时目录并核对格式、依赖、路径和基线。配置继续使用 `ChangePlan`、`Store`、隔离试编译和现有部署协调。学习词库继续走前端或该版本的兼容工具，全程分别记录上传状态、本机实际写入状态和输入法生效证据。源文件或外部词库状态发生变化时重新预览。成功作用在本机后才推进应用基线，离线、锁占用和部分完成的任务保留恢复线索。 [现有配置备份](configuration-backup-restore.md)、[词库操作验收](validation/m4.md)

**原生兼容。** 已配置 Rime 原生同步的用户可先检测并预览其目录和快照，保留原生同步习惯。GUI 托管的同步空间使用独立目录。若后续提供原生同步桥接，显式选择交给原生引擎处理的词典及目录范围，并处理现有 `sync_dir`、`installation_id`、路径权限和两套写入任务重叠的问题。 [Rime 用户手册](https://github.com/rime/home/wiki/UserGuide#同步用戶資料)

**权限与数据最小化。** 初次启用展示将上传的配置和词库范围。学习词库单独授权，预检排除凭据、绝对路径、设备安装信息、日志和测试输入。用系统凭据存储保存 WebDAV 密码或应用密码，连接与日志做脱敏。下载端校验路径、文件大小、类型和依赖，源代码或安装脚本进入既有的资源审阅流程。HTTPS 校验证书。macOS 若采用沙盒发行，目录选取和持久授权纳入现有 N05 验收。 [Apple 沙盒文件访问](https://developer.apple.com/documentation/security/accessing-files-from-the-macos-app-sandbox)、[Windows Credential Locker](https://learn.microsoft.com/en-us/windows/apps/develop/security/credential-locker)、[Linux Secret Service](https://specifications.freedesktop.org/secret-service/latest/ch01.html)

## 5. 界面与验证顺序

- **同步**提供连接测试、同步范围、手动同步、历史和冲突。词库页可定位相应词典的同步详情，本地历史恢复由「备份与回滚」承载。
- 状态区分「已保存本机」「已写入同步文件夹」或「服务器已接收」「已发现完整版本」「待合并」「有冲突」「已应用」「等待部署」。后台自动模式放在手动闭环可靠后评估，首批确认覆盖仍由用户操作。
- **验证一**使用两个隔离配置目录和一个普通共享文件夹，验证同时离线修改、同键冲突、同值收敛、重播、显式删除、其他前端字段筛选、回滚和重新部署。再在两台使用相容前端的设备上核对 iCloud Drive 的离线、占位、上传延迟与冲突副本。
- **验证二**使用一台自建或局域网 HTTPS WebDAV 测试服务器，核对条件创建、冲突、同版本重试、未知上传结果、证书异常、中文路径、配额及半成品版本。用相同协议另测一个远程托管服务。
- **验证三**用相容的隔离学习词典验证多次合并、同名词典但编码不同、远端缺失方案、数据库锁、负计数删除与备份可读。真实前端产生的重载、配置生效和词频变化各自留存证据。

建议先做**手动同步的配置与短语闭环**，在普通目录上验证合并与覆盖，再接 iCloud Drive 和 WebDAV。并行验证学习词库的兼容性、锁和删除语义，条件满足后开放学习快照合并。远端条件更新、自动部署和后台调度随独立实测推进。
