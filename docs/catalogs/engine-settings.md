# librime 引擎与词典配置目录

本目录是产品“全部配置”的**已核实字段基线**，不是所有版本、前端及第三方插件配置的静态全集。当前收录 **179 条字段或动态路径模板**；父容器与子字段分别计数，不能当作独立开关数或覆盖率。

- 检索日期：2026-12-24。
- 上游：`rime/librime`，固定提交 `d7292702c7177d080fca037bb372146c5fb4df5b`，提交日期 2026-12-22；本次读取 master 快照，**并未把它认定为各平台当前稳定发行版**。
- 可复核源目录：`work/reference/librime/`；目录生成及核验脚本：该目录下 `build_settings_inventory.py`。
- [机器可读 CSV](engine-settings.csv)：包含路径、类型、中文含义、控件、作用域、依赖、备注、固定提交源码链接。`verified` 是固定路径已核实，`template` 是动态路径的读取模板已核实；`needs-review` 表示读点真实但产品适配或完整语义尚待确认。均不表示用户机器已经具备该能力。
- 每行源码锚点指向字段读取或消费位置。控件是产品呈现建议，**不是上游 UI API**；这里不为未检查的旧版本推断最小版本号。

## 目录解释与产品约束

1. `<translator_ns>` 是实例命名空间，例如 `table_translator@custom_phrase` 对应 `custom_phrase/…`；普通 script/table 默认 `translator`。`@<index>` 是 Rime 列表路径记法，实施时必须防止外部编辑改变索引后误改条目。`<pipeline>` 为 processors/segmentors/translators/filters。
2. 有些组件会改变默认命名空间：反查使用 `reverse_lookup`，简化使用 `simplifier`，历史使用 `history`。`TagMatching` 却读取原始 ticket namespace；应优先支持显式 `@实例名`，不能统一把所有 filter 字段机械移到 simplifier。依据：[Ticket](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/ticket.cc#L14-L23)、[TagMatching](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/filter_commons.cc#L14-L25)。
3. “未设置/继承”“显式空字符串”“空列表”“false”“0”“null/删除”分别建模。GUI 的恢复默认应移除对应用户覆盖，不应写入一个猜测的值。每个字段同时显示源覆盖、已部署有效值和未部署变更；默认值须取当前引擎及当前资源，不能只照抄本快照。
4. 每个列表支持增删与排序；map 支持动态键；异构节点支持类型选择和递归表单。规则、正则、取码公式保留原文并提供样例预览，**预览不能替代引擎校验**。这仍是图形配置工具，无需内置 YAML 代码编辑器。
5. 新增或未知字段默认保留。类型可确定时提供通用字段控件；语义未知时明确标记“未验证”，无法安全表示的节点只读预览。导入任意 YAML 并不自动等于完整支持任意插件。
6. 源补丁编辑遵循 `__include`、`__patch`、列表追加、引用、可选引用及编译器插件。字典头部是另一种编译输入，不能假定所有 schema 补丁语义都适用。官方语义文档：[Rime Configuration](https://github.com/rime/home/wiki/Configuration)；其页面历史较旧，以当前目标引擎试编译结果复核。
7. 全局 default 并非自动继承所有字段。此快照的 DefaultConfigPlugin 注入 menu、navigator、selector；ascii_composer 自己执行 default 回退，旧式 import_preset 另有行为。[默认配置插件](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/config/default_config_plugin.cc#L18-L44)。

## 核心组件与非配置状态

- 可配置主列表只有 `engine/processors`、`engine/segmentors`、`engine/translators`、`engine/filters`。本快照的 shape_formatter 和 shape_processor 自动创建，**没有据此列出虚构的 `engine/formatters` 或 `engine/post_processors`**。[创建代码](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/engine.cc#L582-L617)。
- 可注册的核心组件清单来自 [gears_module](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/gears_module.cc#L46-L99)：除了有参数的组件，也有主要靠列表启用的 `echo_translator`、`uniquifier`、`single_char_filter`、`ascii_segmentor`、`fallback_segmentor` 等。插件能增加或替换组件；本目录不把静态注册清单当作已装能力。
- `ascii_mode`、`full_shape`、`ascii_punct`、`simplification`、`extended_charset`、`private_mode` 等是运行时 option 名称，通常经 switches、前端或 API 操作；不是自动存在的顶层 YAML 布尔键。`_vertical`、`_linear`、`_horizontal` 等属于前端与引擎协作状态，不应作为普通用户配置开关写入。
- Memory 在 `private_mode` 为真时跳过学习处理。界面若要提供“暂停学习”，必须明确方案 reset、当前会话及前端能力范围，不能生成不存在的 `translator/enable_user_dict_learning`；`enable_user_dict=false` 还会关闭用户词典查询。[Memory](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/memory.cc#L129-L143)、[UserDictionary](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/dict/user_dictionary.cc#L676-L701)。
- “模糊音”“简拼”“双拼”通常是 `speller/algebra` 的规则组合；不生成 `speller/fuzzy_pinyin`。规则预设只能应用到已识别方案，且要保留用户自定义规则及顺序。[拼写索引编译](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/dict/dict_compiler.cc#L420-L445)。
- `contextual_suggestions`、`enable_completion`、Predict 联想和 Octagram 语言模型不是同一个开关。Poet 动态申请 `grammar` 组件，本目录不冒充列出该外部实现的全部参数。[Poet](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/poet.cc#L75-L88)。

## 分类目录

下表是完整 CSV 的阅读版；每行可直接定位固定版本官方源码。一个字段可同时出现在常用配置和方案配置中，但都编辑同一个源补丁操作，不复制状态。

### 方案元信息（5）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `schema/name` | string | 方案显示名称；文本框 | 方案；方案可编译；不等同 schema_id；缺失时回退 ID | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/schema.cc#L30-L44) |
| `menu/page_size` | integer | 每页候选数；整数输入 | 方案；方案可编译；源码小于 1 回退 5；GUI 还需前端上限校验 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/schema.cc#L33-L47) |
| `menu/alternative_select_keys` | string | 候选选择键；按键字符序列 | 方案；方案可编译；按字符顺序对应候选编号 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/schema.cc#L37-L51) |
| `menu/alternative_select_labels` | list<string> | 候选标记；有序文本列表 | 方案；方案可编译；显示标签不同于真实选择键 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/schema.cc#L39-L53) |
| `menu/page_down_cycle` | boolean | 末页循环翻页；开关 | 方案；方案可编译；需要 selector 与前端按键配合 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/schema.cc#L46-L53) |

### 部署元信息（3）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `schema/schema_id` | string | 方案标识；只读或高级文本 | 方案；部署器；重命名影响文件与依赖引用 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/lever/deployment_tasks.cc#L385-L399) |
| `schema/version` | string | 方案版本；文本框 | 方案；部署器；保持字符串；用于配置更新 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/lever/deployment_tasks.cc#L226-L240) |
| `schema/dependencies` | list<string> | 依赖方案；方案多选列表 | 方案；部署器；并非 UI 启用方案列表；删除须检查反向引用 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/lever/deployment_tasks.cc#L269-L283) |

### 引擎管线（6）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `engine/processors` | list<string or map> | 按键处理器顺序；可排序组件列表 | 方案；组件已注册；顺序有语义；常用配置不直接暴露；支持组件实例后缀 @namespace | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/engine.cc#L583-L597) |
| `engine/segmentors` | list<string or map> | 分段器顺序；可排序组件列表 | 方案；组件已注册；顺序有语义；与 recognizer 标签和 translator 配合 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/engine.cc#L585-L599) |
| `engine/translators` | list<string or map> | 翻译器顺序；可排序组件列表 | 方案；组件已注册；顺序有语义；词库加载由具体组件决定 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/engine.cc#L587-L601) |
| `engine/filters` | list<string or map> | 过滤器顺序；可排序组件列表 | 方案；组件已注册；顺序有语义；去重和转换先后会改变候选 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/engine.cc#L589-L603) |
| `engine/<pipeline>/@<index>/name` | string | 条件组件名称；组件选择器 | 方案；组件已注册；顺序有语义；map 形式的 name；本快照功能须能力检测 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/engine.cc#L493-L507) |
| `engine/<pipeline>/@<index>/when` | string or map | 组件启用条件；递归条件表单 | 方案；组件已注册；顺序有语义；option 字符串可带 !；或 option/value；或 all_of/any_of/none_of；深度限制 32 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/engine.cc#L406-L420) |

### 方案开关（6）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `switches` | list<map> | 方案开关列表；有序开关卡片 | 方案；实际组件消费相应 runtime option；切换状态和设置默认值是不同动作 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/switches.cc#L43-L57) |
| `switches/@<index>/name` | string | 二态开关的 option 名称；已知选项选择或文本 | 方案；实际组件消费相应 runtime option；与 options 互斥；自定义名称合法但未必被组件消费 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/switches.cc#L18-L32) |
| `switches/@<index>/options` | list<string> | 多态互斥选项；有序选项列表 | 方案；实际组件消费相应 runtime option；同一组的多个 option 名 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/switches.cc#L19-L33) |
| `switches/@<index>/reset` | integer | 切换方案时重置状态；状态选择及不重置 | 方案；实际组件消费相应 runtime option；未设置表示不主动 reset；不能用 false 代替删除 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/switches.cc#L9-L23) |
| `switches/@<index>/states` | list<string> | 状态标签；有序文本列表 | 方案；实际组件消费相应 runtime option；按状态索引对应 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/switches.cc#L145-L159) |
| `switches/@<index>/abbrev` | list<string> | 状态缩写；有序文本列表 | 方案；实际组件消费相应 runtime option；缺失时可使用状态标签首个 Unicode 字符 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/switches.cc#L150-L164) |

### 方案选择与保存（8）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `schema_list` | list<map> | 启用方案及顺序；可排序方案列表 | 全局 default；切换器；安装文件与启用独立；列表条目包含 schema | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/switcher.cc#L147-L161) |
| `schema_list/@<index>/schema` | string | 启用方案 ID；方案选择器 | 全局 default；切换器；引用已安装方案 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/switcher.cc#L127-L141) |
| `schema_list/@<index>/case` | list<string> | 方案条件显示；配置布尔路径列表 | 全局 default；切换器；每个路径值必须为真；与组件 runtime when 不同 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/switcher.cc#L130-L144) |
| `switcher/caption` | string | 切换器标题；文本框 | 全局 default；切换器；空值使用引擎默认 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/switcher.cc#L266-L280) |
| `switcher/hotkeys` | list<string> | 唤出切换器快捷键；快捷键列表 | 全局 default；切换器；Rime KeyEvent 格式 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/switcher.cc#L269-L283) |
| `switcher/save_options` | list<string> | 保存的运行时选项；选项多选 | 全局 default；切换器；持久化状态不是默认 reset | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/switcher.cc#L278-L292) |
| `switcher/fold_options` | boolean | 折叠切换选项；开关 | 全局 default；切换器；依赖切换器界面 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/switcher.cc#L287-L301) |
| `switcher/fix_schema_list_order` | boolean | 固定方案列表顺序；开关 | 全局 default；切换器；否则可能按使用记录排序 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/switcher.cc#L288-L302) |

### 切换器呈现（4）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `switcher/option_list_prefix` | string | 选项摘要前缀；文本框 | 全局 default；switch_translator；作用于切换器摘要 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/switch_translator.cc#L176-L190) |
| `switcher/option_list_suffix` | string | 选项摘要后缀；文本框 | 全局 default；switch_translator；作用于切换器摘要 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/switch_translator.cc#L177-L191) |
| `switcher/option_list_separator` | string | 选项摘要分隔符；文本框 | 全局 default；switch_translator；允许空字符串 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/switch_translator.cc#L178-L192) |
| `switcher/abbreviate_options` | boolean | 使用选项缩写；开关 | 全局 default；switch_translator；读取 switches 的 abbrev 或状态首字 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/switch_translator.cc#L167-L181) |

### 拼写与编码（9）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `speller/alphabet` | string | 编码字母表；字符集合输入 | 方案；speller；部分字段也被 abc_segmentor 消费；不是语言选择 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/speller.cc#L59-L73) |
| `speller/delimiter` | string | 音节分隔字符；字符集合输入 | 方案；speller；部分字段也被 abc_segmentor 消费；空字符串与继承不能混淆 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/speller.cc#L49-L63) |
| `speller/initials` | string | 可作为首码的字符；字符集合输入 | 方案；speller；部分字段也被 abc_segmentor 消费；空值回退 alphabet | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/speller.cc#L77-L91) |
| `speller/finals` | string | 末码字符；字符集合输入 | 方案；speller；部分字段也被 abc_segmentor 消费；影响新音节判定 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/speller.cc#L60-L74) |
| `speller/max_code_length` | integer | 最大编码长度；整数输入 | 方案；speller；部分字段也被 abc_segmentor 消费；结合自动选择策略 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/speller.cc#L29-L43) |
| `speller/auto_select` | boolean | 自动选择候选；开关 | 方案；speller；部分字段也被 abc_segmentor 消费；配合码长与候选条件 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/speller.cc#L47-L61) |
| `speller/use_space` | boolean | 将空格纳入拼写处理；开关 | 方案；speller；部分字段也被 abc_segmentor 消费；与候选选择空格冲突需校验 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/speller.cc#L81-L95) |
| `speller/auto_select_pattern` | string | 自动选择编码模式；正则输入及样例 | 方案；speller；部分字段也被 abc_segmentor 消费；原文规则应保留 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/speller.cc#L83-L97) |
| `speller/auto_clear` | string enum | 清码策略；下拉选择 | 方案；speller；部分字段也被 abc_segmentor 消费；auto/manual/max_length；未知值原样保留 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/speller.cc#L86-L100) |

### 拼写编译（1）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `speller/algebra` | list<string> | 拼写运算规则；可排序规则表 | 方案；编译时；字典与 prism 编译；模糊音/简拼/双拼由规则表达；规则顺序有语义；修改需重新编译 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/dict/dict_compiler.cc#L15-L29) |

### 分段（1）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `abc_segmentor/extra_tags` | list<string> | 额外分段标签；标签列表 | 方案；abc_segmentor；保留 abc 与自定义标签协作 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/abc_segmentor.cc#L26-L40) |

### 前后缀分段（6）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `<affix_ns>/tag` | string | 目标分段标签；标签选择 | 方案组件实例；affix_segmentor@<affix_ns>；实例 namespace 未指定时为 segmentor | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/affix_segmentor.cc#L17-L31) |
| `<affix_ns>/prefix` | string | 起始前缀；文本框 | 方案组件实例；affix_segmentor@<affix_ns>；与识别规则配合 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/affix_segmentor.cc#L22-L36) |
| `<affix_ns>/suffix` | string | 结束后缀；文本框 | 方案组件实例；affix_segmentor@<affix_ns>；与分段退出行为配合 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/affix_segmentor.cc#L23-L37) |
| `<affix_ns>/tips` | string | 开始提示；文本框 | 方案组件实例；affix_segmentor@<affix_ns>；提示文字 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/affix_segmentor.cc#L24-L38) |
| `<affix_ns>/closing_tips` | string | 结束提示；文本框 | 方案组件实例；affix_segmentor@<affix_ns>；提示文字 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/affix_segmentor.cc#L25-L39) |
| `<affix_ns>/extra_tags` | list<string> | 附加分段标签；标签列表 | 方案组件实例；affix_segmentor@<affix_ns>；用于翻译器路由 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/affix_segmentor.cc#L26-L40) |

### 识别规则（2）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `<recognizer_ns>/patterns` | map<string,string> | 识别标签到正则映射；可增删规则表 | 方案组件实例；recognizer 与 matcher 配合；默认 namespace 为 recognizer；匹配顺序不应由 YAML map 展示顺序臆测 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/recognizer.cc#L36-L50) |
| `<recognizer_ns>/use_space` | boolean | 允许空格参与识别；开关 | 方案组件实例；recognizer 与 matcher 配合；默认 namespace 为 recognizer | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/recognizer.cc#L80-L94) |

### 通用翻译器（13）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `<translator_ns>/delimiter` | string | 翻译器分隔符；字符集合输入 | 方案组件实例；TranslatorOptions 的消费者；并非任意插件；缺失时读 speller/delimiter；仍空时使用空格 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/translator_commons.cc#L121-L135) |
| `<translator_ns>/contextual_suggestions` | boolean | 按上下文加权建议；开关 | 方案组件实例；TranslatorOptions 的消费者；并非任意插件；实际效果依赖 grammar 组件与模型；不等于安装 Octagram | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/translator_commons.cc#L123-L137) |
| `<translator_ns>/enable_completion` | boolean | 编码补全；开关 | 方案组件实例；TranslatorOptions 的消费者；并非任意插件；具体 translator 有不同默认 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/translator_commons.cc#L125-L139) |
| `<translator_ns>/strict_spelling` | boolean | 严格拼写处理；开关 | 方案组件实例；TranslatorOptions 的消费者；并非任意插件；效果依赖翻译器及拼写属性 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/translator_commons.cc#L127-L141) |
| `<translator_ns>/initial_quality` | number | 初始候选质量；数值输入 | 方案组件实例；TranslatorOptions 的消费者；并非任意插件；不是固定排序名次或频率 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/translator_commons.cc#L128-L142) |
| `<translator_ns>/max_sentences` | integer | 整句候选上限；整数输入 | 方案组件实例；TranslatorOptions 的消费者；并非任意插件；本快照夹在 1 到 100 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/translator_commons.cc#L130-L144) |
| `<translator_ns>/sentence_cutoff_threshold` | number | 整句候选截断阈值；数值输入 | 方案组件实例；TranslatorOptions 的消费者；并非任意插件；高级参数；结合 max_sentences | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/translator_commons.cc#L132-L146) |
| `<translator_ns>/preedit_format` | list<string> | 编码显示变换；可排序规则表 | 方案组件实例；TranslatorOptions 的消费者；并非任意插件；只改 preedit 呈现不等于 speller/algebra | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/translator_commons.cc#L135-L149) |
| `<translator_ns>/comment_format` | list<string> | 候选注释变换；可排序规则表 | 方案组件实例；TranslatorOptions 的消费者；并非任意插件；原文规则可编辑并预览 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/translator_commons.cc#L137-L151) |
| `<translator_ns>/disable_user_dict_for_patterns` | list<string> | 禁用用户词典的编码模式；正则列表 | 方案组件实例；TranslatorOptions 的消费者；并非任意插件；按输入模式禁用；不是全局学习开关 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/translator_commons.cc#L140-L154) |
| `<translator_ns>/tag` | string | 主要分段标签；标签选择 | 方案组件实例；TranslatorOptions 的消费者；并非任意插件；与 tags 有组合语义 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/translator_commons.cc#L142-L156) |
| `<translator_ns>/tags` | list<string> | 分段标签列表；标签列表 | 方案组件实例；TranslatorOptions 的消费者；并非任意插件；未配置 tag 时 tags 替换默认集合；最终空集合回退 abc | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/translator_commons.cc#L144-L158) |
| `<translator_ns>/dictionary_exclude` | list<string> | 字典词条排除表；文本列表 | 方案组件实例；TranslatorOptions 的消费者；并非任意插件；本快照的黑名单能力；须验证已装版本 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/translator_commons.cc#L159-L173) |

### 字典绑定（3）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `<translator_ns>/dictionary` | string | 系统词典 ID；已安装词典选择 | 方案组件实例；Dictionary 消费者；为空与未设置意义不同；资源须可加载 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/dict/dictionary.cc#L11-L25) |
| `<translator_ns>/prism` | string | 拼写索引 ID；资源选择 | 方案组件实例；Dictionary 消费者；缺失时回退 dictionary | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/dict/dictionary.cc#L300-L314) |
| `<translator_ns>/packs` | list<string> | 附加词典包；词典多选列表 | 方案组件实例；Dictionary 消费者；不同于 dict header/import_tables | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/dict/dictionary.cc#L298-L312) |

### 用户词典与记忆（3）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `<translator_ns>/enable_user_dict` | boolean | 启用用户词典；开关 | 方案组件实例；UserDictionary 消费者；常见 table/script translator；关闭同时影响查询及学习；不可标注为仅停止学习 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/dict/user_dictionary.cc#L679-L693) |
| `<translator_ns>/user_dict` | string | 用户词典 ID；词典选择或名称 | 方案组件实例；UserDictionary 消费者；常见 table/script translator；缺失可回退 dictionary；数据导入导出属于词库操作 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/dict/user_dictionary.cc#L21-L35) |
| `<translator_ns>/db_class` | string | 用户数据库后端类；检测到的后端选择 | 方案组件实例；UserDictionary 消费者；常见 table/script translator；不能任意替换；需已注册数据库组件与迁移策略 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/dict/user_dictionary.cc#L661-L675) |

### 音节式翻译器（8）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `<translator_ns>/spelling_hints` | integer | 拼写提示长度设置；整数输入 | 方案组件实例；script_translator；默认 namespace translator；与注释格式配合 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/script_translator.cc#L189-L203) |
| `<translator_ns>/max_word_length` | integer | 词长限制；整数输入 | 方案组件实例；script_translator；默认 namespace translator；按具体脚本翻译器规则解释 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/script_translator.cc#L190-L204) |
| `<translator_ns>/core_word_length` | integer | 核心词长度；整数输入 | 方案组件实例；script_translator；默认 namespace translator；本快照字段；须检测版本 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/script_translator.cc#L191-L205) |
| `<translator_ns>/always_show_comments` | boolean | 始终显示注释；开关 | 方案组件实例；script_translator；默认 namespace translator；与 spelling_hints 配合 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/script_translator.cc#L192-L206) |
| `<translator_ns>/enable_correction` | boolean | 拼写纠错；开关 | 方案组件实例；script_translator；默认 namespace translator；还需 corrector 与纠错索引；编译器有 translator/enable_correction 固定读点 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/script_translator.cc#L131-L145) |
| `<translator_ns>/enable_word_completion` | boolean | 词级补全；开关 | 方案组件实例；script_translator；默认 namespace translator；缺失时跟随 enable_completion | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/script_translator.cc#L195-L209) |
| `<translator_ns>/max_homophones` | integer | 同音候选限制；整数输入 | 方案组件实例；script_translator；默认 namespace translator；高级性能参数 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/script_translator.cc#L199-L213) |
| `<translator_ns>/canonicalize` | list<string> | 输入标准化规则；可排序规则表 | 方案组件实例；script_translator；默认 namespace translator；本快照字段；与编译期 algebra 不同 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/script_translator.cc#L91-L105) |

### 码表翻译器（7）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `<translator_ns>/enable_charset_filter` | boolean | 启用字集过滤；开关 | 方案组件实例；table_translator；默认 namespace translator；过滤机制与外部 charset 插件不可混同 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/table_translator.cc#L221-L235) |
| `<translator_ns>/enable_sentence` | boolean | 启用整句组词；开关 | 方案组件实例；table_translator；默认 namespace translator；依赖相应词典与 Poet | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/table_translator.cc#L223-L237) |
| `<translator_ns>/sentence_over_completion` | boolean | 整句优先于补全；开关 | 方案组件实例；table_translator；默认 namespace translator；影响候选比较 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/table_translator.cc#L224-L238) |
| `<translator_ns>/enable_encoder` | boolean | 启用自动造词编码器；开关 | 方案组件实例；table_translator；默认 namespace translator；还需用户词典和词典 header/encoder/rules | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/table_translator.cc#L226-L240) |
| `<translator_ns>/encode_commit_history` | boolean | 为提交历史编码；开关 | 方案组件实例；table_translator；默认 namespace translator；与 enable_encoder 联动 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/table_translator.cc#L227-L241) |
| `<translator_ns>/max_phrase_length` | integer | 最大短语长度；整数输入 | 方案组件实例；table_translator；默认 namespace translator；与词典 header 同名项作用域不同 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/table_translator.cc#L229-L243) |
| `<translator_ns>/max_homographs` | integer | 同码候选限制；整数输入 | 方案组件实例；table_translator；默认 namespace translator；本快照字段；须检测版本 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/table_translator.cc#L230-L244) |

### 反查翻译器（6）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `<reverse_translator_ns>/tag` | string | 反查输入标签；标签选择 | 方案组件实例；reverse_lookup_translator；默认 namespace reverse_lookup；默认 reverse_lookup | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/reverse_lookup_translator.cc#L96-L110) |
| `<reverse_translator_ns>/prefix` | string | 反查前缀；文本框 | 方案组件实例；reverse_lookup_translator；默认 namespace reverse_lookup；配合 recognizer/affix_segmentor | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/reverse_lookup_translator.cc#L115-L129) |
| `<reverse_translator_ns>/suffix` | string | 反查后缀；文本框 | 方案组件实例；reverse_lookup_translator；默认 namespace reverse_lookup；配合分段 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/reverse_lookup_translator.cc#L116-L130) |
| `<reverse_translator_ns>/tips` | string | 反查提示；文本框 | 方案组件实例；reverse_lookup_translator；默认 namespace reverse_lookup；提示文字 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/reverse_lookup_translator.cc#L63-L77) |
| `<reverse_translator_ns>/enable_completion` | boolean | 反查补全；开关 | 方案组件实例；reverse_lookup_translator；默认 namespace reverse_lookup；此组件默认与普通 translator 不同 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/reverse_lookup_translator.cc#L120-L134) |
| `<reverse_translator_ns>/target` | string | 被反查翻译器 namespace；实例选择 | 方案组件实例；reverse_lookup_translator；默认 namespace reverse_lookup；默认 translator；目标读取 target/dictionary | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/reverse_lookup_translator.cc#L136-L150) |

### 历史翻译器（4）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `<history_ns>/tag` | string | 历史输入标签；标签选择 | 方案组件实例；history_translator；默认 namespace history；默认 abc | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/history_translator.cc#L19-L33) |
| `<history_ns>/input` | string | 历史候选触发编码；文本框 | 方案组件实例；history_translator；默认 namespace history；精确匹配输入 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/history_translator.cc#L27-L41) |
| `<history_ns>/size` | integer | 历史条目数；整数输入 | 方案组件实例；history_translator；默认 namespace history；会话提交历史不等同用户词典 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/history_translator.cc#L19-L33) |
| `<history_ns>/initial_quality` | number | 历史候选初始质量；数值输入 | 方案组件实例；history_translator；默认 namespace history；排序分数 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/history_translator.cc#L19-L33) |

### 过滤器标签（1）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `<filter_ticket_ns>/tags` | list<string> | 允许处理的分段标签；标签列表 | 方案组件实例；TagMatching 的消费者；读取 ticket 原始 namespace；无 @ 时可能为 filter 而非 simplifier/reverse_lookup；建议明确 @实例名 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/filter_commons.cc#L18-L32) |

### 繁简和 OpenCC 转换（9）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `<simplifier_ns>/opencc_config` | string | OpenCC 配置资源；已安装资源选择 | 方案组件实例；simplifier 与 OpenCC 资源；默认 namespace simplifier；配置引用的字典链也必须存在 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/simplifier.cc#L167-L181) |
| `<simplifier_ns>/option_name` | string | 转换启用 option；开关定义选择 | 方案组件实例；simplifier 与 OpenCC 资源；默认 namespace simplifier；默认 simplification；还要在 switches 或其他机制控制状态 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/simplifier.cc#L51-L65) |
| `<simplifier_ns>/tips` | string enum | 转换提示范围；下拉选择 | 方案组件实例；simplifier 与 OpenCC 资源；默认 namespace simplifier；all/char/none | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/simplifier.cc#L40-L54) |
| `<simplifier_ns>/tip` | string enum | tips 旧别名；只读兼容提示 | 方案组件实例；simplifier 与 OpenCC 资源；默认 namespace simplifier；写入优先保留原键；不要同时生成冲突的 tips 与 tip | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/simplifier.cc#L42-L56) |
| `<simplifier_ns>/show_in_comment` | boolean | 转换内容显示于注释；开关 | 方案组件实例；simplifier 与 OpenCC 资源；默认 namespace simplifier；与提示策略配合 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/simplifier.cc#L47-L61) |
| `<simplifier_ns>/inherit_comment` | boolean | 继承原注释；开关 | 方案组件实例；simplifier 与 OpenCC 资源；默认 namespace simplifier；影响转换后候选说明 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/simplifier.cc#L48-L62) |
| `<simplifier_ns>/comment_format` | list<string> | 转换注释格式；可排序规则表 | 方案组件实例；simplifier 与 OpenCC 资源；默认 namespace simplifier；保持顺序 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/simplifier.cc#L49-L63) |
| `<simplifier_ns>/random` | boolean | 随机转换结果；开关 | 方案组件实例；simplifier 与 OpenCC 资源；默认 namespace simplifier；多候选映射行为 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/simplifier.cc#L50-L64) |
| `<simplifier_ns>/excluded_types` | list<string> | 排除候选类型；候选类型列表 | 方案组件实例；simplifier 与 OpenCC 资源；默认 namespace simplifier；自定义类型必须保留 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/simplifier.cc#L52-L66) |

### 反查过滤器（3）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `<reverse_filter_ns>/overwrite_comment` | boolean | 覆盖原注释；开关 | 方案组件实例；reverse_lookup_filter；默认 namespace reverse_lookup；与 append_comment 并存时覆盖优先 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/reverse_lookup_filter.cc#L55-L69) |
| `<reverse_filter_ns>/append_comment` | boolean | 追加反查注释；开关 | 方案组件实例；reverse_lookup_filter；默认 namespace reverse_lookup；覆盖关闭时追加 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/reverse_lookup_filter.cc#L56-L70) |
| `<reverse_filter_ns>/comment_format` | list<string> | 反查注释格式；可排序规则表 | 方案组件实例；reverse_lookup_filter；默认 namespace reverse_lookup；还有 dictionary 绑定；见字典消费模板 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/reverse_lookup_filter.cc#L57-L71) |

### 反查字典绑定（1）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `<reverse_filter_ns>/dictionary` | string | 反查目标字典 ID；已安装词典选择 | 方案组件实例；reverse_lookup_filter 或 reverse lookup 目标；需要可加载的反查数据库 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/dict/reverse_lookup_dictionary.cc#L21-L35) |

### 标点（6）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `punctuator/half_shape` | map<string,scalar or list or map> | 半角标点映射；输入键与输出定义表 | 方案；punctuator/punct_segmentor/punct_translator；定义支持单值/候选列表/commit/pair；映射键动态 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/punctuator.cc#L31-L45) |
| `punctuator/full_shape` | map<string,scalar or list or map> | 全角标点映射；输入键与输出定义表 | 方案；punctuator/punct_segmentor/punct_translator；由运行时 full_shape 决定；不是只替换 ASCII 字符 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/punctuator.cc#L31-L45) |
| `punctuator/symbols` | map<string,scalar or list or map> | 符号编码映射；符号规则表 | 方案；punctuator/punct_segmentor/punct_translator；识别器和符号资源协作 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/punctuator.cc#L36-L50) |
| `punctuator/digit_separators` | string | 数字分隔字符；字符集合输入 | 方案；punctuator/punct_segmentor/punct_translator；如小数点与时间分隔符 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/punctuator.cc#L40-L54) |
| `punctuator/digit_separator_action` | string | 数字分隔符行为；已知枚举与原值输入 | 方案；punctuator/punct_segmentor/punct_translator；源码只将 commit 映射为立即提交；其他值使用另一分支 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/punctuator.cc#L46-L60) |
| `punctuator/use_space` | boolean | 空格参与标点处理；开关 | 方案；punctuator/punct_segmentor/punct_translator；与拼写和选择冲突需校验 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/punctuator.cc#L60-L74) |

### 中西文切换（5）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `ascii_composer/good_old_caps_lock` | boolean | 保留 Caps Lock 传统行为；开关 | 方案覆盖；缺失回退 default；ascii_composer；前端键事件语义有差异 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/ascii_composer.cc#L289-L303) |
| `ascii_composer/inline_uppercase` | boolean | 大写字母内联西文；开关 | 方案覆盖；缺失回退 default；ascii_composer；本快照功能；版本检测 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/ascii_composer.cc#L236-L250) |
| `ascii_composer/inline_keypad` | boolean | 数字小键盘内联西文；开关 | 方案覆盖；缺失回退 default；ascii_composer；本快照功能；版本检测 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/ascii_composer.cc#L201-L215) |
| `ascii_composer/switch_key` | map<string,string> | 中西文切换键动作；按键与动作表 | 方案覆盖；缺失回退 default；ascii_composer；inline_ascii/commit_text/commit_code/clear/set_ascii_mode/unset_ascii_mode；部分 Caps_Lock 动作被归一为 clear | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/ascii_composer.cc#L367-L381) |
| `ascii_composer/bindings` | map<string,string> | 内联西文提交绑定；按键与动作表 | 方案覆盖；缺失回退 default；ascii_composer；动作 commit_raw_input/commit_raw_input_with_space/noop；不同于 key_binder 的列表 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/ascii_composer.cc#L24-L38) |

### 条件快捷键（9）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `key_binder/bindings` | list<map> | 条件按键绑定；可排序规则表 | 方案；key_binder；动作字段择一；有 when 与 accept | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/key_binder.cc#L60-L74) |
| `key_binder/bindings/@<index>/when` | string | 触发条件；下拉选择及原值 | 方案；key_binder；predicting/paging/has_menu/composing/always；按目标版本提供 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/key_binder.cc#L171-L185) |
| `key_binder/bindings/@<index>/accept` | string | 触发键；快捷键录入及文本 | 方案；key_binder；使用 Rime KeyEvent 格式 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/key_binder.cc#L174-L188) |
| `key_binder/bindings/@<index>/send` | string | 发送按键；快捷键录入及文本 | 方案；key_binder；与其他动作择一 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/key_binder.cc#L189-L203) |
| `key_binder/bindings/@<index>/send_sequence` | string | 发送按键序列；键序列表 | 方案；key_binder；保留引擎序列语法 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/key_binder.cc#L198-L212) |
| `key_binder/bindings/@<index>/toggle` | string | 翻转运行时 option；option 选择 | 方案；key_binder；不是修改配置文件本身 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/key_binder.cc#L205-L219) |
| `key_binder/bindings/@<index>/set_option` | string | 设为启用的 option；option 选择 | 方案；key_binder；对 radio group 有专门处理 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/key_binder.cc#L209-L223) |
| `key_binder/bindings/@<index>/unset_option` | string | 设为禁用的 option；option 选择 | 方案；key_binder；对 radio group 可回退默认项 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/key_binder.cc#L213-L227) |
| `key_binder/bindings/@<index>/select` | string | 切换方案；方案选择 | 方案；key_binder；支持 .next | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/key_binder.cc#L217-L231) |

### 编辑器（2）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `editor/char_handler` | string enum | 未处理字符行为；下拉选择 | 方案；express_editor 或 fluid_editor；direct_commit/add_to_input/noop | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/editor.cc#L37-L51) |
| `editor/bindings` | map<string,string> | 编辑动作按键；按键与动作表 | 方案；express_editor 或 fluid_editor；confirm/toggle_selection/commit_comment/commit_raw_input/commit_script_text/commit_composition/revert/back/back_syllable/delete_candidate/delete/cancel/noop | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/editor.cc#L73-L87) |

### 光标导航（3）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `navigator/bindings` | map<string,string> | 横向导航键；按键与动作表 | 方案；default 可继承；navigator；引擎内置导航动作；不是条件规则列表 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/navigator.cc#L69-L83) |
| `navigator/vertical/bindings` | map<string,string> | 纵向导航键；按键与动作表 | 方案；default 可继承；navigator；依赖前端 _vertical option | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/navigator.cc#L70-L84) |
| `navigator/syllable_jump_position` | string | 音节跳转位置；下拉选择 | 方案；default 可继承；navigator；before_delimiter 或其他值走 after 行为 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/navigator.cc#L72-L86) |

### 候选选择（4）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `selector/bindings` | map<string,string> | 普通候选选择键；按键与动作表 | 方案；default 可继承；selector；前端报告候选布局；previous_candidate/next_candidate/previous_page/next_page/home/end/noop | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/selector.cc#L102-L116) |
| `selector/linear/bindings` | map<string,string> | 单行候选选择键；按键与动作表 | 方案；default 可继承；selector；前端报告候选布局；依赖 _linear 或 _horizontal | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/selector.cc#L103-L117) |
| `selector/vertical/bindings` | map<string,string> | 纵向候选选择键；按键与动作表 | 方案；default 可继承；selector；前端报告候选布局；依赖 _vertical | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/selector.cc#L104-L118) |
| `selector/vertical/linear/bindings` | map<string,string> | 纵向单列选择键；按键与动作表 | 方案；default 可继承；selector；前端报告候选布局；与前端布局能力关联 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/selector.cc#L105-L119) |

### 传统并击（10）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `chord_composer/alphabet` | string | 并击字符表；字符集合输入 | 方案；chord_composer；前端需发送抬键事件；顺序参与编码 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/chord_composer.cc#L31-L45) |
| `chord_composer/use_control` | boolean | 使用 Control；开关 | 方案；chord_composer；前端需发送抬键事件；前端按键转发能力 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/chord_composer.cc#L35-L49) |
| `chord_composer/use_alt` | boolean | 使用 Alt；开关 | 方案；chord_composer；前端需发送抬键事件；前端按键转发能力 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/chord_composer.cc#L36-L50) |
| `chord_composer/use_shift` | boolean | 使用 Shift；开关 | 方案；chord_composer；前端需发送抬键事件；前端按键转发能力 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/chord_composer.cc#L37-L51) |
| `chord_composer/use_super` | boolean | 使用 Super；开关 | 方案；chord_composer；前端需发送抬键事件；前端按键转发能力 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/chord_composer.cc#L38-L52) |
| `chord_composer/use_caps` | boolean | 使用 Caps Lock；开关 | 方案；chord_composer；前端需发送抬键事件；前端按键转发能力 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/chord_composer.cc#L39-L53) |
| `chord_composer/finish_chord_on_first_key_release` | boolean | 首个抬键即结束并击；开关 | 方案；chord_composer；前端需发送抬键事件；影响并击边界 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/chord_composer.cc#L40-L54) |
| `chord_composer/algebra` | list<string> | 并击编码规则；可排序规则表 | 方案；chord_composer；前端需发送抬键事件；与 speller/algebra 不同 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/chord_composer.cc#L43-L57) |
| `chord_composer/output_format` | list<string> | 并击输出格式；可排序规则表 | 方案；chord_composer；前端需发送抬键事件；保持规则原文 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/chord_composer.cc#L44-L58) |
| `chord_composer/prompt_format` | list<string> | 并击提示格式；可排序规则表 | 方案；chord_composer；前端需发送抬键事件；保持规则原文 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/chord_composer.cc#L45-L59) |

### 流式并击（9）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `streaming_chord/initial_keys` | string | 声母区键符；字符集合输入 | 方案；streaming_chord_processor；本快照能力；前端抬键转发；与 key_map 对应 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/streaming_chord_processor.cc#L35-L49) |
| `streaming_chord/final_keys` | string | 韵母区键符；字符集合输入 | 方案；streaming_chord_processor；本快照能力；前端抬键转发；与 key_map 对应 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/streaming_chord_processor.cc#L36-L50) |
| `streaming_chord/chord_timeout_ms` | integer | 并击等待阈值；毫秒输入 | 方案；streaming_chord_processor；本快照能力；前端抬键转发；时间单位不可省略 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/streaming_chord_processor.cc#L37-L51) |
| `streaming_chord/chord_duration_ms` | integer | 并击持续阈值；毫秒输入 | 方案；streaming_chord_processor；本快照能力；前端抬键转发；时间单位不可省略 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/streaming_chord_processor.cc#L38-L52) |
| `streaming_chord/delimiter` | string | 流式分隔符；文本框 | 方案；streaming_chord_processor；本快照能力；前端抬键转发；缺失回退 speller 第一个非空格分隔符；显式空值允许 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/streaming_chord_processor.cc#L46-L60) |
| `streaming_chord/key_map` | map<string,string> | 物理键到并击键符；按键映射表 | 方案；streaming_chord_processor；本快照能力；前端抬键转发；目标读取第一个 Unicode 字符 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/streaming_chord_processor.cc#L62-L76) |
| `streaming_chord/dual_role_keys` | list<string> | 双功能键；快捷键列表 | 方案；streaming_chord_processor；本快照能力；前端抬键转发；未设置时从非字母并击键推导；空列表表示显式不设置 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/streaming_chord_processor.cc#L88-L102) |
| `streaming_chord/canonicalize` | list<string> | 并击标准化规则；可排序规则表 | 方案；streaming_chord_processor；本快照能力；前端抬键转发；保持顺序 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/streaming_chord_processor.cc#L109-L123) |
| `streaming_chord/actions` | map<string,string> | 动作后缀与按键；映射表 | 方案；streaming_chord_processor；本快照能力；前端抬键转发；长后缀优先匹配 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/streaming_chord_processor.cc#L117-L131) |

### 旧式预设导入（3）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `key_binder/import_preset` | string | 导入按键预设；配置资源选择 | 方案；编译时；配置编译器 preset 插件；本地 bindings 会追加到预设列表 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/config/legacy_preset_config_plugin.cc#L23-L37) |
| `punctuator/import_preset` | string | 导入标点预设；配置资源选择 | 方案；编译时；配置编译器 preset 插件；编译器包含合并语义；不能普通字典覆盖 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/config/legacy_preset_config_plugin.cc#L23-L37) |
| `recognizer/import_preset` | string | 导入识别预设；配置资源选择 | 方案；编译时；配置编译器 preset 插件；编译器包含合并语义 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/config/legacy_preset_config_plugin.cc#L23-L37) |

### 词典头部（9）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `name` | string | 词典 ID；文本框 | 词典 .dict.yaml 头部；字典编译器；不是普通 schema 参数；必需；与文件名和引用关联 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/dict/dict_settings.cc#L34-L48) |
| `version` | string | 词典版本；文本框 | 词典 .dict.yaml 头部；字典编译器；不是普通 schema 参数；必需；保留字符串 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/dict/dict_settings.cc#L34-L48) |
| `sort` | string | 词条排序方式；下拉选择 | 词典 .dict.yaml 头部；字典编译器；不是普通 schema 参数；常用 by_weight/original；要保留未知值 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/dict/dict_settings.cc#L54-L68) |
| `use_preset_vocabulary` | boolean | 使用预设词汇表；开关 | 词典 .dict.yaml 头部；字典编译器；不是普通 schema 参数；vocabulary 指定时也启用 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/dict/dict_settings.cc#L58-L72) |
| `vocabulary` | string | 预设词汇表 ID；词汇资源选择 | 词典 .dict.yaml 头部；字典编译器；不是普通 schema 参数；默认 essay；资源须存在 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/dict/dict_settings.cc#L59-L73) |
| `max_phrase_length` | integer | 词典生成最大词长；整数输入 | 词典 .dict.yaml 头部；字典编译器；不是普通 schema 参数；与 translator 同名字段不同作用域 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/dict/dict_settings.cc#L74-L88) |
| `min_phrase_weight` | number | 生成词汇最低权重；数值输入 | 词典 .dict.yaml 头部；字典编译器；不是普通 schema 参数；编译期过滤 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/dict/dict_settings.cc#L78-L92) |
| `import_tables` | list<string> | 导入码表；可排序词典列表 | 词典 .dict.yaml 头部；字典编译器；不是普通 schema 参数；自身表先加入；不得自引用 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/dict/dict_settings.cc#L86-L100) |
| `columns` | list<string> | 码表列定义；可排序列选择 | 词典 .dict.yaml 头部；字典编译器；不是普通 schema 参数；默认 text/code/weight；额外列如 stem 依消费者识别 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/dict/dict_settings.cc#L101-L115) |

### 词典造词编码（6）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `encoder/rules` | list<map> | 造词规则；可排序规则表 | 词典 .dict.yaml 头部；encoder；table translator 的动态造词也使用该词典设置；不是 translator/encoder 子树 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/algo/encoder.cc#L59-L73) |
| `encoder/rules/@<index>/formula` | string | 取码公式；公式输入及解释预览 | 词典 .dict.yaml 头部；encoder；table translator 的动态造词也使用该词典设置；公式是专用小语言；不要求用户编辑 YAML | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/algo/encoder.cc#L83-L97) |
| `encoder/rules/@<index>/length_equal` | integer | 精确词长；整数输入 | 词典 .dict.yaml 头部；encoder；table translator 的动态造词也使用该词典设置；与 length_in_range 择一 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/algo/encoder.cc#L88-L102) |
| `encoder/rules/@<index>/length_in_range` | list<integer> | 词长区间；最小及最大整数 | 词典 .dict.yaml 头部；encoder；table translator 的动态造词也使用该词典设置；必须两个值且最小不大于最大 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/algo/encoder.cc#L96-L110) |
| `encoder/exclude_patterns` | list<string> | 排除编码模式；正则列表 | 词典 .dict.yaml 头部；encoder；table translator 的动态造词也使用该词典设置；编译器正则方言 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/algo/encoder.cc#L56-L70) |
| `encoder/tail_anchor` | string | 尾部定位标记；文本框 | 词典 .dict.yaml 头部；encoder；table translator 的动态造词也使用该词典设置；影响取码公式解释 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/algo/encoder.cc#L66-L80) |

### 方案发行元信息（2）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `schema/author` | list<string> | 方案作者；只读信息或作者列表 | 方案；levers 方案信息读取；不改变输入行为；官方资源建议只读；用户自建方案可编辑 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/lever/switcher_settings.cc#L80-L94) |
| `schema/description` | string | 方案说明；多行文本 | 方案；levers 方案信息读取；不改变输入行为；不等同产品配置帮助说明 | [读取点](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/lever/switcher_settings.cc#L90-L104) |

### 同步安装设置待适配（2）

| 路径/模板 | 类型 | 用途与控件 | 依赖及语义 | 源码 |
|---|---|---|---|---|
| `sync_dir` | string path | Rime 同步根目录；只读说明 | 用户 installation.yaml 根字段。显式相对路径按引擎进程工作目录解析，修改目录不会迁移旧数据。默认值依版本和文件是否存在而异，详见下文。 | [1.16.0 读取点](https://github.com/rime/librime/blob/a251145d3aafa33871824a40bbec04c966bd8b56/src/rime/lever/deployment_tasks.cc#L82-L126) |
| `backup_config_files` | boolean | 同步时备份配置文件；只读说明 | 用户 installation.yaml 根字段。新进程默认 true，false 跳过配置备份，用户词典同步继续；同进程删除字段会保留此前读取的值。 | [1.16.0 读取点](https://github.com/rime/librime/blob/a251145d3aafa33871824a40bbec04c966bd8b56/src/rime/lever/deployment_tasks.cc#L82-L126) |

## 覆盖审计

本次对固定提交的 `src/**/*.cc` 与 `src/**/*.h` 全局扫描 `GetBool/GetInt/GetDouble/GetString/GetList/GetMap/GetItem/GetValue` 调用行：发现 **303 行、55 个文件**。这只是审计候选集，含访问器声明、泛型包装、字典数据结构和状态读取，**不是 303 个配置项，也不证明完整覆盖**。另对核心范围人工检查 `Get(...)`、`ConfigItemRef` 下标读取、动态 namespace、组件注册和共用绑定加载器。

| 审计分类 | 处理方式 |
|---|---|
| gear、dictionary、schema、switcher、engine、encoder 的已识别用户配置 | 归入本目录的固定路径或动态模板；同一路径多个读点不重复增加字段 |
| 命名空间、任意标签/按键/标点、case 所引用的动态布尔路径 | 保留模板与结构化 map/list；不能静态枚举每个合法键 |
| `installation.yaml` 的 `sync_dir`、`backup_config_files` | 已补入 CSV，状态 `needs-review`；真实读点已确认，平台目录授权、同步任务和回滚衔接尚待适配 |
| `installation_id`、`distribution_code_name`、`distribution_version`、`rime_version`、安装/更新时间 | 安装身份/生成元信息，默认只读；没有伪装成普通可编辑设置 |
| `user.yaml` 的 `var/option/*`、最近方案、访问时间和 `var/last_build_time` | 引擎状态，不列作源配置字段；必要时在诊断页只读 |
| `customization`、`__build_info`、版本变量读取、构建资源校验 | 生成信息与更新协议；由配置编译/事务层处理 |
| `__include`、`__patch`、`__append`、`__merge`、patch 列表路径 | 是编辑与编译语义，不是可与普通布尔项并列计数的独立用户偏好 |
| 通用 C/C++ Config API、`CustomSettings` 任意 key 转发、prism 数据 `GetValue` | 不是可新增到字段目录的具体用户配置 |
| Lua/Octagram/Predict、第三方动态组件 | 此仓库扫描无法完整覆盖，交由插件清单/元数据及安装能力探测 |

安装设置原始读点：[InstallationUpdate](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/lever/deployment_tasks.cc#L83-L125)。当前尚未证明存在一份可静态穷尽全部 Rime 生态字段的上游 schema；发布时应报告“目标版本已登记字段覆盖 + 未知节点保真”，不要写“全部插件配置 100% 支持”。

## 覆盖边界与后续验证

- 已核对核心 gear 的 GetBool/GetInt/GetDouble/GetString/GetList/GetMap、通过 ConfigMap/ConfigItemRef 读取的 switches/字典头部/快捷键子项，以及共用 KeyBindingProcessor 的动态 sections。未将日志文本或测试样例的任意键误计为支持字段。
- 已把源码中 namespace 模板和 map/list 容器列出；没有为动态 map 的每个可能键建立有限目录。规则字符串内的所有语法、所有按键名、全部 editor/selector 动作枚举、标点异构节点的全部嵌套变体还需专用校验器进一步结构化；保留原文是当前目录要求。
- 反查翻译器还复用通用 TranslatorOptions 与 Dictionary 字段，将其模板实例化为反查 namespace 即可，不能只显示“反查翻译器”小节的六项。若组件仅构造但不消费某个共用字段，不应把该字段宣传为有效功能。
- `schema/author`、`schema/description` 已作为 levers 消费的发行元数据补入，只读呈现与输入行为配置需分开。`user.yaml` 中最近方案、使用次数和保存 option 属引擎状态，不应当作用户配置项编辑。构建产物及校验信息默认只读。
- 未扫描 Lua、Octagram、Predict 及任意第三方插件内部配置；未覆盖 Squirrel、Weasel、Fcitx5/IBus 的前端设置；不包含 OpenCC JSON 内部完整 schema、二进制用户词典内容和系统输入法注册设置。
- 本次是源码和文档核验，没有运行三平台部署或验证所有字段组合。发布验收要建立“前端版本 + librime 版本 + 插件/资源版本”的能力矩阵，并用真实安装包回归。
- 不能仅凭版本字符串认定自定义构建能力。条件组件条目、streaming_chord、新增 canonicalize 等功能，在未知引擎上仅保留/预览，检测确认后再启用专用控件。


### 安装信息的版本差异与编辑资格

本机 Squirrel 所带 librime 1.16.0 已用完全合成的目录完成 9 个隔离用例、73 个断言。安装文件成功加载但缺少 `sync_dir` 时，默认目录为用户目录下的 `sync`。整个安装文件缺失时，新进程默认使用相对路径 `sync`，按进程工作目录解析。显式中文及空格绝对路径原样使用。固定 1.19.0 开发树补充了文件缺失时回退用户目录的逻辑。 [1.16.0 实现](https://github.com/rime/librime/blob/a251145d3aafa33871824a40bbec04c966bd8b56/src/rime/lever/deployment_tasks.cc#L82-L126) · [1.19.0 开发树](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/lever/deployment_tasks.cc#L98-L127)

`backup_config_files` 在新进程中默认开启。同一进程先读取 false、随后删除字段并更新安装信息，仍保持 false。备份仅扫描顶层 YAML 与 TXT，排除 Lua、子目录及带 customization 标记的普通 YAML，内容变化后覆盖同名备份。关闭配置备份后，完整同步入口仍执行用户词典同步任务。 [备份实现](https://github.com/rime/librime/blob/a251145d3aafa33871824a40bbec04c966bd8b56/src/rime/lever/deployment_tasks.cc#L527-L585) · [同步入口](https://github.com/rime/librime/blob/a251145d3aafa33871824a40bbec04c966bd8b56/src/rime_api_impl.h#L138-L145)

两字段继续保持 `needs-review` 与只读呈现。安装信息的事务、前端进程重新读取、回滚及跨平台目录权限仍待适配。配置核心拒绝通过任一补丁作用域设置或删除这两个根字段，保留已有草稿、未知配置与原始文件。
