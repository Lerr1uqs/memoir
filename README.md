# Memoir

`memoir` 是一个本地、轻量、非向量化的 Markdown 记忆管理工具，面向小文档和短记忆场景。它把记忆存进本地 SQLite，并通过 CLI 提供增删改查、批量导入、标签统计和全文检索能力。

当前定位很明确：

- 本地优先
- 小规模文档优先
- Markdown 优先
- 非 embedding / 非向量检索
- 面向 Agent 和人类都可读的输出

## 适用场景

- 学习笔记
- 技术备忘
- 代码片段说明
- 项目约定
- Agent 的本地知识源

不适合的场景：

- 海量长文档库
- 跨机器同步知识库
- 需要语义向量召回的复杂搜索
- 在线服务型知识系统

## 当前状态

已实现：

- `init`
- `add`
- `search`
- `list`
- `show`
- `update`
- `delete`
- `import`
- `tags`
- `stats`
- 检索抽象 `Retriever`
- 默认检索实现 `SQLite FTS5`

预留但未实现：

- `TF-IWF` 检索器

## 安装与运行

本仓库当前以本地构建方式使用：

```bash
cargo build
```

本地运行：

```bash
cargo run -- --help
```

也可以先安装到 Cargo bin：

```bash
cargo install --path .
```

## 存储位置

默认根目录：

```text
~/.memoir
```

目录结构大致如下：

```text
~/.memoir/
├── memoir.db
└── docs/
```

其中：

- `memoir.db` 是 SQLite 数据库
- `docs/` 是系统渲染后的 Markdown 副本

可以通过两种方式切换根目录：

```bash
memoir --root /path/to/store list
```

或：

```bash
MEMOIR_ROOT=/path/to/store memoir list
```

## 快速开始

初始化默认目录：

```bash
memoir init
```

初始化到当前目录：

```bash
memoir init .
```

添加一条记忆：

```bash
memoir add --title "Thread 约定" --tags thread --tags project --content ./note.md
```

搜索：

```bash
memoir search "thread message" --tags thread --limit 5
```

列出：

```bash
memoir list --tags thread --limit 20 --offset 0
```

查看详情：

```bash
memoir show 5fb13029
```

更新：

```bash
memoir update 5fb13029 --title "新标题" --content ./revised.md --tags updated
```

清空标签：

```bash
memoir update 5fb13029 --clear-tags
```

删除：

```bash
memoir delete 5fb13029
```

批量导入：

```bash
memoir import ./notes --pattern "**/*.md" --tags imported
```

查看标签统计：

```bash
memoir tags
```

查看整体统计：

```bash
memoir stats
```

## Markdown 记忆格式

支持纯 Markdown，也支持 YAML frontmatter。

示例：

```markdown
---
title: 作者对 Thread message 管理的要求
date: 2026-04-07 17:46:55
summary: 作者对 Thread message 管理提出了严格约定
tag:
  - thread
  - 项目约定
source: /abs/path/to/source.md
---

正文内容...
```

### 支持的 frontmatter 字段

- `title`
- `summary`
- `source`
- `date`
- `tag`
- `tags`

说明：

- `tag` 和 `tags` 二选一，不能同时出现
- 标签可以是字符串，也可以是字符串数组
- `date` 支持：
  - `YYYY-MM-DD`
  - `YYYY-MM-DD HH:MM`
  - `YYYY-MM-DD HH:MM:SS`
  - `RFC3339`

### 自动补全规则

如果没有显式提供某些字段，系统会自动推导：

- `title`
  - 优先取 CLI `--title`
  - 再取 frontmatter `title`
  - 再取第一个 Markdown 标题
  - 再取第一行非空文本
  - 最后退化为文件名
- `summary`
  - 优先取 CLI `--summary`
  - 再取 frontmatter `summary`
  - 否则从正文自动截断生成
- `source`
  - 优先取 frontmatter `source`
  - 否则使用内容文件的规范化路径
- `tags`
  - 合并 CLI 标签和 frontmatter 标签
  - 自动去重和排序

## 严格校验规则

`memoir` 对输入比较严格，目的是让数据更稳定、更适合 Agent 使用。

以下情况会报错：

- frontmatter 未闭合
- YAML 格式损坏
- frontmatter 顶层不是 mapping
- frontmatter key 不是字符串
- 出现未支持字段
- `tag` 与 `tags` 同时出现
- 字段类型错误
- 日期格式非法
- 内容为空
- 搜索词为空
- ID 前缀不存在或有歧义
- 导入模式非法
- 文件不是有效 UTF-8

## 检索行为

当前默认检索器是 `SQLite FTS5`。

检索特点：

- 查询词按空白切分
- 多个词当前以 `AND` 方式组合
- 可按标签做交集过滤
- 返回标题、短 ID、标签、来源、摘要、时间、分数
- 摘要中的命中词会用 `【】` 高亮

未来会在同一抽象层下补充：

- `TF-IWF`
- 其他轻量检索器

## 输出风格

`search` 输出示例：

```text
[1] Rust 所有权系统 (score: -2.37)
    ID: 5fb13029
    标签: rust, 笔记
    来源: /path/to/source.md
    摘要: rust 【所有权】 系统核心规则...
    时间: 2026-03-27 08:14:00
```

`show` 输出为完整 Markdown 文档，包含系统渲染后的 frontmatter。

## 作为 Agent 知识源使用

推荐工作流：

1. Agent 先把知识片段写成 Markdown 文件
2. 用 `memoir add` 或 `memoir import` 入库
3. 用 `memoir search` 和 `memoir show` 检索与读取
4. 用 `memoir update` 维护修订版本

如果你是 Agent 使用者，也可以直接阅读仓库根目录的 `SKILL.md`。

## 测试

运行全部测试：

```bash
cargo test
```

当前测试重点包括：

- frontmatter 畸形输入
- 非法字段和非法类型
- 非 UTF-8 文件
- 批量导入成功/失败混合场景
- 长序列状态流转
- CLI 端到端序列行为

## 贡献建议

如果你要扩展这个项目，先阅读仓库根目录的 `AGENTS.md`。其中明确说明了：

- 项目目的
- 架构分层
- 非目标边界
- 检索器扩展方式
- 测试要求
