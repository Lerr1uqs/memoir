
memoir init . # 不再有默认 ~/.memoir

存放路径 .memoir/**.md

不再支持tag
```
| 字段 | 说明 |
|------|------|
| title | 记忆标题 |
| date | 创建/更新日期 |
| summary | 内容摘要，用于检索结果展示和快速预览 |
| category | 路径分类，用于分类和整理 |
| content | 正文内容（frontmatter 之后的部分） |
```

category 的语法如下 比如 security/binary 代表安全下面的二进制安全 
这样文件就写到 security/binary/linux-exploit.md 来利用路径进行分类

# 命令
## add
memoir add --filepath <path/to/file.md> \
	--title this-is-file.md \ 
	--summary "this is summary" \
	--category Optional<cate> \ 

其中title就是文件名 不允许重复 用小写英文字符+`-`连接

## remove
memoir remove --id id 

## list
memoir list [--limit N]

## update
大部分参数都是可选的
memoir update --id id \
	--title this-is-file.md \ 
	--summary "this is summary" \
	--category Optional<cate> \ 

## search
memoir search --query <query> or --keywords "kw1,kw2,kw3"

## check
检查全部md文件语法格式 列出不合法的 并说明语法格式是什么

其他命令应该不需要了 主要是为了agent能crud记忆 如果想要什么文件他直接cat就行
