# 设置取值与含义

本清单与[字段目录](settings-inventory.csv)的 357 条记录逐项关联。可在 [HTML 交互稿](../design/index.html)的“组件规范 → 字段目录”按中文名称、路径、原值或 ID 检索。固定枚举显示中文名称、实际值与效果。列表、映射及联合类型使用专用编辑器，选项表描述其成员。

## 通用呈现规则

- 每个选项同时显示中文名称与实际值，选中后显示效果说明。未知现有值保持可见，未经用户选择不得替换。
- “未设置”表示没有本地配置且尚无已知有效值。“继承”表示没有本地覆盖、但已有确定的上游有效值，应显示该值及来源。恢复继承会删除本地覆盖。空字符串、false、0、空列表均为显式配置。
- 布尔项的 true/false 分别开启/关闭字段所描述的功能。字段涉及反义词时，保持原字段含义并补充句子，避免双重否定。
- 资源、主题、字体、组件、应用、数据库组件、option 名称属于动态候选。列表来自当前安装环境，允许保留自定义及当前不可用项。
- 数值须分别给出单位、约束与特殊值，不设置未经源码证明的通用最大值。

## 查阅方式

| 需求 | 入口 |
| --- | --- |
| 比较所有具体选项 | 下文的 34 组选项表，共 152 行，覆盖 21 个枚举类型记录，并补充其他字符串、动作映射和条件。相同动作可能在不同表分别出现 |
| 确认一个选项写在哪里 | [作用域与组合规则](../design/setting-editors.md) |
| 了解其他字段的输入类型与约束 | 下文“其余字段逐项呈现”按目录顺序列出 323 条记录。自由字符串、动态实例和资源标识没有固定选项全集 |

## 有限选项与开放枚举

### 清码策略 · engine-041

`speller/auto_clear` · string enum

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `auto` | 无候选即清空 | 本次按键处理后仍无候选时清空输入 |
| `manual` | 下次按键前清空 | 下一次有效输入前若仍无候选，先清空旧输入 |
| `max_length` | 达到码长才清空 | 下一次有效输入前，无候选且达到最大码长时清空 |

未设置时沿用上游配置或引擎默认行为。max_code_length 为 0 时，max_length 模式没有长度门槛。保留不认识的现有值。

依据 [engine-041 上游实现](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/speller.cc#L86-L100)。

### 转换提示范围 · engine-099

`<simplifier_ns>/tips` · string enum

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `all` | 所有转换提示 | 单字和词组转换均允许显示原文提示 |
| `char` | 仅单字提示 | 仅对单字转换显示原文提示 |
| `none` | 不显示提示 | 关闭转换原文提示 |

tips 优先于旧别名 tip。原配置使用哪个键就优先保留哪个，提示还受 show_in_comment 等字段影响。

依据 [engine-099 上游实现](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/simplifier.cc#L40-L54)。

### tips 旧别名 · engine-100

`<simplifier_ns>/tip` · string enum

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `all` | 所有转换提示 | 单字和词组转换均允许显示原文提示 |
| `char` | 仅单字提示 | 仅对单字转换显示原文提示 |
| `none` | 不显示提示 | 关闭转换原文提示 |

tips 的旧别名。勿新增相互冲突的两个键。

依据 [engine-100 上游实现](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/simplifier.cc#L42-L56)。

### 触发条件 · engine-122

`key_binder/bindings/@<index>/when` · string

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `always` | 始终 | 该条件不限制输入状态 |
| `composing` | 输入组合中 | 有正在输入或组合的内容时生效 |
| `has_menu` | 有候选菜单 | 当前存在候选列表时生效 |
| `paging` | 翻页状态 | 当前处于候选翻页状态时生效 |
| `predicting` | 预测状态 | 当前处于预测状态时生效，依赖已安装版本 |

自由文本或动态资源标识，保留空字符串与未设置的区别。predicting/paging/has_menu/composing/always；按目标版本提供

依据 [engine-122 上游实现](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/key_binder.cc#L171-L185)。

### 音节跳转位置 · engine-134

`navigator/syllable_jump_position` · string

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `before_delimiter` | 停在分隔符前 | 按音节跳转时停在音节分隔符之前 |
| `after_delimiter` | 停在分隔符后 | 按音节跳转时停在音节分隔符之后 |

开放字符串。仅 before_delimiter 被单独判断，其他值按 after_delimiter 处理，未知值仍须保留。

依据 [engine-134 上游实现](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/navigator.cc#L72-L86)。

### 未处理字符行为 · engine-130

`editor/char_handler` · string enum

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `direct_commit` | 直接上屏 | 处理到普通字符时直接提交字符 |
| `add_to_input` | 追加输入 | 普通字符加入当前输入编码 |
| `noop` | 不处理 | 由后续处理器决定普通字符的行为 |

依据 [engine-130 上游实现](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/editor.cc#L37-L51)。

### 词条排序方式 · dictionary-163

`sort` · string

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `by_weight` | 按词频排序 | 编译时按词条权重排序 |
| `original` | 保持原顺序 | 编译时保持源词典条目顺序 |

常用选项。保留未知字符串，编译后的实际行为由已安装引擎判断。

依据 [dictionary-163 上游实现](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/dict/dict_settings.cc#L54-L68)。

### 键盘布局 · squirrel.keyboard_layout

`keyboard_layout` · string

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `last` | 沿用上次布局 | 沿用最近使用的 ASCII 键盘布局 |
| `default` | ABC 键盘布局 | 固定使用 macOS 的 com.apple.keylayout.ABC 布局 |

也可填写 Apple 键盘布局 ID。输入短名称时会补上 `com.apple.keylayout.` 前缀，见[激活时的布局处理](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelInputController.swift#L169-L179)。

依据 [squirrel.keyboard_layout 上游实现](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/data/squirrel.yaml#L10)。

### 候选列表排列 · squirrel.style/candidate_list_layout

`style/candidate_list_layout` · enum

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `stacked` | 逐行排列 | 候选项在面板中按行堆叠 |
| `linear` | 单行排列 | 候选项在面板中连续排列 |

所选主题内的同名字段优先于全局外观设置。 [鼠须管主题布局读取](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L265-L268)

依据 [squirrel.style/candidate_list_layout 上游实现](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209)。

### 文字方向 · squirrel.style/text_orientation

`style/text_orientation` · enum

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `horizontal` | 横排文字 | 文字横向书写 |
| `vertical` | 竖排文字 | 文字竖向书写，需检查与布局设置的组合 |

所选主题内的同名字段优先于全局外观设置。 [鼠须管主题文字方向读取](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L265-L268)

依据 [squirrel.style/text_orientation 上游实现](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209)。

### 文字方向 · weasel.style/text_orientation

`style/text_orientation` · enum

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `horizontal` | 横排文字 | 文字横向书写 |
| `vertical` | 竖排文字 | 文字竖向书写，需检查与布局设置的组合 |

依据 [weasel.style/text_orientation 上游实现](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120)。

### 状态消息类型 · squirrel.style/status_message_type

`style/status_message_type` · enum

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `long` | 完整提示 | 显示完整状态文字 |
| `short` | 简短提示 | 优先短提示，无短提示则取长提示首字符 |
| `mix` | 自动选用 | 有短提示就显示短提示，否则显示完整提示 |

依据 [squirrel.style/status_message_type 上游实现](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L209)。

### 通知显示条件 · squirrel.show_notifications_when

`show_notifications_when` · enum

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `always` | 显示通知 | 允许显示部署等通知，仍受系统通知权限限制 |
| `never` | 关闭通知 | 关闭鼠须管通知 |
| `appropriate` | 适当显示 | 上游配置提供的取值，本快照与 always 同样启用通知 |

此版本只区分是否为 never。appropriate 与 always 均启用通知，见[鼠须管通知开关实现](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelApplicationDelegate.swift#L175)。

依据 [squirrel.show_notifications_when 上游实现](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/data/squirrel.yaml#L16)。

### 颜色空间 · squirrel.preset_color_schemes/{theme}/color_space

`preset_color_schemes/{theme}/color_space` · enum

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `srgb` | 标准色域 | 按 sRGB 解释主题颜色 |
| `display_p3` | 广色域 | 按 Display P3 解释主题颜色，依赖显示设备 |

依据 [squirrel.preset_color_schemes/{theme}/color_space 上游实现](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelTheme.swift#L242)。

### 字体抗锯齿方式 · weasel.style/antialias_mode

`style/antialias_mode` · enum

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `default` | 系统默认 | 使用 DirectWrite 默认抗锯齿模式 |
| `cleartype` | ClearType | 使用子像素抗锯齿，适用于常见液晶屏 |
| `grayscale` | 灰度抗锯齿 | 使用灰度平滑边缘 |
| `aliased` | 关闭抗锯齿 | 直接绘制像素边缘 |
| `force_dword` | 底层保留值 | 上游解析器接受的枚举上限标记，普通设置不推荐选择 |

force_dword 为底层上限标记，显示在兼容说明中，普通简化设置可隐藏，遇现有值须保留。

依据 [weasel.style/antialias_mode 上游实现](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120)。

### 鼠标悬停行为 · weasel.style/hover_type

`style/hover_type` · enum

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `none` | 无悬停高亮 | 鼠标悬停时不切换候选高亮 |
| `semi_hilite` | 半高亮 | 悬停时显示半高亮反馈 |
| `hilite` | 完整高亮 | 悬停时显示完整候选高亮 |

依据 [weasel.style/hover_type 上游实现](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120)。

### 布局对齐方式 · weasel.style/layout/align_type

`style/layout/align_type` · enum

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `top` | 顶部对齐 | 不同字号的候选内容按顶部对齐 |
| `center` | 居中对齐 | 不同字号的候选内容按中心对齐 |
| `bottom` | 底部对齐 | 不同字号的候选内容按底部对齐 |

依据 [weasel.style/layout/align_type 上游实现](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120)。

### 布局类型 · weasel.style/layout/type

`style/layout/type` · enum

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `vertical` | 纵向列表 | 候选逐行排列 |
| `horizontal` | 横向列表 | 候选横向排列 |
| `vertical_text` | 竖排文本 | 按竖排文字组织候选 |
| `vertical+fullscreen` | 全屏纵向 | 全屏显示纵向候选布局 |
| `horizontal+fullscreen` | 全屏横向 | 全屏显示横向候选布局 |
| `vertical_text+fullscreen` | 全屏竖排 | 全屏显示竖排文字布局 |

旧 horizontal、vertical_text、text_orientation 等与布局存在优先级关系。显示冲突后由业务布局控件成组调整。

依据 [weasel.style/layout/type 上游实现](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120)。

### 预编辑呈现方式 · weasel.style/preedit_type

`style/preedit_type` · enum

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `composition` | 当前编码 | 显示当前输入的组合编码 |
| `preview` | 提交预览 | 显示当前候选提交预览 |
| `preview_all` | 完整预览 | 显示包含未转换输入的完整预览 |

依据 [weasel.style/preedit_type 上游实现](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1120)。

### 颜色格式 · weasel.preset_color_schemes/{theme}/color_format

`preset_color_schemes/{theme}/color_format` · enum

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `abgr` | ABGR 通道 | 从高到低按透明、蓝、绿、红解释颜色 |
| `argb` | ARGB 通道 | 从高到低按透明、红、绿、蓝解释颜色 |
| `rgba` | RGBA 通道 | 从高到低按红、绿、蓝、透明解释颜色 |

依据 [weasel.preset_color_schemes/{theme}/color_format 上游实现](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1355)。

### 预编辑模式 · fcitx5.conf/rime.conf:PreeditMode

`conf/rime.conf:PreeditMode` · enum

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `No` | 不显示 | 应用内不显示预编辑文本 |
| `ComposingText` | 当前编码 | 向应用显示当前组合文本 |
| `CommitPreview` | 提交预览 | 向应用显示当前待提交候选 |

依据 [fcitx5.conf/rime.conf:PreeditMode 上游实现](https://github.com/fcitx/fcitx5-rime/blob/6ba1fa41f281b89f8b2e5596816af5bba6171c3c/src/rimeengine.h#L80)。

### 输入状态策略 · fcitx5.conf/rime.conf:InputState

`conf/rime.conf:InputState` · enum

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `FollowGlobalConfig` | 跟随 Fcitx | 沿用 Fcitx 全局输入状态共享策略 |
| `All` | 所有窗口共享 | 全部输入上下文共用状态 |
| `Program` | 同一程序共享 | 同一程序的输入上下文共享状态 |
| `No` | 各自独立 | 各输入上下文独立保存状态 |

依据 [fcitx5.conf/rime.conf:InputState 上游实现](https://github.com/fcitx/fcitx5-rime/blob/6ba1fa41f281b89f8b2e5596816af5bba6171c3c/src/rimeengine.h#L80)。

### 切换输入法行为 · fcitx5.conf/rime.conf:SwitchInputMethodBehavior

`conf/rime.conf:SwitchInputMethodBehavior` · enum

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `Clear` | 清空 | 切换输入法时丢弃未提交内容 |
| `CommitRawInput` | 提交原始输入 | 切换时提交原始编码 |
| `CommitComposingText` | 提交组合文本 | 切换时提交当前预编辑文本 |
| `CommitCommitPreview` | 提交候选预览 | 切换时提交预览候选 |

依据 [fcitx5.conf/rime.conf:SwitchInputMethodBehavior 上游实现](https://github.com/fcitx/fcitx5-rime/blob/6ba1fa41f281b89f8b2e5596816af5bba6171c3c/src/rimeengine.h#L80)。

### 预编辑样式 · ibus.style/preedit_style

`style/preedit_style` · enum

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `composition` | 当前编码 | 显示输入的组合编码 |
| `preview` | 提交预览 | 显示待提交候选预览 |

依据 [ibus.style/preedit_style 上游实现](https://github.com/rime/ibus-rime/blob/57fba74724611b3c21e36656123fb62cf10b759c/rime_settings.c#L19)。

### 光标类型 · ibus.style/cursor_type

`style/cursor_type` · enum

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `insert` | 插入光标 | 预编辑文本使用插入光标 |
| `select` | 选择光标 | 预编辑文本使用选择式光标 |

依据 [ibus.style/cursor_type 上游实现](https://github.com/rime/ibus-rime/blob/57fba74724611b3c21e36656123fb62cf10b759c/rime_settings.c#L19)。

### 中西文切换键动作 · engine-119

`ascii_composer/switch_key` · map<string,string>

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `inline_ascii` | 临时英文 | 保留当前输入并进入临时英文输入 |
| `commit_text` | 提交候选 | 先提交当前候选文字，再切换中英文 |
| `commit_code` | 提交编码 | 先提交原始输入编码，再切换中英文 |
| `clear` | 清空后切换 | 先清空未提交输入，再切换中英文 |
| `set_ascii_mode` | 切到英文 | 将 ASCII 模式设为开启 |
| `unset_ascii_mode` | 切到中文 | 将 ASCII 模式设为关闭 |
| `noop` | 不处理 | 取消该键在中英文切换器中的动作 |

这是按键→动作的映射，每个按键独立选择动作。Caps_Lock 选择 inline_ascii、set_ascii_mode 或 unset_ascii_mode 时，引擎会按 clear 处理。noop 在该源码快照中属于未识别动作的无操作结果。

依据 [engine-119 上游实现](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/ascii_composer.cc#L367-L381)。

### 内联西文提交绑定 · engine-120

`ascii_composer/bindings` · map<string,string>

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `commit_raw_input` | 提交原始编码 | 提交未经转换的输入编码 |
| `commit_raw_input_with_space` | 编码后加空格 | 提交原始编码并追加空格 |
| `noop` | 不处理 | 取消该按键的 ASCII 编辑动作 |

按键→动作映射，先录制按键再选择动作，保留其他键。

依据 [engine-120 上游实现](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/ascii_composer.cc#L24-L38)。

### 编辑动作按键 · engine-131

`editor/bindings` · map<string,string>

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `confirm` | 确认 | 确认当前分段选择 |
| `toggle_selection` | 切换选择 | 切换当前选择状态 |
| `commit_comment` | 提交注释 | 提交候选注释文本 |
| `commit_raw_input` | 提交编码 | 提交未转换的原始编码 |
| `commit_script_text` | 提交脚本文本 | 提交当前脚本文本表示 |
| `commit_composition` | 提交组合 | 提交当前已转换组合内容 |
| `revert` | 撤回编辑 | 撤销最近的组合编辑 |
| `back` | 退一输入 | 回退前一输入字符 |
| `back_syllable` | 退一音节 | 回退前一音节 |
| `delete_candidate` | 删除候选 | 删除可学习词典中的当前候选 |
| `delete` | 向后删除 | 删除光标后字符 |
| `cancel` | 取消输入 | 取消当前组合输入 |
| `noop` | 不处理 | 不执行此处理器动作 |

这是按键→动作映射，列表列出每个映射项的动作取值。不得把整个字段写成单个枚举字符串。

依据 [engine-131 上游实现](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/editor.cc#L73-L87)。

### 横向导航键 · engine-132

`navigator/bindings` · map<string,string>

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `rewind` | 向左导航 | 按导航规则向左移动光标 |
| `forward` | 向右导航 | 按导航规则向右移动光标 |
| `left_by_char` | 左移一字 | 按字符左移，允许边界循环 |
| `right_by_char` | 右移一字 | 按字符右移，允许边界循环 |
| `left_by_syllable` | 左移一音节 | 按音节左移，允许边界循环 |
| `right_by_syllable` | 右移一音节 | 按音节右移，允许边界循环 |
| `home` | 移到开头 | 移动到输入开头 |
| `end` | 移到末尾 | 移动到输入末尾 |
| `noop` | 不处理 | 不执行导航动作 |
| `left_by_char_no_loop` | 左移一字不循环 | 按字符左移，到边界停止 |
| `right_by_char_no_loop` | 右移一字不循环 | 按字符右移，到边界停止 |
| `left_by_syllable_no_loop` | 左移一音节不循环 | 按音节左移，到边界停止 |
| `right_by_syllable_no_loop` | 右移一音节不循环 | 按音节右移，到边界停止 |

这是按键→动作映射，列表列出每个映射项的动作取值。不得把整个字段写成单个枚举字符串。

依据 [engine-132 上游实现](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/navigator.cc#L69-L83)。

### 纵向导航键 · engine-133

`navigator/vertical/bindings` · map<string,string>

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `rewind` | 向左导航 | 按导航规则向左移动光标 |
| `forward` | 向右导航 | 按导航规则向右移动光标 |
| `left_by_char` | 左移一字 | 按字符左移，允许边界循环 |
| `right_by_char` | 右移一字 | 按字符右移，允许边界循环 |
| `left_by_syllable` | 左移一音节 | 按音节左移，允许边界循环 |
| `right_by_syllable` | 右移一音节 | 按音节右移，允许边界循环 |
| `home` | 移到开头 | 移动到输入开头 |
| `end` | 移到末尾 | 移动到输入末尾 |
| `noop` | 不处理 | 不执行导航动作 |
| `left_by_char_no_loop` | 左移一字不循环 | 按字符左移，到边界停止 |
| `right_by_char_no_loop` | 右移一字不循环 | 按字符右移，到边界停止 |
| `left_by_syllable_no_loop` | 左移一音节不循环 | 按音节左移，到边界停止 |
| `right_by_syllable_no_loop` | 右移一音节不循环 | 按音节右移，到边界停止 |

这是按键→动作映射，列表列出每个映射项的动作取值。不得把整个字段写成单个枚举字符串。

依据 [engine-133 上游实现](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/navigator.cc#L70-L84)。

### 普通候选选择键 · engine-135

`selector/bindings` · map<string,string>

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `previous_candidate` | 上一候选 | 选择前一个候选 |
| `next_candidate` | 下一候选 | 选择后一个候选 |
| `previous_page` | 上一页 | 翻到上一页候选 |
| `next_page` | 下一页 | 翻到下一页候选 |
| `home` | 首个候选 | 移到候选列表开头 |
| `end` | 末个候选 | 移到候选列表末尾 |
| `noop` | 不处理 | 不执行候选选择动作 |

这是按键→动作映射，列表列出每个映射项的动作取值。不得把整个字段写成单个枚举字符串。

依据 [engine-135 上游实现](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/selector.cc#L102-L116)。

### 单行候选选择键 · engine-136

`selector/linear/bindings` · map<string,string>

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `previous_candidate` | 上一候选 | 选择前一个候选 |
| `next_candidate` | 下一候选 | 选择后一个候选 |
| `previous_page` | 上一页 | 翻到上一页候选 |
| `next_page` | 下一页 | 翻到下一页候选 |
| `home` | 首个候选 | 移到候选列表开头 |
| `end` | 末个候选 | 移到候选列表末尾 |
| `noop` | 不处理 | 不执行候选选择动作 |

这是按键→动作映射，列表列出每个映射项的动作取值。不得把整个字段写成单个枚举字符串。

依据 [engine-136 上游实现](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/selector.cc#L103-L117)。

### 纵向候选选择键 · engine-137

`selector/vertical/bindings` · map<string,string>

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `previous_candidate` | 上一候选 | 选择前一个候选 |
| `next_candidate` | 下一候选 | 选择后一个候选 |
| `previous_page` | 上一页 | 翻到上一页候选 |
| `next_page` | 下一页 | 翻到下一页候选 |
| `home` | 首个候选 | 移到候选列表开头 |
| `end` | 末个候选 | 移到候选列表末尾 |
| `noop` | 不处理 | 不执行候选选择动作 |

这是按键→动作映射，列表列出每个映射项的动作取值。不得把整个字段写成单个枚举字符串。

依据 [engine-137 上游实现](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/selector.cc#L104-L118)。

### 纵向单列选择键 · engine-138

`selector/vertical/linear/bindings` · map<string,string>

| 实际值 | 显示名称 | 效果 |
| --- | --- | --- |
| `previous_candidate` | 上一候选 | 选择前一个候选 |
| `next_candidate` | 下一候选 | 选择后一个候选 |
| `previous_page` | 上一页 | 翻到上一页候选 |
| `next_page` | 下一页 | 翻到下一页候选 |
| `home` | 首个候选 | 移到候选列表开头 |
| `end` | 末个候选 | 移到候选列表末尾 |
| `noop` | 不处理 | 不执行候选选择动作 |

这是按键→动作映射，列表列出每个映射项的动作取值。不得把整个字段写成单个枚举字符串。

依据 [engine-138 上游实现](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/selector.cc#L105-L119)。

## 其余字段逐项呈现

表中的类型决定控件，说明补充继承、范围和业务操作规则。已列出的有限枚举可从上一节查阅。

| 设置名称与 ID | 配置路径 | 类型 | 呈现与取值规则 |
| --- | --- | --- | --- |
| 方案显示名称 · engine-001 | `schema/name` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。不等同 schema_id；缺失时回退 ID |
| 每页候选数 · engine-002 | `menu/page_size` | `integer` | 单位为个。引擎小于 1 时回退到 5，实际可用上限由前端决定。 |
| 候选选择键 · engine-003 | `menu/alternative_select_keys` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。按字符顺序对应候选编号 |
| 候选标记 · engine-004 | `menu/alternative_select_labels` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。显示标签不同于真实选择键 |
| 末页循环翻页 · engine-005 | `menu/page_down_cycle` | `boolean` | true 开启“末页循环翻页”，false 关闭此功能。需要 selector 与前端按键配合 |
| 方案标识 · engine-006 | `schema/schema_id` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。重命名影响文件与依赖引用 |
| 方案版本 · engine-007 | `schema/version` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。保持字符串；用于配置更新 |
| 依赖方案 · engine-008 | `schema/dependencies` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。并非 UI 启用方案列表；删除须检查反向引用 |
| 按键处理器顺序 · engine-009 | `engine/processors` | `list<string or map>` | 结构化值。按成员和顺序编辑，保留未知成员。常用配置不直接暴露；支持组件实例后缀 @namespace |
| 分段器顺序 · engine-010 | `engine/segmentors` | `list<string or map>` | 结构化值。按成员和顺序编辑，保留未知成员。与 recognizer 标签和 translator 配合 |
| 翻译器顺序 · engine-011 | `engine/translators` | `list<string or map>` | 结构化值。按成员和顺序编辑，保留未知成员。词库加载由具体组件决定 |
| 过滤器顺序 · engine-012 | `engine/filters` | `list<string or map>` | 结构化值。按成员和顺序编辑，保留未知成员。去重和转换先后会改变候选 |
| 条件组件名称 · engine-013 | `engine/<pipeline>/@<index>/name` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。map 形式的 name；本快照功能须能力检测 |
| 组件启用条件 · engine-014 | `engine/<pipeline>/@<index>/when` | `string or map` | 结构化值。按成员和顺序编辑，保留未知成员。option 字符串可带 !；或 option/value；或 all_of/any_of/none_of；深度限制 32 |
| 方案开关列表 · engine-015 | `switches` | `list<map>` | 结构化值。按成员和顺序编辑，保留未知成员。切换状态和设置默认值是不同动作 |
| 二态开关的 option 名称 · engine-016 | `switches/@<index>/name` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。与 options 互斥；自定义名称合法但未必被组件消费 |
| 多态互斥选项 · engine-017 | `switches/@<index>/options` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。同一组的多个 option 名 |
| 切换方案时重置状态 · engine-018 | `switches/@<index>/reset` | `integer` | 动态状态索引。显示状态名称，实际写入从 0 开始的整数。未设置表示不主动重置，删除覆盖与写入 0 是不同操作。 |
| 状态标签 · engine-019 | `switches/@<index>/states` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。按状态索引对应 |
| 状态缩写 · engine-020 | `switches/@<index>/abbrev` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。缺失时可使用状态标签首个 Unicode 字符 |
| 启用方案及顺序 · engine-021 | `schema_list` | `list<map>` | 结构化值。按成员和顺序编辑，保留未知成员。安装文件与启用独立；列表条目包含 schema |
| 启用方案 ID · engine-022 | `schema_list/@<index>/schema` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。引用已安装方案 |
| 方案条件显示 · engine-023 | `schema_list/@<index>/case` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。每个路径值必须为真；与组件 runtime when 不同 |
| 切换器标题 · engine-024 | `switcher/caption` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。空值使用引擎默认 |
| 唤出切换器快捷键 · engine-025 | `switcher/hotkeys` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。Rime KeyEvent 格式 |
| 保存的运行时选项 · engine-026 | `switcher/save_options` | `list<string>` | 多选要持久保存的状态名。根据当前方案 switches 发现选项，保留自定义未知状态。不是设置初始默认状态。 |
| 折叠切换选项 · engine-027 | `switcher/fold_options` | `boolean` | true 开启“折叠切换选项”，false 关闭此功能。依赖切换器界面 |
| 固定方案列表顺序 · engine-028 | `switcher/fix_schema_list_order` | `boolean` | true 开启“固定方案列表顺序”，false 关闭此功能。否则可能按使用记录排序 |
| 选项摘要前缀 · engine-029 | `switcher/option_list_prefix` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。作用于切换器摘要 |
| 选项摘要后缀 · engine-030 | `switcher/option_list_suffix` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。作用于切换器摘要 |
| 选项摘要分隔符 · engine-031 | `switcher/option_list_separator` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。允许空字符串 |
| 使用选项缩写 · engine-032 | `switcher/abbreviate_options` | `boolean` | true 开启“使用选项缩写”，false 关闭此功能。读取 switches 的 abbrev 或状态首字 |
| 编码字母表 · engine-033 | `speller/alphabet` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。不是语言选择 |
| 音节分隔字符 · engine-034 | `speller/delimiter` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。空字符串与继承不能混淆 |
| 可作为首码的字符 · engine-035 | `speller/initials` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。空值回退 alphabet |
| 末码字符 · engine-036 | `speller/finals` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。影响新音节判定 |
| 最大编码长度 · engine-037 | `speller/max_code_length` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。结合自动选择策略 |
| 自动选择候选 · engine-038 | `speller/auto_select` | `boolean` | true 开启“自动选择候选”，false 关闭此功能。配合码长与候选条件 |
| 将空格纳入拼写处理 · engine-039 | `speller/use_space` | `boolean` | true 开启“将空格纳入拼写处理”，false 关闭此功能。与候选选择空格冲突需校验 |
| 自动选择编码模式 · engine-040 | `speller/auto_select_pattern` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。原文规则应保留 |
| 拼写运算规则 · engine-042 | `speller/algebra` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。模糊音/简拼/双拼由规则表达；规则顺序有语义；修改需重新编译 |
| 额外分段标签 · engine-043 | `abc_segmentor/extra_tags` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。保留 abc 与自定义标签协作 |
| 目标分段标签 · engine-044 | `<affix_ns>/tag` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。实例 namespace 未指定时为 segmentor |
| 起始前缀 · engine-045 | `<affix_ns>/prefix` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。与识别规则配合 |
| 结束后缀 · engine-046 | `<affix_ns>/suffix` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。与分段退出行为配合 |
| 开始提示 · engine-047 | `<affix_ns>/tips` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。提示文字 |
| 结束提示 · engine-048 | `<affix_ns>/closing_tips` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。提示文字 |
| 附加分段标签 · engine-049 | `<affix_ns>/extra_tags` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。用于翻译器路由 |
| 识别标签到正则映射 · engine-050 | `<recognizer_ns>/patterns` | `map<string,string>` | 结构化值。按成员和顺序编辑，保留未知成员。默认 namespace 为 recognizer；匹配顺序不应由 YAML map 展示顺序臆测 |
| 允许空格参与识别 · engine-051 | `<recognizer_ns>/use_space` | `boolean` | true 开启“允许空格参与识别”，false 关闭此功能。默认 namespace 为 recognizer |
| 翻译器分隔符 · engine-052 | `<translator_ns>/delimiter` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。缺失时读 speller/delimiter；仍空时使用空格 |
| 按上下文加权建议 · engine-053 | `<translator_ns>/contextual_suggestions` | `boolean` | true 开启“按上下文加权建议”，false 关闭此功能。实际效果依赖 grammar 组件与模型；不等于安装 Octagram |
| 编码补全 · engine-054 | `<translator_ns>/enable_completion` | `boolean` | true 开启“编码补全”，false 关闭此功能。具体 translator 有不同默认 |
| 严格拼写处理 · engine-055 | `<translator_ns>/strict_spelling` | `boolean` | true 按译码器规则严格处理拼写属性；false 允许该译码器的宽松处理。须结合具体译码器验证。 |
| 初始候选质量 · engine-056 | `<translator_ns>/initial_quality` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。不是固定排序名次或频率 |
| 整句候选上限 · engine-057 | `<translator_ns>/max_sentences` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。本快照夹在 1 到 100 |
| 整句候选截断阈值 · engine-058 | `<translator_ns>/sentence_cutoff_threshold` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。高级参数；结合 max_sentences |
| 编码显示变换 · engine-059 | `<translator_ns>/preedit_format` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。只改 preedit 呈现不等于 speller/algebra |
| 候选注释变换 · engine-060 | `<translator_ns>/comment_format` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。原文规则可编辑并预览 |
| 禁用用户词典的编码模式 · engine-061 | `<translator_ns>/disable_user_dict_for_patterns` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。按输入模式禁用；不是全局学习开关 |
| 主要分段标签 · engine-062 | `<translator_ns>/tag` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。与 tags 有组合语义 |
| 分段标签列表 · engine-063 | `<translator_ns>/tags` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。未配置 tag 时 tags 替换默认集合；最终空集合回退 abc |
| 字典词条排除表 · engine-064 | `<translator_ns>/dictionary_exclude` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。本快照的黑名单能力；须验证已装版本 |
| 系统词典 ID · engine-065 | `<translator_ns>/dictionary` | `string` | 自由文本或动态资源标识，从已安装资源中选择并保留未知值。为空与未设置意义不同；资源须可加载 |
| 拼写索引 ID · engine-066 | `<translator_ns>/prism` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。缺失时回退 dictionary |
| 附加词典包 · engine-067 | `<translator_ns>/packs` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。不同于 dict header/import_tables |
| 启用用户词典 · engine-068 | `<translator_ns>/enable_user_dict` | `boolean` | true 查询用户词典并学习个人词频；false 同时停止该用户词典的查询与学习，已有数据保留。 |
| 用户词典 ID · engine-069 | `<translator_ns>/user_dict` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。缺失可回退 dictionary；数据导入导出属于词库操作 |
| 用户数据库后端类 · engine-070 | `<translator_ns>/db_class` | `string` | 自由文本或动态资源标识，从已安装资源中选择并保留未知值。不能任意替换；需已注册数据库组件与迁移策略 |
| 拼写提示长度设置 · engine-071 | `<translator_ns>/spelling_hints` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。与注释格式配合 |
| 词长限制 · engine-072 | `<translator_ns>/max_word_length` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。按具体脚本翻译器规则解释 |
| 核心词长度 · engine-073 | `<translator_ns>/core_word_length` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。本快照字段；须检测版本 |
| 始终显示注释 · engine-074 | `<translator_ns>/always_show_comments` | `boolean` | true 开启“始终显示注释”，false 关闭此功能。与 spelling_hints 配合 |
| 拼写纠错 · engine-075 | `<translator_ns>/enable_correction` | `boolean` | true 开启“拼写纠错”，false 关闭此功能。还需 corrector 与纠错索引；编译器有 translator/enable_correction 固定读点 |
| 词级补全 · engine-076 | `<translator_ns>/enable_word_completion` | `boolean` | true 开启“词级补全”，false 关闭此功能。缺失时跟随 enable_completion |
| 同音候选限制 · engine-077 | `<translator_ns>/max_homophones` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。高级性能参数 |
| 输入标准化规则 · engine-078 | `<translator_ns>/canonicalize` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。本快照字段；与编译期 algebra 不同 |
| 启用字集过滤 · engine-079 | `<translator_ns>/enable_charset_filter` | `boolean` | true 启用该译码器内建字集过滤；false 关闭此过滤，不等同于卸载其他字符集过滤器。 |
| 启用整句组词 · engine-080 | `<translator_ns>/enable_sentence` | `boolean` | true 开启“启用整句组词”，false 关闭此功能。依赖相应词典与 Poet |
| 整句优先于补全 · engine-081 | `<translator_ns>/sentence_over_completion` | `boolean` | true 开启“整句优先于补全”，false 关闭此功能。影响候选比较 |
| 启用自动造词编码器 · engine-082 | `<translator_ns>/enable_encoder` | `boolean` | true 使用词典编码规则自动造词；false 不运行此编码器。需启用用户词典并提供 encoder/rules。 |
| 为提交历史编码 · engine-083 | `<translator_ns>/encode_commit_history` | `boolean` | true 开启“为提交历史编码”，false 关闭此功能。与 enable_encoder 联动 |
| 最大短语长度 · engine-084 | `<translator_ns>/max_phrase_length` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。与词典 header 同名项作用域不同 |
| 同码候选限制 · engine-085 | `<translator_ns>/max_homographs` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。本快照字段；须检测版本 |
| 反查输入标签 · engine-086 | `<reverse_translator_ns>/tag` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。默认 reverse_lookup |
| 反查前缀 · engine-087 | `<reverse_translator_ns>/prefix` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。配合 recognizer/affix_segmentor |
| 反查后缀 · engine-088 | `<reverse_translator_ns>/suffix` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。配合分段 |
| 反查提示 · engine-089 | `<reverse_translator_ns>/tips` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。提示文字 |
| 反查补全 · engine-090 | `<reverse_translator_ns>/enable_completion` | `boolean` | true 开启“反查补全”，false 关闭此功能。此组件默认与普通 translator 不同 |
| 被反查翻译器 namespace · engine-091 | `<reverse_translator_ns>/target` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。默认 translator；目标读取 target/dictionary |
| 历史输入标签 · engine-092 | `<history_ns>/tag` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。默认 abc |
| 历史候选触发编码 · engine-093 | `<history_ns>/input` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。精确匹配输入 |
| 历史条目数 · engine-094 | `<history_ns>/size` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。会话提交历史不等同用户词典 |
| 历史候选初始质量 · engine-095 | `<history_ns>/initial_quality` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。排序分数 |
| 允许处理的分段标签 · engine-096 | `<filter_ticket_ns>/tags` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。读取 ticket 原始 namespace；无 @ 时可能为 filter 而非 simplifier/reverse_lookup；建议明确 @实例名 |
| OpenCC 配置资源 · engine-097 | `<simplifier_ns>/opencc_config` | `string` | 自由文本或动态资源标识，从已安装资源中选择并保留未知值。配置引用的字典链也必须存在 |
| 转换启用 option · engine-098 | `<simplifier_ns>/option_name` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。默认 simplification；还要在 switches 或其他机制控制状态 |
| 转换内容显示于注释 · engine-101 | `<simplifier_ns>/show_in_comment` | `boolean` | true 开启“转换内容显示于注释”，false 关闭此功能。与提示策略配合 |
| 继承原注释 · engine-102 | `<simplifier_ns>/inherit_comment` | `boolean` | true 开启“继承原注释”，false 关闭此功能。影响转换后候选说明 |
| 转换注释格式 · engine-103 | `<simplifier_ns>/comment_format` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。保持顺序 |
| 随机转换结果 · engine-104 | `<simplifier_ns>/random` | `boolean` | true 开启“随机转换结果”，false 关闭此功能。多候选映射行为 |
| 排除候选类型 · engine-105 | `<simplifier_ns>/excluded_types` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。自定义类型必须保留 |
| 覆盖原注释 · engine-106 | `<reverse_filter_ns>/overwrite_comment` | `boolean` | true 用反查结果替换原候选注释；false 保留原注释，是否追加再由 append_comment 决定。 |
| 追加反查注释 · engine-107 | `<reverse_filter_ns>/append_comment` | `boolean` | true 在未启用覆盖时追加反查结果；false 不追加。overwrite_comment 开启时覆盖优先。 |
| 反查注释格式 · engine-108 | `<reverse_filter_ns>/comment_format` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。还有 dictionary 绑定；见字典消费模板 |
| 反查目标字典 ID · engine-109 | `<reverse_filter_ns>/dictionary` | `string` | 自由文本或动态资源标识，从已安装资源中选择并保留未知值。需要可加载的反查数据库 |
| 半角标点映射 · engine-110 | `punctuator/half_shape` | `map<string,scalar or list or map>` | 结构化值。按成员和顺序编辑，保留未知成员。定义支持单值/候选列表/commit/pair；映射键动态 |
| 全角标点映射 · engine-111 | `punctuator/full_shape` | `map<string,scalar or list or map>` | 结构化值。按成员和顺序编辑，保留未知成员。由运行时 full_shape 决定；不是只替换 ASCII 字符 |
| 符号编码映射 · engine-112 | `punctuator/symbols` | `map<string,scalar or list or map>` | 结构化值。按成员和顺序编辑，保留未知成员。识别器和符号资源协作 |
| 数字分隔字符 · engine-113 | `punctuator/digit_separators` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。如小数点与时间分隔符 |
| 数字分隔符行为 · engine-114 | `punctuator/digit_separator_action` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。源码只将 commit 映射为立即提交；其他值使用另一分支 |
| 空格参与标点处理 · engine-115 | `punctuator/use_space` | `boolean` | true 开启“空格参与标点处理”，false 关闭此功能。与拼写和选择冲突需校验 |
| 保留 Caps Lock 传统行为 · engine-116 | `ascii_composer/good_old_caps_lock` | `boolean` | true 开启“保留 Caps Lock 传统行为”，false 关闭此功能。前端键事件语义有差异 |
| 大写字母内联西文 · engine-117 | `ascii_composer/inline_uppercase` | `boolean` | true 开启“大写字母内联西文”，false 关闭此功能。本快照功能；版本检测 |
| 数字小键盘内联西文 · engine-118 | `ascii_composer/inline_keypad` | `boolean` | true 开启“数字小键盘内联西文”，false 关闭此功能。本快照功能；版本检测 |
| 条件按键绑定 · engine-121 | `key_binder/bindings` | `list<map>` | 结构化值。按成员和顺序编辑，保留未知成员。动作字段择一；有 when 与 accept |
| 触发键 · engine-123 | `key_binder/bindings/@<index>/accept` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。使用 Rime KeyEvent 格式 |
| 发送按键 · engine-124 | `key_binder/bindings/@<index>/send` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。与其他动作择一 |
| 发送按键序列 · engine-125 | `key_binder/bindings/@<index>/send_sequence` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。保留引擎序列语法 |
| 翻转运行时 option · engine-126 | `key_binder/bindings/@<index>/toggle` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。不是修改配置文件本身 |
| 设为启用的 option · engine-127 | `key_binder/bindings/@<index>/set_option` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。对 radio group 有专门处理 |
| 设为禁用的 option · engine-128 | `key_binder/bindings/@<index>/unset_option` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。对 radio group 可回退默认项 |
| 切换方案 · engine-129 | `key_binder/bindings/@<index>/select` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。支持 .next |
| 并击字符表 · engine-139 | `chord_composer/alphabet` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。顺序参与编码 |
| 使用 Control · engine-140 | `chord_composer/use_control` | `boolean` | true 开启“使用 Control”，false 关闭此功能。前端按键转发能力 |
| 使用 Alt · engine-141 | `chord_composer/use_alt` | `boolean` | true 开启“使用 Alt”，false 关闭此功能。前端按键转发能力 |
| 使用 Shift · engine-142 | `chord_composer/use_shift` | `boolean` | true 开启“使用 Shift”，false 关闭此功能。前端按键转发能力 |
| 使用 Super · engine-143 | `chord_composer/use_super` | `boolean` | true 开启“使用 Super”，false 关闭此功能。前端按键转发能力 |
| 使用 Caps Lock · engine-144 | `chord_composer/use_caps` | `boolean` | true 开启“使用 Caps Lock”，false 关闭此功能。前端按键转发能力 |
| 首个抬键即结束并击 · engine-145 | `chord_composer/finish_chord_on_first_key_release` | `boolean` | true 开启“首个抬键即结束并击”，false 关闭此功能。影响并击边界 |
| 并击编码规则 · engine-146 | `chord_composer/algebra` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。与 speller/algebra 不同 |
| 并击输出格式 · engine-147 | `chord_composer/output_format` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。保持规则原文 |
| 并击提示格式 · engine-148 | `chord_composer/prompt_format` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。保持规则原文 |
| 声母区键符 · engine-149 | `streaming_chord/initial_keys` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。与 key_map 对应 |
| 韵母区键符 · engine-150 | `streaming_chord/final_keys` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。与 key_map 对应 |
| 并击等待阈值 · engine-151 | `streaming_chord/chord_timeout_ms` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。时间单位不可省略 |
| 并击持续阈值 · engine-152 | `streaming_chord/chord_duration_ms` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。时间单位不可省略 |
| 流式分隔符 · engine-153 | `streaming_chord/delimiter` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。缺失回退 speller 第一个非空格分隔符；显式空值允许 |
| 物理键到并击键符 · engine-154 | `streaming_chord/key_map` | `map<string,string>` | 结构化值。按成员和顺序编辑，保留未知成员。目标读取第一个 Unicode 字符 |
| 双功能键 · engine-155 | `streaming_chord/dual_role_keys` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。未设置时从非字母并击键推导；空列表表示显式不设置 |
| 并击标准化规则 · engine-156 | `streaming_chord/canonicalize` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。保持顺序 |
| 动作后缀与按键 · engine-157 | `streaming_chord/actions` | `map<string,string>` | 结构化值。按成员和顺序编辑，保留未知成员。长后缀优先匹配 |
| 导入按键预设 · engine-158 | `key_binder/import_preset` | `string` | 自由文本或动态资源标识，从已安装资源中选择并保留未知值。本地 bindings 会追加到预设列表 |
| 导入标点预设 · engine-159 | `punctuator/import_preset` | `string` | 自由文本或动态资源标识，从已安装资源中选择并保留未知值。编译器包含合并语义；不能普通字典覆盖 |
| 导入识别预设 · engine-160 | `recognizer/import_preset` | `string` | 自由文本或动态资源标识，从已安装资源中选择并保留未知值。编译器包含合并语义 |
| 词典 ID · dictionary-161 | `name` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。必需；与文件名和引用关联 |
| 词典版本 · dictionary-162 | `version` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。必需；保留字符串 |
| 使用预设词汇表 · dictionary-164 | `use_preset_vocabulary` | `boolean` | true 开启“使用预设词汇表”，false 关闭此功能。vocabulary 指定时也启用 |
| 预设词汇表 ID · dictionary-165 | `vocabulary` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。默认 essay；资源须存在 |
| 词典生成最大词长 · dictionary-166 | `max_phrase_length` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。与 translator 同名字段不同作用域 |
| 生成词汇最低权重 · dictionary-167 | `min_phrase_weight` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。编译期过滤 |
| 导入码表 · dictionary-168 | `import_tables` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。自身表先加入；不得自引用 |
| 码表列定义 · dictionary-169 | `columns` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。默认 text/code/weight；额外列如 stem 依消费者识别 |
| 造词规则 · dictionary-170 | `encoder/rules` | `list<map>` | 结构化值。按成员和顺序编辑，保留未知成员。不是 translator/encoder 子树 |
| 取码公式 · dictionary-171 | `encoder/rules/@<index>/formula` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。公式是专用小语言；不要求用户编辑 YAML |
| 精确词长 · dictionary-172 | `encoder/rules/@<index>/length_equal` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。与 length_in_range 择一 |
| 词长区间 · dictionary-173 | `encoder/rules/@<index>/length_in_range` | `list<integer>` | 结构化值。按成员和顺序编辑，保留未知成员。必须两个值且最小不大于最大 |
| 排除编码模式 · dictionary-174 | `encoder/exclude_patterns` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。编译器正则方言 |
| 尾部定位标记 · dictionary-175 | `encoder/tail_anchor` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。影响取码公式解释 |
| 方案作者 · engine-176 | `schema/author` | `list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。官方资源建议只读；用户自建方案可编辑 |
| 方案说明 · engine-177 | `schema/description` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。不等同产品配置帮助说明 |
| Rime 同步根目录 · engine-178 | `sync_dir` | `string path` | librime 1.16.0 隔离验证：相对路径按引擎进程工作目录解析；安装文件存在但缺字段时回退用户目录/sync，整个文件缺失时新进程保留相对 sync；1.19.0 固定开发树在文件缺失时也回退用户目录/sync；不自动迁移旧数据；事务与前端重读尚未验证，保持只读 |
| 同步时备份配置文件 · engine-179 | `backup_config_files` | `boolean` | librime 1.16.0 隔离验证：新进程默认 true；false 仅跳过配置备份，用户词典同步继续；同进程 false 后删除字段仍保持 false；备份覆盖同名文件，不替代应用历史回滚；事务与前端重读尚未验证，保持只读 |
| 行内预编辑 · squirrel.style/inline_preedit | `style/inline_preedit` | `boolean` | true 在应用输入位置嵌入正在组合的编码；false 在候选面板显示，仍受应用支持能力影响。 |
| 行内候选 · squirrel.style/inline_candidate | `style/inline_candidate` | `boolean` | true 将首个候选嵌入应用输入位置；false 不内联候选，需与 inline_preedit 一同检查。 |
| 半透明背景 · squirrel.style/translucency | `style/translucency` | `boolean` | true 使用半透明面板背景；false 使用普通背景。实际效果受系统外观与主题颜色影响。 |
| 高亮与背景互斥绘制 · squirrel.style/mutual_exclusive | `style/mutual_exclusive` | `boolean` | true 让高亮区域与普通背景区域互斥绘制；false 允许背景在高亮区域下方连续绘制。 |
| 记忆候选窗大小 · squirrel.style/memorize_size | `style/memorize_size` | `boolean` | true 在适用布局中记忆面板尺寸以稳定位置；false 每次按内容计算，具体位置受竖排及屏幕空间影响。 |
| 显示翻页标记 · squirrel.style/show_paging | `style/show_paging` | `boolean` | true 在可翻页时显示翻页提示；false 隐藏提示，不会禁止翻页快捷键。 |
| 候选显示格式 · squirrel.style/candidate_format | `style/candidate_format` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。 |
| 窗口不透明度 · squirrel.style/alpha | `style/alpha` | `number` | 0 完全透明，1 完全不透明。超出范围会被限制到 0–1。 |
| 窗口圆角 · squirrel.style/corner_radius | `style/corner_radius` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 选中区域圆角 · squirrel.style/hilited_corner_radius | `style/hilited_corner_radius` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 周边额外扩展 · squirrel.style/surrounding_extra_expansion | `style/surrounding_extra_expansion` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 垂直边距 · squirrel.style/border_height | `style/border_height` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 边框宽度 · squirrel.style/border_width | `style/border_width` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 行间距 · squirrel.style/line_spacing | `style/line_spacing` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 元素间距 · squirrel.style/spacing | `style/spacing` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 基线偏移 · squirrel.style/base_offset | `style/base_offset` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 阴影大小 · squirrel.style/shadow_size | `style/shadow_size` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 候选字体 · squirrel.style/font_face | `style/font_face` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。 |
| 候选字号 · squirrel.style/font_point | `style/font_point` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 标签字体 · squirrel.style/label_font_face | `style/label_font_face` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。 |
| 标签字号 · squirrel.style/label_font_point | `style/label_font_point` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 注释字体 · squirrel.style/comment_font_face | `style/comment_font_face` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。 |
| 注释字号 · squirrel.style/comment_font_point | `style/comment_font_point` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 预编辑字体 · squirrel.style/preedit_font_face | `style/preedit_font_face` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。 |
| 预编辑字号 · squirrel.style/preedit_font_point | `style/preedit_font_point` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 并击时间窗口 · squirrel.chord_duration | `chord_duration` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。单位秒 |
| 显示状态图标 · squirrel.status_icon/show | `status_icon/show` | `boolean` | true 显示状态图标；false 隐藏图标，须检测所安装鼠须管版本是否支持。 |
| 日间候选主题 · squirrel.style/color_scheme | `style/color_scheme` | `string` | 自由文本或动态资源标识，从已安装资源中选择并保留未知值。native 或预设主题 ID |
| 夜间候选主题 · squirrel.style/color_scheme_dark | `style/color_scheme_dark` | `string` | 自由文本或动态资源标识，从已安装资源中选择并保留未知值。可选，跟随系统深浅色 |
| 按应用覆盖选项 · squirrel.app_options/{bundle_id}/{option} | `app_options/{bundle_id}/{option}` | `boolean` | true 开启“按应用覆盖选项”，false 关闭此功能。动态选项名；macOS bundle ID，不是 exe 名 |
| 强调文字颜色 · squirrel.preset_color_schemes/{theme}/accent_text_color | `preset_color_schemes/{theme}/accent_text_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 背景颜色 · squirrel.preset_color_schemes/{theme}/back_color | `preset_color_schemes/{theme}/back_color` | `color` | 鼠须管接受 `0xBBGGRR` 和 `0xAABBGGRR`，六位原值默认不透明。预览显示红、绿、蓝和透明度。 |
| 边框颜色 · squirrel.preset_color_schemes/{theme}/border_color | `preset_color_schemes/{theme}/border_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 候选背景颜色 · squirrel.preset_color_schemes/{theme}/candidate_back_color | `preset_color_schemes/{theme}/candidate_back_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 候选文字颜色 · squirrel.preset_color_schemes/{theme}/candidate_text_color | `preset_color_schemes/{theme}/candidate_text_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 注释文字颜色 · squirrel.preset_color_schemes/{theme}/comment_text_color | `preset_color_schemes/{theme}/comment_text_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 高亮预编辑背景 · squirrel.preset_color_schemes/{theme}/hilited_back_color | `preset_color_schemes/{theme}/hilited_back_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 选中候选背景 · squirrel.preset_color_schemes/{theme}/hilited_candidate_back_color | `preset_color_schemes/{theme}/hilited_candidate_back_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 选中候选标签颜色 · squirrel.preset_color_schemes/{theme}/hilited_candidate_label_color | `preset_color_schemes/{theme}/hilited_candidate_label_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 选中候选文字颜色 · squirrel.preset_color_schemes/{theme}/hilited_candidate_text_color | `preset_color_schemes/{theme}/hilited_candidate_text_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 选中注释颜色 · squirrel.preset_color_schemes/{theme}/hilited_comment_text_color | `preset_color_schemes/{theme}/hilited_comment_text_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 高亮预编辑文字 · squirrel.preset_color_schemes/{theme}/hilited_text_color | `preset_color_schemes/{theme}/hilited_text_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 标签颜色 · squirrel.preset_color_schemes/{theme}/label_color | `preset_color_schemes/{theme}/label_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 预编辑背景颜色 · squirrel.preset_color_schemes/{theme}/preedit_back_color | `preset_color_schemes/{theme}/preedit_back_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 预编辑文字颜色 · squirrel.preset_color_schemes/{theme}/text_color | `preset_color_schemes/{theme}/text_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 警告文字颜色 · squirrel.preset_color_schemes/{theme}/warning_text_color | `preset_color_schemes/{theme}/warning_text_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 主题名称 · squirrel.preset_color_schemes/{theme}/name | `preset_color_schemes/{theme}/name` | `string` | 自由文本或动态资源标识，从已安装资源中选择并保留未知值。主题显示名 |
| 主题作者 · squirrel.preset_color_schemes/{theme}/author | `preset_color_schemes/{theme}/author` | `string` | 自由文本或动态资源标识，从已安装资源中选择并保留未知值。作者元数据 |
| 主题样式覆盖 · squirrel.preset_color_schemes/{theme}/{style_override} | `preset_color_schemes/{theme}/{style_override}` | `typed` | 结构化值。按成员和顺序编辑，保留未知成员。只开放源码主题分支实际读取的覆盖项；不假设所有 style 键都能移入主题 |
| 西文提示跟随光标 · weasel.style/ascii_tip_follow_cursor | `style/ascii_tip_follow_cursor` | `boolean` | true 开启“西文提示跟随光标”，false 关闭此功能。 |
| 候选缩略长度 · weasel.style/candidate_abbreviate_length | `style/candidate_abbreviate_length` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 点击捕获行为 · weasel.style/click_to_capture | `style/click_to_capture` | `boolean` | true 开启“点击捕获行为”，false 关闭此功能。 |
| 日间候选主题 · weasel.style/color_scheme | `style/color_scheme` | `string` | 自由文本或动态资源标识，从已安装资源中选择并保留未知值。 |
| 夜间候选主题 · weasel.style/color_scheme_dark | `style/color_scheme_dark` | `string` | 自由文本或动态资源标识，从已安装资源中选择并保留未知值。 |
| 注释字体 · weasel.style/comment_font_face | `style/comment_font_face` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。 |
| 注释字号 · weasel.style/comment_font_point | `style/comment_font_point` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 显示托盘图标 · weasel.style/display_tray_icon | `style/display_tray_icon` | `boolean` | true 显示托盘图标；false 隐藏托盘图标，不影响输入法运行。 |
| 增强候选窗定位 · weasel.style/enhanced_position | `style/enhanced_position` | `boolean` | true 开启“增强候选窗定位”，false 关闭此功能。 |
| 候选字体 · weasel.style/font_face | `style/font_face` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。 |
| 候选字号 · weasel.style/font_point | `style/font_point` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 全屏候选窗 · weasel.style/fullscreen | `style/fullscreen` | `boolean` | true 开启全屏候选布局；false 使用常规面板。与 layout/type 的全屏值需成组检查。 |
| 横向候选列表 · weasel.style/horizontal | `style/horizontal` | `boolean` | true 开启“横向候选列表”，false 关闭此功能。 |
| 行内预编辑 · weasel.style/inline_preedit | `style/inline_preedit` | `boolean` | true 开启“行内预编辑”，false 关闭此功能。 |
| 标签字体 · weasel.style/label_font_face | `style/label_font_face` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。 |
| 标签字号 · weasel.style/label_font_point | `style/label_font_point` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 标签显示格式 · weasel.style/label_format | `style/label_format` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。 |
| 字体基线 · weasel.style/layout/baseline | `style/layout/baseline` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 候选窗边框宽度 · weasel.style/layout/border | `style/layout/border` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 候选窗边框宽度兼容字段 · weasel.style/layout/border_width | `style/layout/border_width` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。兼容别名；与主字段冲突时必须显示实际优先级 |
| 候选间距 · weasel.style/layout/candidate_spacing | `style/layout/candidate_spacing` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 候选窗圆角 · weasel.style/layout/corner_radius | `style/layout/corner_radius` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 选中区域内边距兼容字段 · weasel.style/layout/hilite_padding | `style/layout/hilite_padding` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。兼容别名；与主字段冲突时必须显示实际优先级 |
| 选中区域水平内边距 · weasel.style/layout/hilite_padding_x | `style/layout/hilite_padding_x` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 选中区域垂直内边距 · weasel.style/layout/hilite_padding_y | `style/layout/hilite_padding_y` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 选中区域间距 · weasel.style/layout/hilite_spacing | `style/layout/hilite_spacing` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 选中区域圆角 · weasel.style/layout/hilited_corner_radius | `style/layout/hilited_corner_radius` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 布局行间距 · weasel.style/layout/linespacing | `style/layout/linespacing` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 水平外边距 · weasel.style/layout/margin_x | `style/layout/margin_x` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 垂直外边距 · weasel.style/layout/margin_y | `style/layout/margin_y` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 最大高度 · weasel.style/layout/max_height | `style/layout/max_height` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 最大宽度 · weasel.style/layout/max_width | `style/layout/max_width` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 最小高度 · weasel.style/layout/min_height | `style/layout/min_height` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 最小宽度 · weasel.style/layout/min_width | `style/layout/min_width` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 候选窗圆角兼容字段 · weasel.style/layout/round_corner | `style/layout/round_corner` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。兼容别名；与主字段冲突时必须显示实际优先级 |
| 阴影水平偏移 · weasel.style/layout/shadow_offset_x | `style/layout/shadow_offset_x` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 阴影垂直偏移 · weasel.style/layout/shadow_offset_y | `style/layout/shadow_offset_y` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 阴影半径 · weasel.style/layout/shadow_radius | `style/layout/shadow_radius` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 元素间距 · weasel.style/layout/spacing | `style/layout/spacing` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。 |
| 选中标记文本 · weasel.style/mark_text | `style/mark_text` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。 |
| 滚轮翻页 · weasel.style/paging_on_scroll | `style/paging_on_scroll` | `boolean` | true 鼠标滚轮按页翻候选；false 不采用滚轮按页翻动行为。 |
| 竖排自动反向 · weasel.style/vertical_auto_reverse | `style/vertical_auto_reverse` | `boolean` | true 开启“竖排自动反向”，false 关闭此功能。 |
| 竖排从右到左 · weasel.style/vertical_right_to_left | `style/vertical_right_to_left` | `boolean` | true 竖排布局按从右到左排列；false 按对应默认方向排列，需竖排布局生效。 |
| 文字竖排 · weasel.style/vertical_text | `style/vertical_text` | `boolean` | true 开启“文字竖排”，false 关闭此功能。 |
| 竖排文字从左到右 · weasel.style/vertical_text_left_to_right | `style/vertical_text_left_to_right` | `boolean` | true 让竖排文字列从左向右排列；false 使用相应默认列方向，需竖排文字布局。 |
| 竖排文字换行 · weasel.style/vertical_text_with_wrap | `style/vertical_text_with_wrap` | `boolean` | true 开启“竖排文字换行”，false 关闭此功能。 |
| 全局西文状态 · weasel.global_ascii | `global_ascii` | `boolean` | true 在各会话之间共享 ASCII 模式状态；false 各会话独立保存状态。 |
| 显示通知 · weasel.show_notifications | `show_notifications` | `boolean \| string[]` | 联合类型。以“全部开启 / 全部关闭 / 按通知类别”模式编辑，选择类别时保存字符串列表，保留未知类别。 |
| 通知显示时长 · weasel.show_notifications_time | `show_notifications_time` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。毫秒 |
| 按应用覆盖选项 · weasel.app_options/{exe_name}/{option} | `app_options/{exe_name}/{option}` | `boolean` | true 开启“按应用覆盖选项”，false 关闭此功能。可执行文件名；不是 macOS bundle ID |
| 背景颜色 · weasel.preset_color_schemes/{theme}/back_color | `preset_color_schemes/{theme}/back_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 窗口阴影颜色 · weasel.preset_color_schemes/{theme}/shadow_color | `preset_color_schemes/{theme}/shadow_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 上一页标记颜色 · weasel.preset_color_schemes/{theme}/prevpage_color | `preset_color_schemes/{theme}/prevpage_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 下一页标记颜色 · weasel.preset_color_schemes/{theme}/nextpage_color | `preset_color_schemes/{theme}/nextpage_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 预编辑文字颜色 · weasel.preset_color_schemes/{theme}/text_color | `preset_color_schemes/{theme}/text_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 候选文字颜色 · weasel.preset_color_schemes/{theme}/candidate_text_color | `preset_color_schemes/{theme}/candidate_text_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 候选背景颜色 · weasel.preset_color_schemes/{theme}/candidate_back_color | `preset_color_schemes/{theme}/candidate_back_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 边框颜色 · weasel.preset_color_schemes/{theme}/border_color | `preset_color_schemes/{theme}/border_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 高亮预编辑文字 · weasel.preset_color_schemes/{theme}/hilited_text_color | `preset_color_schemes/{theme}/hilited_text_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 高亮预编辑背景 · weasel.preset_color_schemes/{theme}/hilited_back_color | `preset_color_schemes/{theme}/hilited_back_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 选中候选文字颜色 · weasel.preset_color_schemes/{theme}/hilited_candidate_text_color | `preset_color_schemes/{theme}/hilited_candidate_text_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 选中候选背景 · weasel.preset_color_schemes/{theme}/hilited_candidate_back_color | `preset_color_schemes/{theme}/hilited_candidate_back_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 选中候选阴影颜色 · weasel.preset_color_schemes/{theme}/hilited_candidate_shadow_color | `preset_color_schemes/{theme}/hilited_candidate_shadow_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 高亮区域阴影颜色 · weasel.preset_color_schemes/{theme}/hilited_shadow_color | `preset_color_schemes/{theme}/hilited_shadow_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 候选阴影颜色 · weasel.preset_color_schemes/{theme}/candidate_shadow_color | `preset_color_schemes/{theme}/candidate_shadow_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 候选边框颜色 · weasel.preset_color_schemes/{theme}/candidate_border_color | `preset_color_schemes/{theme}/candidate_border_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 选中候选边框颜色 · weasel.preset_color_schemes/{theme}/hilited_candidate_border_color | `preset_color_schemes/{theme}/hilited_candidate_border_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 标签颜色 · weasel.preset_color_schemes/{theme}/label_color | `preset_color_schemes/{theme}/label_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 高亮标签颜色 · weasel.preset_color_schemes/{theme}/hilited_label_color | `preset_color_schemes/{theme}/hilited_label_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 注释文字颜色 · weasel.preset_color_schemes/{theme}/comment_text_color | `preset_color_schemes/{theme}/comment_text_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 选中注释颜色 · weasel.preset_color_schemes/{theme}/hilited_comment_text_color | `preset_color_schemes/{theme}/hilited_comment_text_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 选中标记颜色 · weasel.preset_color_schemes/{theme}/hilited_mark_color | `preset_color_schemes/{theme}/hilited_mark_color` | `color` | 颜色选择器。显示颜色及实际引擎色值，遵循此前端的通道顺序和透明度规则。 |
| 主题名称 · weasel.preset_color_schemes/{theme}/name | `preset_color_schemes/{theme}/name` | `string` | 自由文本或动态资源标识，从已安装资源中选择并保留未知值。显示名 |
| 主题作者 · weasel.preset_color_schemes/{theme}/author | `preset_color_schemes/{theme}/author` | `string` | 自由文本或动态资源标识，从已安装资源中选择并保留未知值。作者元数据 |
| 预编辑光标位于开头 · fcitx5.conf/rime.conf:PreeditCursorPositionAtBeginning | `conf/rime.conf:PreeditCursorPositionAtBeginning` | `boolean` | true 将嵌入预编辑光标固定在开头；false 使用当前预编辑光标位置。 |
| 重新部署快捷键 · fcitx5.conf/rime.conf:Deploy | `conf/rime.conf:Deploy` | `key[]` | 结构化值。按成员和顺序编辑，保留未知成员。Fcitx INI/配置 API，非 Rime YAML；部署快捷键 |
| 同步快捷键 · fcitx5.conf/rime.conf:Synchronize | `conf/rime.conf:Synchronize` | `key[]` | 结构化值。按成员和顺序编辑，保留未知成员。Fcitx INI/配置 API，非 Rime YAML；同步快捷键 |
| 从方案读取西文模式名称 · fcitx5.conf/rime.conf:LatinModeNameFromSchema | `conf/rime.conf:LatinModeNameFromSchema` | `boolean` | true 从方案获取西文模式名称；false 使用 Fcitx 侧默认名称。 |
| 打开用户数据目录 · fcitx5.conf/rime.conf:UserDataDir | `conf/rime.conf:UserDataDir` | `action` | 结构化值。按成员和顺序编辑，保留未知成员。Fcitx INI/配置 API，非 Rime YAML；ExternalOption，是打开目录操作，不是可更改目录设置 |
| 按应用覆盖选项 · fcitx5.fcitx5.yaml:app_options/{app_id}/{option} | `fcitx5.yaml:app_options/{app_id}/{option}` | `boolean` | true 开启“按应用覆盖选项”，false 关闭此功能。app_id 来自 Fcitx 输入上下文；X11/Wayland 标识差异待实机验证 |
| 横向候选列表 · ibus.style/horizontal | `style/horizontal` | `boolean` | true 开启“横向候选列表”，false 关闭此功能。ibus_rime.yaml；横向候选；缺省可使用系统方向 |
| 行内预编辑 · ibus.style/inline_preedit | `style/inline_preedit` | `boolean` | true 开启“行内预编辑”，false 关闭此功能。ibus_rime.yaml；预编辑嵌入输入框 |
| 状态提示 · ibus.style/status_hint | `style/status_hint` | `boolean` | true 在光标附近显示输入状态提示；false 隐藏此状态提示。 |
| Lua 处理器 · lua.processor | `engine/processors` | `ordered-list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。插入 lua_processor@<入口>；自动 require 入口可用 *<模块>。保留其他组件与顺序；脚本具体位置由其说明确定。 |
| Lua 分段器 · lua.segmentor | `engine/segmentors` | `ordered-list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。插入 lua_segmentor@<入口>；自动 require 入口可用 *<模块>。保留其他组件与顺序；脚本具体位置由其说明确定。 |
| Lua 翻译器 · lua.translator | `engine/translators` | `ordered-list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。插入 lua_translator@<入口>；自动 require 入口可用 *<模块>。保留其他组件与顺序；脚本具体位置由其说明确定。 |
| Lua 过滤器 · lua.filter | `engine/filters` | `ordered-list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。插入 lua_filter@<入口>；自动 require 入口可用 *<模块>。保留其他组件与顺序；脚本具体位置由其说明确定。 |
| Lua 入口 · lua.entry | `component-token:lua_<kind>@<entry>` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。普通入口从 Lua 全局取值；*模块 通过 require 加载；进一步 *字段可访问子表。此行为不表示所有旧版本均支持。 |
| Lua 模块文件 · lua.script_resource | `resource:lua/?.lua \| lua/?/init.lua` | `resource-path` | 自由文本或动态资源标识，保留空字符串与未设置的区别。加载搜索路径先用户数据目录的 lua 子目录，再共享数据目录的 lua 子目录；不是 YAML 参数。 |
| Lua 初始化文件 · lua.bootstrap_resource | `resource:rime.lua` | `resource-path` | 自由文本或动态资源标识，保留空字符串与未设置的区别。用户目录 rime.lua 优先；不存在时才加载共享目录 rime.lua。不是必须为每个自动加载模块新增的配置。 |
| 语法模型标识 · octagram.language | `grammar/language` | `string` | 自由文本或动态资源标识，从已安装资源中选择并保留未知值。源码初值：未配置则不载入模型；实际生效值还受方案/补丁影响。填写模型标识，不带 .gram 后缀。 |
| 搭配最大长度 · octagram.collocation_max_length | `grammar/collocation_max_length` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。源码初值：4；实际生效值还受方案/补丁影响。高级参数；不臆造上游未定义的范围。 |
| 搭配最小长度 · octagram.collocation_min_length | `grammar/collocation_min_length` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。源码初值：3；实际生效值还受方案/补丁影响。高级参数；不臆造上游未定义的范围。 |
| 搭配惩罚 · octagram.collocation_penalty | `grammar/collocation_penalty` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。源码初值：-12；实际生效值还受方案/补丁影响。高级参数；不臆造上游未定义的范围。 |
| 非搭配惩罚 · octagram.non_collocation_penalty | `grammar/non_collocation_penalty` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。源码初值：-12；实际生效值还受方案/补丁影响。高级参数；不臆造上游未定义的范围。 |
| 弱搭配惩罚 · octagram.weak_collocation_penalty | `grammar/weak_collocation_penalty` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。源码初值：-24；实际生效值还受方案/补丁影响。高级参数；不臆造上游未定义的范围。 |
| 后部惩罚 · octagram.rear_penalty | `grammar/rear_penalty` | `number` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。源码初值：-18；实际生效值还受方案/补丁影响。高级参数；不臆造上游未定义的范围。 |
| 上下文建议 · octagram.contextual_suggestions | `{translator_namespace}/contextual_suggestions` | `boolean` | true 开启“上下文建议”，false 关闭此功能。核心设置的交叉入口，与核心 catalog 共用状态；并非 Octagram 私有字段。 |
| 语法模型文件 · octagram.model_resource | `resource:<grammar/language>.gram` | `resource-path` | 自由文本或动态资源标识，从已安装资源中选择并保留未知值。通过引擎 ResourceResolver 解析；资源管理跟随目标前端用户/共享数据目录。不硬编码应用自己的资源目录。 |
| 预测处理器 · predict.processor | `engine/processors` | `ordered-list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。加入 predictor，按上游说明置于 key_binder 之前；不得覆盖整条已有列表。 |
| 预测翻译器 · predict.translator | `engine/translators` | `ordered-list<string>` | 结构化值。按成员和顺序编辑，保留未知成员。加入 predict_translator；保留其他翻译器与已有顺序。 |
| 预测开关定义 · predict.switch | `switches/[name=prediction]` | `map` | 结构化值。按成员和顺序编辑，保留未知成员。用 name=prediction 的 switch 定义状态名称及可选 reset；这是按名称定位的 UI 模板，不是字面 YAML 路径。运行时 prediction 状态与持久默认值分开。 |
| 预测数据库 · predict.db | `predictor/db` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。源码初值：predict.db；文件名包含扩展名；用户/共享数据目录中的数据库。 |
| 最多预测候选数 · predict.max_candidates | `predictor/max_candidates` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。源码初值：0；表示不限制；0 的语义由上游 README 确认。 |
| 连续预测次数上限 · predict.max_iterations | `predictor/max_iterations` | `integer` | 数值输入，显示单位、约束及特殊值；未设置与 0 区分。源码初值：0；表示不限制；0 的语义由上游 README 确认。 |
| 预测模型文件 · predict.db_resource | `resource:<predictor/db>` | `resource-path` | 自由文本或动态资源标识，保留空字符串与未设置的区别。默认 predict.db；这是模块数据文件，不是用户学习词典，不提供用户词典 API 导入导出。 |
| 中文状态图标 · weasel.schema.icon | `schema/icon` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。首选字段；不存在时读取 schema/zhung_icon。方案配置字段；文件按用户数据目录优先、共享目录后备查找。不是相对于 .schema.yaml 所在子目录。 |
| 中文状态图标兼容字段 · weasel.schema.zhung_icon | `schema/zhung_icon` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。兼容后备字段；schema/icon 优先。新设置优先写 icon，但保留用户既有字段。方案配置字段；文件按用户数据目录优先、共享目录后备查找。不是相对于 .schema.yaml 所在子目录。 |
| 西文状态图标 · weasel.schema.ascii_icon | `schema/ascii_icon` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。方案配置字段；文件按用户数据目录优先、共享目录后备查找。不是相对于 .schema.yaml 所在子目录。 |
| 全角状态图标 · weasel.schema.full_icon | `schema/full_icon` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。方案配置字段；文件按用户数据目录优先、共享目录后备查找。不是相对于 .schema.yaml 所在子目录。 |
| 半角状态图标 · weasel.schema.half_icon | `schema/half_icon` | `string` | 自由文本或动态资源标识，保留空字符串与未设置的区别。方案配置字段；文件按用户数据目录优先、共享目录后备查找。不是相对于 .schema.yaml 所在子目录。 |

## 复杂字段的控件边界

- engine-119、120、131、132、133、135～138 使用按键映射表，选项表只限定每一行的动作。
- key_binder/bindings 使用条件规则编辑器，accept 录制快捷键，send/send_sequence/select/toggle/set_option/unset_option 按真实能力区分，保留未知成员。
- switches 使用状态组编辑器，reset 显示状态标签、写入索引。switcher/save_options 使用多选，switcher/hotkeys 使用快捷键列表。
- 管线使用组件排序表，支持 @实例名与条件。不能使用普通多选以免丢失顺序或重复实例。
- 标点映射提供单个字符、候选列表、直接提交、成对符号模式，识别规则保留正则与命名空间。
- OpenCC、词典、语法模型和预测模型使用已安装资源选择器并显示依赖状态。
- app_options 使用应用列表、三态开关和平台能力检测。未设置、false、true 分别表达继承、关闭、开启。
- 布局的横纵排列与文字方向分别呈现，冲突字段集中解释，不能用同一组二选一掩盖组合。

## 通知与输入状态的组合取值

- Weasel show_notifications 接受 true、false 或字符串列表。true 开启全部通知，false 关闭全部通知。[列表按运行时 option 名匹配](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L1087-L1114)，可用 always 表示所有类别，现有未知名称原样保留。全角切换通知使用 full_shape 状态名。
- switches 中 ascii_mode、full_shape、ascii_punct 等属于状态名。二态开关通常使用 reset=0/1，具体中文状态标签必须读取方案 states，不能假设所有方案索引方向相同。全角／半角与中文／西文标点是两个独立开关。
- app_options 的 ascii_mode、inline、no_inline、vim_mode 等按已检测平台能力提供三态开关，鼠须管的 no_inline=true 禁止行内候选，未强制 inline 时还会禁止行内预编辑。false 解除此项限制，未指定沿用平台策略。见[鼠须管应用选项处理](https://github.com/rime/squirrel/blob/822ed9069eb1a5f7895dde18dbfb383561cb1a05/sources/SquirrelInputController.swift#L455-L464)。

## 核对范围

依据项目 work/reference 中记录的 librime、Squirrel、Weasel、Fcitx5-Rime 和 IBus-Rime 固定源码快照核对，来源与提交号沿用每条字段的 source_url。实际安装版本需要能力检测，新增或未知字段须保留。[关于页](../design/about.md)复用动作说明，并单独标明已部署快捷键的来源与时效。
