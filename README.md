# Rime GUI

Rime GUI 是一款轻量的 [Rime（中州韵）](https://rime.im/) 图形化配置工具，适用于 Windows、macOS 和 Linux。你可以在一个窗口里管理输入方案、词库和扩展，调整候选菜单、快捷键和应用偏好，无需手写 YAML。

[快速上手](#快速上手) · [功能一览](#功能一览) · [参与贡献](CONTRIBUTING.md) · [MIT 许可证](LICENSE)

## 快速上手

请先安装并启用适合系统的 Rime 输入法。

| 系统 | 输入法 |
| --- | --- |
| Windows | [小狼毫 Weasel](https://github.com/rime/weasel) |
| macOS | [鼠须管 Squirrel](https://github.com/rime/squirrel) |
| Linux | [Fcitx5-Rime](https://github.com/fcitx/fcitx5-rime) 或 [IBus-Rime](https://github.com/rime/ibus-rime) |

### 只让明月拼音每页显示 7 个候选词

1. 打开 Rime GUI，确认要管理的输入法和用户目录，选中「明月拼音」。
2. 在「常用配置」中找到「每页候选数」，将写入范围选为「当前方案」，填入 `7`。
3. 打开「补丁预览」，确认改动只写入 `luna_pinyin.custom.yaml`。
4. 点击「应用并部署」。部署完成后，切换到明月拼音，在窗口底部的测试输入框中试打。

如果希望多个方案共用这项设置，选择「全局默认」。已经单独设置过候选数的方案会保留自己的值。

## 功能一览

| 功能 | 可以做什么 |
| --- | --- |
| 输入方案 | 安装、启用、排序或移除方案，查看依赖关系和受影响的文件。 |
| 词典与词库 | 管理方案词典和自定义短语，导入、导出个人学习词库。 |
| 插件与扩展 | 查看 Lua、Octagram 和 Predict 的支持情况，按需启用功能、安装脚本或模型，移除不再使用的资源。 |
| 常用配置 | 调整候选窗外观、标点和中英文切换方式，录制快捷键，为指定应用设置例外。 |
| 全部配置 | 按名称或配置路径搜索，查看选项含义、当前值和来源，分别调整全局、当前方案和平台前端的设置。 |

在「设置 → 关于 Rime GUI」中可以查看输入法、librime、插件和配方工具的版本、项目链接及常用快捷键。部分原生模块需要随输入法或系统软件包一起升级。

## 部署与恢复

- **先预览，再应用**。默认手动部署。开启「配置修改即部署」后，连续修改会合并处理，仍可手动重新部署。
- **迁移配置**。在「备份」中导出配置包，换机时导入并核对差异。个人学习词库默认不随配置包导出，请在「词典与词库」中单独迁移。
- **撤销已应用的改动**。打开「备份 → 版本管理与回滚」，选择历史备份。默认选中的初始版本保存了 Rime GUI 首次写入前的配置。

## 参与贡献

欢迎通过 GitHub Issues 反馈问题、分享使用场景，或提交 Pull Request 改进配置说明和平台支持。请先阅读[贡献指南](CONTRIBUTING.md)，分享日志或截图前请移除个人信息和输入记录。

## 相关项目与致谢

Rime GUI 是独立的社区项目。感谢以下项目及其贡献者。

- [Rime](https://github.com/rime/home) 社区提供丰富的输入方案和配置资源。[librime](https://github.com/rime/librime) 是各平台共用的核心输入引擎。
- [SCT](https://github.com/neolee/sct) 是面向鼠须管的图形化配置工具。Rime GUI 借鉴了 SCT 录制快捷键、成对设置翻页键和管理应用例外的方式。
- [东风破 Plum](https://github.com/rime/plum) 提供 Rime 配方目录，[rime-cli](https://github.com/lotem/rime-cli) 提供配方安装和管理工具。

## 许可证

Rime GUI 采用 [MIT 许可证](LICENSE)。第三方软件、输入方案、词典、脚本和模型各自遵循其原有许可。
