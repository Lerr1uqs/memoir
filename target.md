# Memoir

一个 Rust 编写的本地记忆管理与检索轻量库（non-embedding），面向小文档、短记忆场景。通过 CLI 操作，以 Markdown 文档为载体，将记忆存储在本地并提供多策略检索能力。

## 设计动机

- **场景**: 小文档、短记忆的本地管理 — 学习笔记、技术备忘、代码片段等知识碎片的存储与快速检索
- **为什么 non-embedding**: 文档量和内容量偏小，基于分词的全文检索已经足够，无需语义向量模型的额外开销和依赖
- **为什么本地**: 数据完全私有，无网络依赖，适合作为 Agent 的本地知识源
- **为什么 Markdown**: Markdown 是最通用的轻量文档格式，便于人和机器同时阅读

## 核心概念

### 记忆文档格式

memoir 的记忆以 Markdown 文档形式存在，使用 YAML frontmatter 携带元数据 元数据是参数注入 而不要求markdown原本生成：

```markdown
---
title: ${title}
date: ${date}
summary: ${summary}
tag: ${tags}
---

${content}
```

例如
```markdown
---
title: 作者对Thread message管理的要求
date: 2026-04-07 17:46:55
summary: 作者对Thread message管理的要求做出了严格的约定
tag: 
    - thread
    - 项目约定
---

.....................
```

| 字段 | 说明 |
|------|------|
| title | 记忆标题 |
| date | 创建/更新日期 |
| summary | 内容摘要，用于检索结果展示和快速预览 |
| tag | 标签，支持多标签，用于分类和过滤 |
| content | 正文内容（frontmatter 之后的部分） |

### 数据存储位置

所有数据库和文档统一存放在本地 `~/.memoir/**` 路径下。

### 与 Agent 的关系

memoir 的定位是 Agent 的**本地知识源**。检索结果采用结构化文本格式输出，便于 Agent 直接消费，无需额外解析。Agent 可以通过 CLI 调用 memoir 来存储和检索知识片段。

## 功能

### CLI 命令

> 以下列出核心命令，不限于此，可根据实际需要扩展更多子命令。

#### `memoir init` — 初始化

```bash
memoir init .
```

在指定路径初始化 memoir 环境（创建数据库、目录结构等）。

#### `memoir add` — 添加记忆

```bash
memoir add --title xxx --summary xxx --content path/to/doc.md
```

| 参数 | 说明 |
|------|------|
| `--title` | 记忆标题 |
| `--summary` | 内容摘要 |
| `--content` | Markdown 文档路径 |
| `--tags` | 标签，支持多标签 |

#### `memoir search` — 检索记忆

```bash
memoir search <query> [--tags ...] [--limit N]
```

根据关键词检索匹配的记忆文档，返回按相关性排序的结果列表。

| 参数 | 说明 |
|------|------|
| `<query>` | 搜索关键词 |
| `--tags` | 按标签过滤 |
| `--limit` | 返回数量上限 |

#### `memoir list` — 列出记忆

```bash
memoir list [--tags ...] [--limit N] [--offset N]
```

分页列出已存储的记忆文档，可按标签过滤。

#### `memoir show` — 查看记忆详情

```bash
memoir show <id>
```

根据 ID 查看单条记忆的完整内容。支持 ID 前缀匹配（类似 Git 短哈希）。

#### `memoir update` — 更新记忆

```bash
memoir update <id> [--title ...] [--content ...] [--tags ...]
```

更新指定记忆的元数据或内容。

#### `memoir delete` — 删除记忆

```bash
memoir delete <id>
```

删除指定记忆。

#### `memoir import` — 批量导入

```bash
memoir import <dir> [--pattern "**/*.md"] [--tags ...]
```

从目录中批量导入 Markdown 文件作为记忆。

#### `memoir tags` — 标签管理

```bash
memoir tags
```

列出所有标签及其使用情况。

#### `memoir stats` — 统计信息

```bash
memoir stats
```
展示数据库整体统计信息（记忆总数、标签分布等）。

#### 其他
记忆的增删改查都需要有


## 数据模型

### 记忆（Memory）

一条记忆是系统的核心实体，包含以下信息：

| 字段 | 类型 | 说明 |
|------|------|------|
| id | 唯一标识 | 记忆 ID |
| title | 文本 | 标题 |
| content | 文本 | 正文内容 |
| summary | 文本 | 内容摘要 |
| source | 文本 | 来源（文件路径、URL、书名等） |
| tags | 列表 | 关联标签 |
| date | 时间 | 创建/更新时间 |

### 标签（Tag）

标签与记忆是多对多关系，一条记忆可以有多个标签，一个标签可以关联多条记忆。

## 检索

### 检索策略（RetrieveStrategy）

支持多种检索策略，通过 `RetrieveStrategy` 进行抽象，可插拔切换：

| 策略 | 说明 |
|------|------|
| FTS5 | SQLite 内建的全文检索引擎，开箱即用 |
| 自研引擎 + TF-IWF | 基于词频-逆文档词频的经典检索算法 |
| 自研引擎 + BM25 | BM25 概率检索模型，对文档长度有更好的归一化 |

> 因为文档量和内容量偏小，轻量级的检索策略即可满足需求，不需要引入 embedding 等重型方案。多策略设计是为了在不同场景下灵活选择最合适的检索方式。

### 中文分词

由于 memoir 的主要使用场景涉及中文内容，检索前需要对中文文本进行分词处理。分词质量直接影响检索的准确性。

### 检索结果展示

检索结果面向 Agent 消费，结构化展示如下：

```
[1] Rust 所有权系统 (score: -2.37)
    ID: 5fb13029
    标签: rust, 笔记
    来源: /home/zhangjiahuan/prac/memoir/examples/rust/ownership.md
    摘要: rust 【所有权】 系统 核心 规则 1 rust 中 每个 值 都 有 一个 所有者 owner 2 同一 时刻 只能 有 一个 所有者 3 当 所有者 离开 作用域 值会 被 丢弃 drop 移动...
    时间: 2026-03-27 08:14

[2] Rust 并发编程 (score: -2.19)
    ID: 4ba74c32
    标签: rust, 笔记
    来源: /home/zhangjiahuan/prac/memoir/examples/rust/concurrency.md
    摘要: ...handles handle join unwrap println 结果 counter lock unwrap send 与 sync send 类型 的 【所有权】 可以 在线 程间 转移 sync 类型 可以 安全 地被 多个 线程 引用 几乎 所有 rust 类型...
    时间: 2026-03-27 08:14

[3] Rust 借用与引用 (score: -2.18)
    ID: f15b76f0
    标签: rust, 笔记
    来源: /home/zhangjiahuan/prac/memoir/examples/rust/borrowing.md
    摘要: rust 借用 与 引用 不可 变 引用 通过 创建 不可 变 引用 允许 读取 但 不能 修改 rust fn calculate length s string usize s len s 只是 引用 不 拥有 【所有权】...
    时间: 2026-03-27 08:14
```

**展示字段说明**:

| 字段 | 说明 |
|------|------|
| 标题 | 记忆标题 |
| score | 检索相关性分数（如 BM25，负值，绝对值越大越相关） |
| ID | 记忆唯一标识（短 ID，支持前缀匹配） |
| 标签 | 关联标签 |
| 来源 | 原始文档路径或来源信息 |
| 摘要 | 内容摘要，命中词以 `【】` 高亮标记 |
| 时间 | 创建时间 |

## 存储

使用 **rusqlite**（Rust 的 SQLite 绑定）作为存储引擎。

选择 SQLite 的理由：
- 零配置，单文件数据库，适合本地轻量场景
- 内建 FTS5 全文检索支持
- 与 Rust 生态集成良好（rusqlite 成熟稳定）

## 技术选型总览

| 组件 | 选型 | 理由 |
|------|------|------|
| 语言 | Rust | 性能好、单二进制分发、无运行时依赖 |
| 存储 | rusqlite (SQLite) | 零配置、单文件、内建 FTS5 |
| 文档格式 | Markdown + YAML frontmatter | 通用、人机可读 |
| 检索 | FTS5 / 自研 TF-IWF+BM25 | 多策略可插拔，适配小文档场景 |

# 测试要求
- ut覆盖全面 通过fuzz测试程序各种状态组合会不会崩溃
- 针对yaml format 设置malform 测试解析的健壮性

# 对外能力提供
- 提供cli能力
- 提供使用说明书 skill形式