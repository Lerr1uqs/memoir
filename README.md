# Memoir

`memoir` 是一个本地、轻量、非向量化的 Markdown 记忆管理工具。

当前版本的核心约束：

- 文件优先
- 小记忆优先
- 面向 Agent 工作流
- `.memoir/**/*.md` 是唯一真相源
- 不使用 SQLite
- 不使用 embedding

## 存储模型

默认根目录：

```text
./.memoir
```

每条记忆对应一个文件：

```text
.memoir/<category>/<id>.md
```

其中：

- `id` 是文件名 stem，当前实现使用 UUID v4 simple 格式
- `id` 是文件名 stem，当前实现使用 8 位小写十六进制短 UUID
- `category` 是目录路径，不进入 frontmatter
- CLI 输出的 `path` 是相对于当前目录的路径，例如 `.memoir/project/rust/<id>.md`

## 文件格式

每个记忆文件都必须带 frontmatter：

```markdown
---
title: Borrow checker notes
date: 2026-04-08 21:00:00
summary: Rust borrow checker 规则备忘
---

这里是正文。
```

支持字段：

- `title`
- `date`
- `summary`

规则：

- `title` 必填
- `date` 必填，格式固定为 `YYYY-MM-DD HH:MM:SS`
- `summary` 可选；缺失时展示阶段会从正文生成截断摘要
- 正文必填
- 只允许 UTF-8

## 命令

初始化：

```bash
memoir init
memoir init .
```

新增记忆：

```bash
memoir add \
  --filepath ./note.md \
  --title "Borrow checker notes" \
  --date "2026-04-08 21:00:00" \
  --category rust/core \
  --summary "Rust borrow checker 规则备忘"
```

列出记忆：

```bash
memoir list
memoir list --category rust --sort-by date --limit 20
```

搜索正文：

```bash
memoir search --keywords borrow checker
memoir search --keywords borrow checker --category rust --limit 10
```

更新：

```bash
memoir update \
  --id 8a174fba \
  --title "Revised title" \
  --summary "manual summary" \
  --date "2026-04-08 22:00:00" \
  --category rust/review \
  --filepath ./replacement.md
```

删除：

```bash
memoir remove --id 8a174fba
```

校验：

```bash
memoir check
```

## Agent 用法

推荐工作流：

1. 用 `memoir search --keywords ...` 找候选记忆
2. 从输出里的 `path` 直接 `cat` 文件
3. 直接编辑 `.memoir/**/*.md`
4. 执行 `memoir check`

`memoir` 的重点不再是数据库式交互，而是给 Agent 提供一个严格、稳定、可直接读写的本地记忆文件库。

常见输出风格：

```text
[1] Borrow checker notes (score: 2)
    ID: 8a174fba
    路径: .memoir/rust/core/8a174fba.md
    摘要: Rust borrow checker 规则备忘
    时间: 2026-04-08 21:00:00
```
