# 平台前端配置目录

核对日期：2026-12-24。范围是平台前端，属于“全部配置 → 平台前端作用域”；“全部配置 → 当前方案作用域”使用引擎/方案目录。Rust + Slint 是既定技术。本表是产品字段基线，不代表这些控件已经实现，也不将上游开发分支等同用户安装版本。

## 版本与证据边界

- `rime/ibus-rime@57fba74724611b3c21e36656123fb62cf10b759c`；本地参考：`work/reference/frontends/rime_ibus-rime/`。
- `rime/weasel@e019e31f8b38b10c9a32f79285e07ea8eea6b7e5`；本地参考：`work/reference/frontends/rime_weasel/`。
- `rime/squirrel@822ed9069eb1a5f7895dde18dbfb383561cb1a05`；本地参考：`work/reference/frontends/rime_squirrel/`。
- `lotem/rime-cli@788eef56e1ba609a31cfa04947542f5ba086ac62`；本地参考：`work/reference/frontends/lotem_rime-cli/`。
- `fcitx/fcitx5-rime@6ba1fa41f281b89f8b2e5596816af5bba6171c3c`；本地参考：`work/reference/frontends/fcitx_fcitx5-rime/`。

各行来源固定提交；“已确认”仅指源码存在，不声称首次出现版本或全历史兼容。`config_version` 是配置修订标记，不是前端安装版本，不供普通用户修改。CSV 的 `known-field` 表示确定字段，`open-template` 表示主题、应用 ID 等开放映射，不是枚举完的有限字段集合。源码和 YAML 有差异时以读取实现为依据，再由目标版本能力门控。未覆盖的第三方/未来键进入通用类型树并保留原值，不标注为“已验证支持”。

## 展示与写入规则

- 同一个设置只有一个数据模型；常用设置只是收藏视图，全部配置共用状态。
- 已知字段显示中文名、原始路径、说明、继承/覆盖状态、当前有效值与待保存值，支持重置为继承。缺失键不能直接当 false、0 或空字符串。
- 前端 YAML 修改写到相应 `*.custom.yaml` 的 `patch`；来源文件、编译结果与用户覆盖分开显示。Fcitx `conf/rime.conf` 走 Fcitx 配置接口，不能套 YAML patch。
- 字体、颜色、快捷键是 Slint 组合控件的产品要求，不假定框架内建完整选择器。数字控件保留单位、负数和特殊零值语义，不能统一限制非负。
- 主题预览是示意，不承诺 Slint 与 AppKit/DirectWrite/Fcitx/桌面 Shell 像素一致。软件本身采用亮色，不限制用户给输入法配置深色候选窗。
- 未知字段提供类型化标量、列表、映射编辑；最多只读 YAML 预览，不引入代码编辑器。能保存未知字段不代表了解其语义。

## 平台范围

| 前端 | 设置载体 | 特别注意 |
|---|---|---|
| Squirrel | `squirrel.yaml` / `squirrel.custom.yaml` | 当前源码已删除旧 `style/horizontal`；用 `candidate_list_layout`。不要给 Windows 写鼠须管专属参数 |
| Weasel | `weasel.yaml` / `weasel.custom.yaml` | 官方默认文件实际位于仓库 `output/data/weasel.yaml`；布局在 `style/layout/`，键及颜色集合与 macOS 不同 |
| Fcitx5-rime | `conf/rime.conf` 与 Rime 目录 `fcitx5.yaml` | 候选窗字体、主题、间距通常属于 Classic UI/桌面 UI，不属于 Rime 插件 YAML；应引导原生配置工具，或另建经过验证的 UI adapter |
| IBus-Rime | `ibus_rime.yaml` / `ibus_rime.custom.yaml` | 核对源码只有下列五项样式读取；桌面 Shell 候选窗主题不冒充 Rime 设置 |

## 字段矩阵

完整可处理清单为 [frontend-settings.csv](frontend-settings.csv)。下表逐项呈现相同记录；类型与控件是设计建议，来源是事实证据。路径省略所属文件时，以平台范围表确定。

| 平台 | 中文标题 | 路径 / 模板 | 类型 | Slint 呈现 | 说明与来源 |
|---|---|---|---|---|---|
| Squirrel | 候选列表排列 | `style/candidate_list_layout` | enum | ComboBox | 枚举：candidate_list_layout=stacked/linear；text_orientation=horizontal/vertical；status_message_type=long/short/mix [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 文字方向 | `style/text_orientation` | enum | ComboBox | 枚举：candidate_list_layout=stacked/linear；text_orientation=horizontal/vertical；status_message_type=long/short/mix [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 行内预编辑 | `style/inline_preedit` | boolean | CheckBox |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 行内候选 | `style/inline_candidate` | boolean | CheckBox |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 半透明背景 | `style/translucency` | boolean | CheckBox |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 高亮与背景互斥绘制 | `style/mutual_exclusive` | boolean | CheckBox |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 记忆候选窗大小 | `style/memorize_size` | boolean | CheckBox |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 显示翻页标记 | `style/show_paging` | boolean | CheckBox |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 状态消息类型 | `style/status_message_type` | enum | ComboBox | 枚举：candidate_list_layout=stacked/linear；text_orientation=horizontal/vertical；status_message_type=long/short/mix [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 候选显示格式 | `style/candidate_format` | string | LineEdit |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 窗口不透明度 | `style/alpha` | number | 数字输入 |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 窗口圆角 | `style/corner_radius` | number | 数字输入 |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 选中区域圆角 | `style/hilited_corner_radius` | number | 数字输入 |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 周边额外扩展 | `style/surrounding_extra_expansion` | number | 数字输入 |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 垂直边距 | `style/border_height` | number | 数字输入 |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 边框宽度 | `style/border_width` | number | 数字输入 |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 行间距 | `style/line_spacing` | number | 数字输入 |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 元素间距 | `style/spacing` | number | 数字输入 |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 基线偏移 | `style/base_offset` | number | 数字输入 |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 阴影大小 | `style/shadow_size` | number | 数字输入 |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 候选字体 | `style/font_face` | string | 字体选择 + LineEdit |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 候选字号 | `style/font_point` | number | 数字输入 |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 标签字体 | `style/label_font_face` | string | 字体选择 + LineEdit |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 标签字号 | `style/label_font_point` | number | 数字输入 |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 注释字体 | `style/comment_font_face` | string | 字体选择 + LineEdit |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 注释字号 | `style/comment_font_point` | number | 数字输入 |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 预编辑字体 | `style/preedit_font_face` | string | 字体选择 + LineEdit |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 预编辑字号 | `style/preedit_font_point` | number | 数字输入 |  [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209) |
| Squirrel | 键盘布局 | `keyboard_layout` | string | 可输入 ComboBox | last/default/键盘布局标识 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/data/squirrel.yaml#L10) |
| Squirrel | 并击时间窗口 | `chord_duration` | number | 数字输入 | 单位秒 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/data/squirrel.yaml#L13) |
| Squirrel | 通知显示条件 | `show_notifications_when` | enum | ComboBox | always/never/appropriate [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/data/squirrel.yaml#L16) |
| Squirrel | 显示状态图标 | `status_icon/show` | boolean | CheckBox | 当前提交存在，不推断旧发布版支持 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/data/squirrel.yaml#L25) |
| Squirrel | 日间候选主题 | `style/color_scheme` | string | 主题选择 | native 或预设主题 ID [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/data/squirrel.yaml#L28) |
| Squirrel | 夜间候选主题 | `style/color_scheme_dark` | string | 主题选择 | 可选，跟随系统深浅色 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/data/squirrel.yaml#L31) |
| Squirrel | 按应用覆盖选项 | `app_options/{bundle_id}/{option}` | boolean | 应用列表 + 开关 | 动态选项名；macOS bundle ID，不是 exe 名 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/data/squirrel.yaml#L393) |
| Squirrel | 强调文字颜色 | `preset_color_schemes/{theme}/accent_text_color` | color | 颜色选择 + 原始色值 | 按 Squirrel 色值编码读写，不直接写 CSS 色串 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L246) |
| Squirrel | 背景颜色 | `preset_color_schemes/{theme}/back_color` | color | 颜色选择 + 原始色值 | 按 Squirrel 色值编码读写，不直接写 CSS 色串 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L246) |
| Squirrel | 边框颜色 | `preset_color_schemes/{theme}/border_color` | color | 颜色选择 + 原始色值 | 按 Squirrel 色值编码读写，不直接写 CSS 色串 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L246) |
| Squirrel | 候选背景颜色 | `preset_color_schemes/{theme}/candidate_back_color` | color | 颜色选择 + 原始色值 | 按 Squirrel 色值编码读写，不直接写 CSS 色串 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L246) |
| Squirrel | 候选文字颜色 | `preset_color_schemes/{theme}/candidate_text_color` | color | 颜色选择 + 原始色值 | 按 Squirrel 色值编码读写，不直接写 CSS 色串 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L246) |
| Squirrel | 注释文字颜色 | `preset_color_schemes/{theme}/comment_text_color` | color | 颜色选择 + 原始色值 | 按 Squirrel 色值编码读写，不直接写 CSS 色串 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L246) |
| Squirrel | 高亮预编辑背景 | `preset_color_schemes/{theme}/hilited_back_color` | color | 颜色选择 + 原始色值 | 按 Squirrel 色值编码读写，不直接写 CSS 色串 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L246) |
| Squirrel | 选中候选背景 | `preset_color_schemes/{theme}/hilited_candidate_back_color` | color | 颜色选择 + 原始色值 | 按 Squirrel 色值编码读写，不直接写 CSS 色串 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L246) |
| Squirrel | 选中候选标签颜色 | `preset_color_schemes/{theme}/hilited_candidate_label_color` | color | 颜色选择 + 原始色值 | 按 Squirrel 色值编码读写，不直接写 CSS 色串 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L246) |
| Squirrel | 选中候选文字颜色 | `preset_color_schemes/{theme}/hilited_candidate_text_color` | color | 颜色选择 + 原始色值 | 按 Squirrel 色值编码读写，不直接写 CSS 色串 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L246) |
| Squirrel | 选中注释颜色 | `preset_color_schemes/{theme}/hilited_comment_text_color` | color | 颜色选择 + 原始色值 | 按 Squirrel 色值编码读写，不直接写 CSS 色串 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L246) |
| Squirrel | 高亮预编辑文字 | `preset_color_schemes/{theme}/hilited_text_color` | color | 颜色选择 + 原始色值 | 按 Squirrel 色值编码读写，不直接写 CSS 色串 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L246) |
| Squirrel | 标签颜色 | `preset_color_schemes/{theme}/label_color` | color | 颜色选择 + 原始色值 | 按 Squirrel 色值编码读写，不直接写 CSS 色串 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L246) |
| Squirrel | 预编辑背景颜色 | `preset_color_schemes/{theme}/preedit_back_color` | color | 颜色选择 + 原始色值 | 按 Squirrel 色值编码读写，不直接写 CSS 色串 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L246) |
| Squirrel | 预编辑文字颜色 | `preset_color_schemes/{theme}/text_color` | color | 颜色选择 + 原始色值 | 按 Squirrel 色值编码读写，不直接写 CSS 色串 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L246) |
| Squirrel | 警告文字颜色 | `preset_color_schemes/{theme}/warning_text_color` | color | 颜色选择 + 原始色值 | 按 Squirrel 色值编码读写，不直接写 CSS 色串 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L246) |
| Squirrel | 主题名称 | `preset_color_schemes/{theme}/name` | string | LineEdit | 主题显示名 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L242) |
| Squirrel | 主题作者 | `preset_color_schemes/{theme}/author` | string | LineEdit | 作者元数据 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L242) |
| Squirrel | 颜色空间 | `preset_color_schemes/{theme}/color_space` | enum | ComboBox | srgb/display_p3 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L242) |
| Squirrel | 主题样式覆盖 | `preset_color_schemes/{theme}/{style_override}` | typed | 按字段类型表单 | 只开放源码主题分支实际读取的覆盖项；不假设所有 style 键都能移入主题 [源码](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L242) |
| Weasel | 字体抗锯齿方式 | `style/antialias_mode` | enum | ComboBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 西文提示跟随光标 | `style/ascii_tip_follow_cursor` | boolean | CheckBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 候选缩略长度 | `style/candidate_abbreviate_length` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 点击捕获行为 | `style/click_to_capture` | boolean | CheckBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 日间候选主题 | `style/color_scheme` | string | LineEdit |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 夜间候选主题 | `style/color_scheme_dark` | string | LineEdit |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 注释字体 | `style/comment_font_face` | string | 字体选择 + LineEdit |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 注释字号 | `style/comment_font_point` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 显示托盘图标 | `style/display_tray_icon` | boolean | CheckBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 增强候选窗定位 | `style/enhanced_position` | boolean | CheckBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 候选字体 | `style/font_face` | string | 字体选择 + LineEdit |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 候选字号 | `style/font_point` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 全屏候选窗 | `style/fullscreen` | boolean | CheckBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 横向候选列表 | `style/horizontal` | boolean | CheckBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 鼠标悬停行为 | `style/hover_type` | enum | ComboBox | none/semi_hilite/hilite；默认 YAML 注释 semi_light 是拼写偏差，以源码为准 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 行内预编辑 | `style/inline_preedit` | boolean | CheckBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 标签字体 | `style/label_font_face` | string | 字体选择 + LineEdit |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 标签字号 | `style/label_font_point` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 标签显示格式 | `style/label_format` | string | LineEdit |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 布局对齐方式 | `style/layout/align_type` | enum | ComboBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 字体基线 | `style/layout/baseline` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 候选窗边框宽度 | `style/layout/border` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 候选窗边框宽度兼容字段 | `style/layout/border_width` | integer | SpinBox | 兼容别名；与主字段冲突时必须显示实际优先级 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 候选间距 | `style/layout/candidate_spacing` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 候选窗圆角 | `style/layout/corner_radius` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 选中区域内边距兼容字段 | `style/layout/hilite_padding` | integer | SpinBox | 兼容别名；与主字段冲突时必须显示实际优先级 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 选中区域水平内边距 | `style/layout/hilite_padding_x` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 选中区域垂直内边距 | `style/layout/hilite_padding_y` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 选中区域间距 | `style/layout/hilite_spacing` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 选中区域圆角 | `style/layout/hilited_corner_radius` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 布局行间距 | `style/layout/linespacing` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 水平外边距 | `style/layout/margin_x` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 垂直外边距 | `style/layout/margin_y` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 最大高度 | `style/layout/max_height` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 最大宽度 | `style/layout/max_width` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 最小高度 | `style/layout/min_height` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 最小宽度 | `style/layout/min_width` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 候选窗圆角兼容字段 | `style/layout/round_corner` | integer | SpinBox | 兼容别名；与主字段冲突时必须显示实际优先级 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 阴影水平偏移 | `style/layout/shadow_offset_x` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 阴影垂直偏移 | `style/layout/shadow_offset_y` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 阴影半径 | `style/layout/shadow_radius` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 元素间距 | `style/layout/spacing` | integer | SpinBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 布局类型 | `style/layout/type` | enum | ComboBox | vertical/horizontal/vertical_text 及对应 +fullscreen；旧键并存时显示冲突 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 选中标记文本 | `style/mark_text` | string | LineEdit |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 滚轮翻页 | `style/paging_on_scroll` | boolean | CheckBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 预编辑呈现方式 | `style/preedit_type` | enum | ComboBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 文字方向 | `style/text_orientation` | enum | ComboBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 竖排自动反向 | `style/vertical_auto_reverse` | boolean | CheckBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 竖排从右到左 | `style/vertical_right_to_left` | boolean | CheckBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 文字竖排 | `style/vertical_text` | boolean | CheckBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 竖排文字从左到右 | `style/vertical_text_left_to_right` | boolean | CheckBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 竖排文字换行 | `style/vertical_text_with_wrap` | boolean | CheckBox |  [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120) |
| Weasel | 全局西文状态 | `global_ascii` | boolean | CheckBox | 全局 ASCII 状态 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1090) |
| Weasel | 显示通知 | `show_notifications` | boolean  /  string[] | 开关 + 多选列表 | 支持布尔或按通知选项名列表 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1090) |
| Weasel | 通知显示时长 | `show_notifications_time` | integer | SpinBox | 毫秒 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1090) |
| Weasel | 按应用覆盖选项 | `app_options/{exe_name}/{option}` | boolean | 应用列表 + 开关 | 可执行文件名；不是 macOS bundle ID [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1090) |
| Weasel | 背景颜色 | `preset_color_schemes/{theme}/back_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 窗口阴影颜色 | `preset_color_schemes/{theme}/shadow_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 上一页标记颜色 | `preset_color_schemes/{theme}/prevpage_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 下一页标记颜色 | `preset_color_schemes/{theme}/nextpage_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 预编辑文字颜色 | `preset_color_schemes/{theme}/text_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 候选文字颜色 | `preset_color_schemes/{theme}/candidate_text_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 候选背景颜色 | `preset_color_schemes/{theme}/candidate_back_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 边框颜色 | `preset_color_schemes/{theme}/border_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 高亮预编辑文字 | `preset_color_schemes/{theme}/hilited_text_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 高亮预编辑背景 | `preset_color_schemes/{theme}/hilited_back_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 选中候选文字颜色 | `preset_color_schemes/{theme}/hilited_candidate_text_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 选中候选背景 | `preset_color_schemes/{theme}/hilited_candidate_back_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 选中候选阴影颜色 | `preset_color_schemes/{theme}/hilited_candidate_shadow_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 高亮区域阴影颜色 | `preset_color_schemes/{theme}/hilited_shadow_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 候选阴影颜色 | `preset_color_schemes/{theme}/candidate_shadow_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 候选边框颜色 | `preset_color_schemes/{theme}/candidate_border_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 选中候选边框颜色 | `preset_color_schemes/{theme}/hilited_candidate_border_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 标签颜色 | `preset_color_schemes/{theme}/label_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 高亮标签颜色 | `preset_color_schemes/{theme}/hilited_label_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 注释文字颜色 | `preset_color_schemes/{theme}/comment_text_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 选中注释颜色 | `preset_color_schemes/{theme}/hilited_comment_text_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 选中标记颜色 | `preset_color_schemes/{theme}/hilited_mark_color` | color | 颜色选择 + 原始色值 | 按 color_format 处理通道顺序；与 Squirrel 键集合不同 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/include/WeaselStyleColor.h#L108) |
| Weasel | 主题名称 | `preset_color_schemes/{theme}/name` | string | LineEdit | 显示名 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1355) |
| Weasel | 主题作者 | `preset_color_schemes/{theme}/author` | string | LineEdit | 作者元数据 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1355) |
| Weasel | 颜色格式 | `preset_color_schemes/{theme}/color_format` | enum | ComboBox | abgr/argb/rgba；具体版本门控 [源码](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1355) |
| Fcitx5 | 预编辑模式 | `conf/rime.conf:PreeditMode` | enum | ComboBox | Fcitx INI/配置 API，非 Rime YAML；No/ComposingText/CommitPreview [源码](https://github.com/fcitx/fcitx5-rime/blob/6ba1fa41f281b89f8b2e5596816af5bba6171c3c/src/rimeengine.h#L80) |
| Fcitx5 | 输入状态策略 | `conf/rime.conf:InputState` | enum | ComboBox | Fcitx INI/配置 API，非 Rime YAML；FollowGlobalConfig/All/Program/No [源码](https://github.com/fcitx/fcitx5-rime/blob/6ba1fa41f281b89f8b2e5596816af5bba6171c3c/src/rimeengine.h#L80) |
| Fcitx5 | 预编辑光标位于开头 | `conf/rime.conf:PreeditCursorPositionAtBeginning` | boolean | CheckBox | Fcitx INI/配置 API，非 Rime YAML；嵌入预编辑光标固定在开头 [源码](https://github.com/fcitx/fcitx5-rime/blob/6ba1fa41f281b89f8b2e5596816af5bba6171c3c/src/rimeengine.h#L80) |
| Fcitx5 | 切换输入法行为 | `conf/rime.conf:SwitchInputMethodBehavior` | enum | ComboBox | Fcitx INI/配置 API，非 Rime YAML；Clear/CommitRawInput/CommitComposingText/CommitCommitPreview [源码](https://github.com/fcitx/fcitx5-rime/blob/6ba1fa41f281b89f8b2e5596816af5bba6171c3c/src/rimeengine.h#L80) |
| Fcitx5 | 重新部署快捷键 | `conf/rime.conf:Deploy` | key[] | 快捷键列表 | Fcitx INI/配置 API，非 Rime YAML；部署快捷键 [源码](https://github.com/fcitx/fcitx5-rime/blob/6ba1fa41f281b89f8b2e5596816af5bba6171c3c/src/rimeengine.h#L80) |
| Fcitx5 | 同步快捷键 | `conf/rime.conf:Synchronize` | key[] | 快捷键列表 | Fcitx INI/配置 API，非 Rime YAML；同步快捷键 [源码](https://github.com/fcitx/fcitx5-rime/blob/6ba1fa41f281b89f8b2e5596816af5bba6171c3c/src/rimeengine.h#L80) |
| Fcitx5 | 从方案读取西文模式名称 | `conf/rime.conf:LatinModeNameFromSchema` | boolean | CheckBox | Fcitx INI/配置 API，非 Rime YAML；拉丁模式名称来自方案 [源码](https://github.com/fcitx/fcitx5-rime/blob/6ba1fa41f281b89f8b2e5596816af5bba6171c3c/src/rimeengine.h#L80) |
| Fcitx5 | 打开用户数据目录 | `conf/rime.conf:UserDataDir` | action | 打开目录按钮 | Fcitx INI/配置 API，非 Rime YAML；ExternalOption，是打开目录操作，不是可更改目录设置 [源码](https://github.com/fcitx/fcitx5-rime/blob/6ba1fa41f281b89f8b2e5596816af5bba6171c3c/src/rimeengine.h#L80) |
| Fcitx5 | 按应用覆盖选项 | `fcitx5.yaml:app_options/{app_id}/{option}` | boolean | 应用列表 + 开关 | app_id 来自 Fcitx 输入上下文；X11/Wayland 标识差异待实机验证 [源码](https://github.com/fcitx/fcitx5-rime/blob/6ba1fa41f281b89f8b2e5596816af5bba6171c3c/src/rimeengine.cpp#L66) |
| IBus | 横向候选列表 | `style/horizontal` | boolean | CheckBox | ibus_rime.yaml；横向候选；缺省可使用系统方向 [源码](https://github.com/rime/ibus-rime/blob/57fba74724611b3c21e36656123fb62cf10b759c/rime_settings.c#L19) |
| IBus | 行内预编辑 | `style/inline_preedit` | boolean | CheckBox | ibus_rime.yaml；预编辑嵌入输入框 [源码](https://github.com/rime/ibus-rime/blob/57fba74724611b3c21e36656123fb62cf10b759c/rime_settings.c#L19) |
| IBus | 预编辑样式 | `style/preedit_style` | enum | ComboBox | ibus_rime.yaml；composition/preview [源码](https://github.com/rime/ibus-rime/blob/57fba74724611b3c21e36656123fb62cf10b759c/rime_settings.c#L19) |
| IBus | 光标类型 | `style/cursor_type` | enum | ComboBox | ibus_rime.yaml；insert/select [源码](https://github.com/rime/ibus-rime/blob/57fba74724611b3c21e36656123fb62cf10b759c/rime_settings.c#L19) |
| IBus | 状态提示 | `style/status_hint` | boolean | CheckBox | ibus_rime.yaml；光标处状态提示 [源码](https://github.com/rime/ibus-rime/blob/57fba74724611b3c21e36656123fb62cf10b759c/rime_settings.c#L19) |

## 必须单独校验的差异

1. Squirrel 当前支持 `style/status_message_type=long/short/mix`，此键不在默认 YAML，但在源码读取。`accent_text_color`、`warning_text_color` 同样需要目标版本门控。
2. Weasel 默认 YAML 的 `hover_type` 注释写 `semi_light`，实现接受 `semi_hilite`，目录按实现。`layout/type` 与 `horizontal/fullscreen/vertical_text` 共存，不能盲目建立多个互相覆盖的独立开关。
3. 颜色在两端都不能统一当 CSS `#RRGGBBAA`；解析/序列化跟随目标前端版本和色彩格式，保存前后须 round-trip 测试。Squirrel 的 `hilited_candidate_label_color` 和 Weasel 的 `hilited_label_color` 不是同一原始键。
4. Fcitx `UserDataDir` 是按钮操作，不是目录修改字段。应用选项写 `fcitx5.custom.yaml`；Fcitx 框架快捷键与 Rime `key_binder` 应分区呈现。
5. IBus 默认 YAML 值与源码 fallback 不完全相同（如 preedit_style、status_hint）；界面显示部署有效值，不能只从源码 fallback 生成“默认”。

## 后续验收

每个前端至少验证一个发布版本和一个旧版本；不同缩放/字体/Wayland-X11 环境单列。目录覆盖率以固定版本源码配置读取点和动态模板为分母，不以“默认 YAML 有多少行”作为完整性证据。新增参数需补来源、类型、版本适用性、写入位置及保存—部署—读取验证后才标已支持。
