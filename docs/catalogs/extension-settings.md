# 扩展模块配置目录

> 核对日期：2026-12-24。此清单补充核心引擎目录，范围为 librime-lua、librime-octagram、librime-predict 的确定参数、组件接入及资源位置，另附 Weasel 方案级图标。它是文档目录，尚未实现配置编辑器。

## 目录契约

机器可读文件：[extension-settings.csv](extension-settings.csv)。`path_template` 中 `component-token:`、`resource:` 是 UI/资源管理标识，不写成 YAML 键；`[name=prediction]` 是按属性查找列表项的模板。组件列表更改由补丁语义层处理，保留未知条目、顺序和继承关系。

`status` 分别为 `source-confirmed`（源码读取字段）、`integration-template`（组件接入模板）、`resource-location`（资源定位）、`core-cross-reference`（核心配置交叉入口）。控件是产品呈现建议；默认值以所列固定版本源码为依据，不覆盖目标方案的实际有效值。

同一设置只存一个底层值。插件页管理模块、脚本、模型及启用状态。在“全部配置”选择“当前方案”作用域后，可按路径搜索扩展参数。Weasel 方案图标同样归入当前方案，标明平台限制。

## 有界覆盖

- Lua：四种组件入口、全局入口/自动 require 的区分、Lua 脚本和 rime.lua 的加载位置。Lua API 允许脚本读取任意配置，因此不宣称穷尽社区脚本私有字段。只有引入明确仓库/版本的适配清单后，才把其私有键变为有说明的控件；其余字段走通用配置编辑/预览并保留。
- Octagram：七个 grammar 字段、模型资源及核心 contextual_suggestions 的交叉入口。数值惩罚为高级参数，不用不确定的中文业务解释替代源码名称。
- Predict：处理器、翻译器、prediction switch、三个 predictor 字段与数据库资源。安装模块、安装模型、配置组件是独立状态。
- Weasel：五个 schema 图标字段，其中 zhung_icon 是 icon 的兼容后备；它们是方案配置，不应只列在全局 weasel.yaml 目录。

## 配置及接入表

| 分类 | 路径/模板 | 类型 | 呈现 | 说明 |
|---|---|---|---|---|
| Lua 接入 | `engine/processors` | ordered-list<string> | 组件选择＋有序列表 | 插入 lua_processor@<入口>；自动 require 入口可用 *<模块>。保留其他组件与顺序；脚本具体位置由其说明确定。 |
| Lua 接入 | `engine/segmentors` | ordered-list<string> | 组件选择＋有序列表 | 插入 lua_segmentor@<入口>；自动 require 入口可用 *<模块>。保留其他组件与顺序；脚本具体位置由其说明确定。 |
| Lua 接入 | `engine/translators` | ordered-list<string> | 组件选择＋有序列表 | 插入 lua_translator@<入口>；自动 require 入口可用 *<模块>。保留其他组件与顺序；脚本具体位置由其说明确定。 |
| Lua 接入 | `engine/filters` | ordered-list<string> | 组件选择＋有序列表 | 插入 lua_filter@<入口>；自动 require 入口可用 *<模块>。保留其他组件与顺序；脚本具体位置由其说明确定。 |
| Lua 接入 | `component-token:lua_<kind>@<entry>` | string | 入口选择/文本 | 普通入口从 Lua 全局取值；*模块 通过 require 加载；进一步 *字段可访问子表。此行为不表示所有旧版本均支持。 |
| Lua 资源 | `resource:lua/?.lua ／ lua/?/init.lua` | resource-path | 文件列表/安装资源 | 加载搜索路径先用户数据目录的 lua 子目录，再共享数据目录的 lua 子目录；不是 YAML 参数。 |
| Lua 资源 | `resource:rime.lua` | resource-path | 只读预览/打开文件位置 | 用户目录 rime.lua 优先；不存在时才加载共享目录 rime.lua。不是必须为每个自动加载模块新增的配置。 |
| Octagram | `grammar/language` | string | 模型选择/可输入 | 源码初值：未配置则不载入模型；实际生效值还受方案/补丁影响。填写模型标识，不带 .gram 后缀。 |
| Octagram | `grammar/collocation_max_length` | integer | 数值输入 | 源码初值：4；实际生效值还受方案/补丁影响。高级参数；不臆造上游未定义的范围。 |
| Octagram | `grammar/collocation_min_length` | integer | 数值输入 | 源码初值：3；实际生效值还受方案/补丁影响。高级参数；不臆造上游未定义的范围。 |
| Octagram | `grammar/collocation_penalty` | number | 数值输入 | 源码初值：-12；实际生效值还受方案/补丁影响。高级参数；不臆造上游未定义的范围。 |
| Octagram | `grammar/non_collocation_penalty` | number | 数值输入 | 源码初值：-12；实际生效值还受方案/补丁影响。高级参数；不臆造上游未定义的范围。 |
| Octagram | `grammar/weak_collocation_penalty` | number | 数值输入 | 源码初值：-24；实际生效值还受方案/补丁影响。高级参数；不臆造上游未定义的范围。 |
| Octagram | `grammar/rear_penalty` | number | 数值输入 | 源码初值：-18；实际生效值还受方案/补丁影响。高级参数；不臆造上游未定义的范围。 |
| Octagram 关联核心设置 | `{translator_namespace}/contextual_suggestions` | boolean | 开关 | 核心设置的交叉入口，与核心 catalog 共用状态；并非 Octagram 私有字段。 |
| Octagram 资源 | `resource:<grammar/language>.gram` | resource-path | 资源选择/安装资源 | 通过引擎 ResourceResolver 解析；资源管理跟随目标前端用户/共享数据目录。不硬编码应用自己的资源目录。 |
| Predict 接入 | `engine/processors` | ordered-list<string> | 组件选择＋有序列表 | 加入 predictor，按上游说明置于 key_binder 之前；不得覆盖整条已有列表。 |
| Predict 接入 | `engine/translators` | ordered-list<string> | 组件选择＋有序列表 | 加入 predict_translator；保留其他翻译器与已有顺序。 |
| Predict 接入 | `switches/[name=prediction]` | map | 开关定义编辑器 | 用 name=prediction 的 switch 定义状态名称及可选 reset；这是按名称定位的 UI 模板，不是字面 YAML 路径。运行时 prediction 状态与持久默认值分开。 |
| Predict | `predictor/db` | string | 资源选择/可输入 | 源码初值：predict.db；文件名包含扩展名；用户/共享数据目录中的数据库。 |
| Predict | `predictor/max_candidates` | integer | 非负整数输入 | 源码初值：0；表示不限制；0 的语义由上游 README 确认。 |
| Predict | `predictor/max_iterations` | integer | 非负整数输入 | 源码初值：0；表示不限制；0 的语义由上游 README 确认。 |
| Predict 资源 | `resource:<predictor/db>` | resource-path | 资源选择/安装资源 | 默认 predict.db；这是模块数据文件，不是用户学习词典，不提供用户词典 API 导入导出。 |
| Weasel 方案特化 | `schema/icon` | string | 图片/图标文件选择＋路径 | 首选字段；不存在时读取 schema/zhung_icon。方案配置字段；文件按用户数据目录优先、共享目录后备查找。不是相对于 .schema.yaml 所在子目录。 |
| Weasel 方案特化 | `schema/zhung_icon` | string | 图片/图标文件选择＋路径 | 兼容后备字段；schema/icon 优先。新设置优先写 icon，但保留用户既有字段。方案配置字段；文件按用户数据目录优先、共享目录后备查找。不是相对于 .schema.yaml 所在子目录。 |
| Weasel 方案特化 | `schema/ascii_icon` | string | 图片/图标文件选择＋路径 | 方案配置字段；文件按用户数据目录优先、共享目录后备查找。不是相对于 .schema.yaml 所在子目录。 |
| Weasel 方案特化 | `schema/full_icon` | string | 图片/图标文件选择＋路径 | 方案配置字段；文件按用户数据目录优先、共享目录后备查找。不是相对于 .schema.yaml 所在子目录。 |
| Weasel 方案特化 | `schema/half_icon` | string | 图片/图标文件选择＋路径 | 方案配置字段；文件按用户数据目录优先、共享目录后备查找。不是相对于 .schema.yaml 所在子目录。 |

## 兼容与验证

模块存在不等于目标前端可用；按前端、引擎版本、架构、组件可加载证据和资源存在性生成能力结果。不以 GUI 自己绑定的 librime 能力替代目标输入法。缺模块时显示升级/安装渠道，缺数据时显示安装资源，齐全后才允许启用。

Lua 入口 `*` 的解析是该固定版本能力；不要用本文模板承诺所有历史安装版本支持。资源路径使用目标前端解析器，安装后校验文件及方案编译结果。Weasel 图标的查找根是用户/共享数据目录；“当前方案”表示配置作用域，并不表示文件相对方案源码子目录查找。

## 固定源码证据

- [hchunhui/librime-lua · src/modules.cc#L49-L105](https://github.com/hchunhui/librime-lua/blob/e4f42df4b6fe12c448926cf6d0a46fe594d92d9f/src/modules.cc#L49-L105)
- [hchunhui/librime-lua · src/lua_gears.cc#L71-L113](https://github.com/hchunhui/librime-lua/blob/e4f42df4b6fe12c448926cf6d0a46fe594d92d9f/src/lua_gears.cc#L71-L113)
- [lotem/librime-octagram · src/octagram.cc#L12-L48](https://github.com/lotem/librime-octagram/blob/57d18b9f58e5284bd891d559f6bdd16cf60341e9/src/octagram.cc#L12-L48)
- [rime/librime · src/rime/gear/translator_commons.cc#L117-L124](https://github.com/rime/librime/blob/d7292702c7177d080fca037bb372146c5fb4df5b/src/rime/gear/translator_commons.cc#L117-L124)
- [lotem/librime-octagram · src/octagram.cc#L172-L181](https://github.com/lotem/librime-octagram/blob/57d18b9f58e5284bd891d559f6bdd16cf60341e9/src/octagram.cc#L172-L181)
- [rime/librime-predict · README.md#L4-L36](https://github.com/rime/librime-predict/blob/920bd41ebf6f9bf6855d14fbe80212e54e749791/README.md#L4-L36)
- [rime/librime-predict · src/predict_engine.cc#L80-L103](https://github.com/rime/librime-predict/blob/920bd41ebf6f9bf6855d14fbe80212e54e749791/src/predict_engine.cc#L80-L103)
- [rime/weasel · RimeWithWeasel/RimeWithWeasel.cpp#L598-L621](https://github.com/rime/weasel/blob/e019e31f8b38b10c9a32f79285e07ea8eea6b7e5/RimeWithWeasel/RimeWithWeasel.cpp#L598-L621)

Lua 字段适配的扩展边界由 [Lua Config API 暴露](https://github.com/hchunhui/librime-lua/blob/e4f42df4b6fe12c448926cf6d0a46fe594d92d9f/src/types.cc#L1344-L1451)佐证：脚本可按路径读取多种类型。官方示例属于示例，不能当作所有 Lua 插件共有参数。
