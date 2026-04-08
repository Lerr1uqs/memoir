# Memoir Refactor Spec

本文件定义 `memoir` 重构后的目标规格。

说明：

- 这是目标设计，不代表当前实现已经完成
- 当前实现中的 SQLite、`show`、`import`、`tags`、`stats` 都不属于重构后的保留范围
- 重构后的唯一真相源是 `.memoir/**/*.md`

## 目标

`memoir` 重构后是一个面向小规模 Markdown 记忆的本地文件库工具：

- 本地优先
- 文件优先
- 小记忆优先
- 非 embedding
- 面向 Agent 工作流

核心原则：

- 不再使用 SQLite
- 不再维护数据库与 Markdown 文件的双状态
- `.memoir/**/*.md` 是唯一真实状态
- CLI 主要负责增删查、批量校验、受控更新
- Agent 可以直接 `cat` 和记忆文件，修改后再执行 `check`

## 根目录

默认根目录：

```text
./.memoir
```

规则：

- 所有命令默认只认当前工作目录下的 `./.memoir`
- 不再使用 `~/.memoir`
- 不做向上查找祖先目录中的 `.memoir`
- 可以通过全局参数 `--root <path>` 显式指定 memoir 根目录
- `--root` 指向的是 `.memoir` 目录本身，而不是项目根目录

示例：

```bash
memoir init
memoir list
memoir search --keywords rust borrow
memoir --root /abs/path/to/.memoir list
```

## 存储模型

每条记忆对应 `.memoir` 下的一个 Markdown 文件。

路径模式：

```text
<root>/<category>/<id>.md
```

其中：

- `<root>` 是 `.memoir`
- `<category>` 是零层或多层目录
- `<id>` 是文件名 stem，也是该记忆的主标识

示例：

```text
.memoir/2f3e8e55.md
.memoir/security/binary/2f3e8e55.md
.memoir/project/rust/6d70e063.md
```

约束：

- 文件名必须是 8 位小写十六进制短 UUID，去掉 `.md` 后即为 `id`
- `id` 是主标识，命令行中的 `--id` 需要精确匹配，不支持前缀匹配
- 同一个 `.memoir` 根目录内，`id` 必须全局唯一，不能因为 category 不同而重复
- category 不进入 frontmatter，完全由目录路径表达
- 空 category 表示文件直接位于 `.memoir/` 根下

## Category 语法

category 是相对于 `.memoir` 的目录路径，不含文件名。

合法形式：

- `a`
- `a/b`
- `a/b/c`

每个路径段的约束：

- 仅允许 `a-z`、`0-9`、`-`
- 不允许空段
- 不允许 `.` 和 `..`
- 不允许前导 `/`
- 不允许尾部 `/`
- 不允许连续的 `//`

示例：

- 合法：`security`
- 合法：`security/binary`
- 合法：`proj-foo/rust`
- 非法：`/security`
- 非法：`security/`
- 非法：`security//binary`
- 非法：`security/../binary`
- 非法：`安全/二进制`

## 文件格式

每个记忆文件必须是 UTF-8 编码 Markdown，并带有严格 frontmatter。

示例：

```markdown
---
title: Linux exploit basics
date: 2026-04-08 21:00:00
summary: Linux 提权基础备忘
---

这里是正文。
```

支持字段：

- `title`
- `date`
- `summary`

字段规则：

- `title`
  - 必填
  - 非空字符串
  - 面向人类阅读
  - 不参与主键，不要求与文件名相同
- `date`
  - 必填
  - 格式固定为 `YYYY-MM-DD HH:MM:SS`
  - 由 Agent 或调用者维护
  - `memoir` 不隐式自动刷新已有文件的 `date`
- `summary`
  - 可选
  - 若存在，必须是字符串
  - 若缺失，展示时由正文自动生成截断摘要

不支持的字段：

- `id`
- `category`
- `source`
- `tag`
- `tags`
- 任何其他自定义 frontmatter 字段

正文规则：

- frontmatter 后的正文必须非空
- 全文件必须是合法 UTF-8

摘要生成规则：

- 当 `summary` 缺失时，使用正文生成展示摘要
- 生成方式为：
  - 去掉首尾空白
  - 按行 `trim`
  - 丢弃空行
  - 用单个空格拼接
  - 截断到 120 个字符

## 命令集合

重构后保留的命令：

- `init`
- `add`
- `remove`
- `list`
- `update`
- `search`
- `check`

重构后移除的命令：

- `show`
- `import`
- `tags`
- `stats`

## init

用途：

- 初始化 memoir 根目录

行为：

- 默认创建 `./.memoir`
- 若目录已存在，则保持幂等，不报错

示例：

```bash
memoir init
memoir init .
memoir --root /abs/path/to/.memoir init
```

## add

用途：

- 从外部 Markdown 文件拷贝正文
- 在 `.memoir` 下生成新的记忆文件

示例：

```bash
memoir add \
  --filepath ./note.md \
  --title "Linux exploit basics" \
  --category security/binary \
  --summary "Linux 提权基础备忘"
```

参数：

- `--filepath <path>`
  - 必填
  - 指向外部源文件
  - 读取整个文件内容作为正文
- `--title <text>`
  - 必填
  - 写入 frontmatter `title`
- `--summary <text>`
  - 可选
  - 写入 frontmatter `summary`
- `--date <YYYY-MM-DD HH:MM:SS>`
  - 可选
  - 若省略，CLI 在创建时写入当前本地时间
- `--category <a/b>`
  - 可选
  - 若省略，文件写到 `.memoir/` 根下

行为约束：

- `add` 自动生成新的 UUID 作为 `id`
- 目标文件路径为 `<root>/<category>/<id>.md`
- 源文件与生成后的 memoir 文件不再关联
- 以后对 memoir 文件的更新，不会回写源文件
- `add` 不解析源文件的 frontmatter
- 源文件若含 `---`，视为正文内容的一部分

## remove

用途：

- 按 `id` 删除一条记忆

示例：

```bash
memoir remove --id 2f3e8e55
```

规则：

- `--id` 必填
- 按精确 `id` 匹配
- 删除对应 Markdown 文件

## list

用途：

- 列出当前 `.memoir` 下的记忆

示例：

```bash
memoir list
memoir list --limit 20 --category security/binary
memoir list --sort-by date
memoir list --sort-by title
memoir list --sort-by path
```

参数：

- `--limit <N>`
  - 可选
  - 默认 `20`
- `--category <a/b>`
  - 可选
  - 仅列出该 category 及其子路径下的记忆
- `--sort-by <date|title|path>`
  - 可选
  - 默认 `date`

排序规则：

- `sort-by=date` 时，按 `date` 降序，再按 `path` 升序
- `sort-by=title` 时，按 `title` 升序，再按 `path` 升序
- `sort-by=path` 时，按 `path` 升序

输出字段固定为：

- `title`
- `id`
- `path`
- `summary`
- `date`

输出中的 `path` 规则：

- 一律打印相对于当前工作目录的相对路径
- 默认根目录下通常表现为 `.memoir/a/b/<id>.md`

示例输出：

```text
[1] Linux exploit basics
    ID: 2f3e8e55
    路径: .memoir/security/binary/2f3e8e55.md
    摘要: Linux 提权基础备忘
    时间: 2026-04-08 21:00:00
```

## update

用途：

- 按 `id` 修改任意 frontmatter 字段
- 修改正文
- 移动 category

示例：

```bash
memoir update \
  --id 2f3e8e55 \
  --title "Revised title" \
  --summary "revised summary" \
  --date "2026-04-08 21:30:00" \
  --category project/rust

memoir update \
  --id 2f3e8e55 \
  --filepath ./replacement.md
```

参数：

- `--id <uuid>`
  - 必填
- `--title <text>`
  - 可选
- `--summary <text>`
  - 可选
- `--clear-summary`
  - 可选
  - 清空 frontmatter 中的 `summary`
- `--date <YYYY-MM-DD HH:MM:SS>`
  - 可选
- `--category <a/b>`
  - 可选
  - 把文件移动到新 category
- `--clear-category`
  - 可选
  - 把文件移动回 `.memoir/` 根下
- `--filepath <path>`
  - 可选
  - 读取外部文件并用其全部内容替换正文

规则：

- `id` 不可修改
- `update` 可以只改 frontmatter，也可以只改正文，也可以两者一起改
- `update --filepath` 不解析源文件 frontmatter，只把整个源文件作为正文
- `--summary` 与 `--clear-summary` 不能同时出现
- `--category` 与 `--clear-category` 不能同时出现
- 若未提供任何实际变更，应返回错误

## search

用途：

- 在正文中进行关键字检索

示例：

```bash
memoir search --keywords borrow checker
memoir search --keywords borrow checker --limit 10
memoir search --keywords borrow checker --category project/rust
```

参数：

- `--keywords <kw1> <kw2> ...`
  - 必填
  - 至少一个关键字
- `--limit <N>`
  - 可选
  - 默认 `20`
- `--category <a/b>`
  - 可选
  - 仅在该 category 及其子路径范围内搜索

搜索规则：

- 只搜索正文
- 不搜索 `title`
- 不搜索 `summary`
- 不搜索 `date`
- 不搜索路径
- 关键字之间是 OR 关系
- 匹配大小写不敏感

排序规则：

- 优先按匹配得分降序
- 得分相同时按 `path` 升序

输出字段固定为：

- `title`
- `id`
- `path`
- `summary`
- `date`

示例输出：

```text
[1] Borrow checker notes (score: 2)
    ID: 6d70e063
    路径: .memoir/project/rust/6d70e063.md
    摘要: Rust borrow checker 的几点规则
    时间: 2026-04-08 22:00:00
```

## check

用途：

- 校验 `.memoir/**/*.md` 是否符合规格
- 为 Agent 提供可定位、可修复的错误输出

示例：

```bash
memoir check
memoir --root /abs/path/to/.memoir check
```

检查范围：

- 递归扫描 `<root>/**/*.md`

必须检查的规则：

- 文件是合法 UTF-8
- 文件包含合法 frontmatter
- frontmatter 顶层必须是 YAML mapping
- 只允许 `title`、`date`、`summary`
- `title` 必填且为非空字符串
- `date` 必填且格式为 `YYYY-MM-DD HH:MM:SS`
- `summary` 若存在必须为字符串
- 正文非空
- 文件名 stem 必须是合法 UUID
- 所有文件的 `id` 必须全局唯一
- category 路径必须满足合法字符约束

错误输出要求：

- 不要只打印 “invalid file”
- 每条错误都必须包含足够的定位信息，便于 Agent 直接修
- 至少包含：
  - `path`
  - `field` 或错误阶段
  - `message`
- 如果底层解析器能提供 `line` / `column`，应一并输出

推荐输出格式：

```text
ERROR path=.memoir/security/binary/2f3e8e55.md field=date message=expected YYYY-MM-DD HH:MM:SS
ERROR path=.memoir/project/rust/not-a-uuid.md field=id message=file stem is not a valid UUID
ERROR path=.memoir/bad.md field=frontmatter line=2 column=8 message=unsupported field: source
```

退出码：

- 所有文件合法时返回 `0`
- 只要存在任意错误即返回非零

`check` 行为边界：

- 只报告问题
- 不做自动修复
- 不隐式修改 `date`
- 不补写缺失字段

## Agent 工作流

推荐的 Agent 使用方式：

1. 用 `search` 找到候选记忆
2. 根据输出中的 `path` 直接 `cat` 文件
3. 直接编辑 `.memoir/**/*.md`
4. 运行 `check`
5. 如需新增记忆，再使用 `add`

该工作流优先服务 Agent，而不是传统数据库式 CLI 交互。
