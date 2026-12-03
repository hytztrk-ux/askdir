<p align="center">
  <img src="assets/banner.svg" alt="askdir：向一个文件夹里的文档提问" width="820">
</p>

<p align="center">
  指定一个文件夹，就可以向其中的文档提问，全程在你自己的机器上完成，回答会注明出自哪些文件和段落。
</p>

<p align="center">
  <a href="https://github.com/hytztrk-ux/askdir/actions/workflows/ci.yml"><img src="https://github.com/hytztrk-ux/askdir/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/rust-1.88%2B-orange.svg" alt="Rust 1.88+">
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20Windows-lightgrey.svg" alt="Platforms: Linux, macOS, Windows">
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.tr.md">Türkçe</a> · <b>简体中文</b>
</p>

> 本文为英文 README 的翻译。如有出入，以[英文版](README.md)为准。

---

askdir 读取一个装有合同、笔记、手册或代码的文件夹，把文本切分成段落，保存在数据旁边的一个 SQLite 文件中。你马上就可以搜索这个索引，完全不需要模型。如果你在本地运行模型（Ollama、llama.cpp、LM Studio 等），`askdir ask` 会把最相关的段落和问题交给它，并打印带编号出处的回答，你可以打开核对。不会上传任何内容：除非你明确允许，askdir 拒绝连接不在你电脑上的模型服务器。它是一个二进制文件，不需要安装运行时，适合任何手头有一堆文档、又对它们有疑问的人。

<p align="center">
  <img src="assets/search.svg" alt="askdir index 和 askdir search：文件夹被索引，搜索在一份 PDF 租约的第 2 页找到终止条款，匹配的词被高亮" width="820">
</p>

<p align="center"><sub>发布版二进制文件在一个小示例文件夹上的真实输出（两个 PDF、两个 DOCX 文件、Markdown、HTML、CSV 和文本，包含英文和土耳其文）。</sub></p>

土耳其文的搜索同样好用：大小写和变音符号会被统一，所以不带土耳其字母输入的“kombi basinc dusuk”能找到“Su basıncı düşük”：

<p align="center">
  <img src="assets/search-tr.svg" alt="以土耳其文输出的 askdir search 和 askdir status；不带土耳其字母的查询能匹配带有这些字母的词" width="820">
</p>

## 快速开始

目前从源码编译是安装方式（需要 Rust 1.88 或更高版本）。Linux、macOS 和 Windows 的预编译二进制文件在 [Releases 页面](https://github.com/hytztrk-ux/askdir/releases)。

```sh
cargo install --git https://github.com/hytztrk-ux/askdir --locked

cd ~/Documents/contracts
askdir index                      # 在此文件夹中创建 .askdir.db
askdir search "notice period"     # 按相关度排序的段落，不需要模型
```

要提问，先在本地运行一个模型，再告诉 askdir。以 [Ollama](https://ollama.com) 为例：

```sh
ollama pull llama3.1:8b
askdir init                       # 生成带注释的 askdir.toml
$EDITOR askdir.toml               # [chat] model = "llama3.1:8b"
askdir ask "How much notice do I need to give to end the lease?"
askdir chat                       # 连续提多个问题，可以追问
```

回答如下所示。这个回答由发布版二进制文件对测试套件中的脚本化模拟服务器生成，而不是真实模型，所以回答的措辞是预设的；格式则是 askdir 实际打印的样子：

```text
$ askdir ask "How much notice do I need to give to end the lease?"
Asking llama3.1:8b with 5 passage(s)...
You need to give three months' written notice, sent by registered letter or
e-mail [1]. During the first year you may only terminate for job relocation [1].

Sources
  [1] contracts/lease-agreement.pdf, p. 2, 3. Termination
```

如果段落中没有答案，模型会被要求如实说明，askdir 会打印“The indexed documents do not seem to contain the answer.”，然后列出交给模型的段落，并以退出码 1 退出。

## 功能

- **格式：** 纯文本、Markdown、源代码、HTML、PDF（文本层）、DOCX 和 CSV/TSV。每个段落都记得自己的来源：行号、页码、段落或行，以及所在的标题。
- **尊重文档结构的段落切分：** 标题开始一个新段落，段落最多合并到约 1000 个字符，过长的段落在句子结尾处切开，相邻段落之间有少量重叠。
- **增量索引：** `askdir index` 跳过大小和修改时间都没有变化的文件，对其余文件计算哈希以跳过只是被“碰了一下”的文件，并移除已删除的文件。`askdir watch` 每隔几秒重复一次。
- **遵守你的忽略文件：** `.gitignore`、`.ignore` 和 `.askdirignore`，以及配置中的 `exclude` 模式和大小限制。
- **无需模型的搜索：** 使用 SQLite FTS5 和 BM25 排序。问题会被精简为有意义的词（去掉英文和土耳其文的停用词），任何一个词都可以匹配，较长的词也按前缀匹配（“sözleşme”能找到“sözleşmesi”），匹配内容会被高亮。
- **照顾土耳其文的字符统一：** 搜索时 `I`、`İ`、`ı` 和 `i` 被视为同一个字母，变音符号被忽略，所以“ISTANBUL”、“İstanbul”和“istanbul”可以互相找到。旧的 Windows-1254 编码文本文件也能正确解码。
- **可选的嵌入向量：** 把 askdir 指向本地的嵌入端点（Ollama 或任何兼容 OpenAI 的 `/embeddings`），向量就会保存在同一个文件中。搜索时用倒数排名融合把 BM25 和余弦相似度结合起来，所以关于“cancelling the lease”的问题能找到“terminate the agreement”。没有嵌入向量时一切照常工作。
- **只依据你的文档回答：** `ask` 和 `chat` 把最相关的段落发给本地对话模型，并指示它只依据这些段落回答、引用段落编号、在没有答案时如实说明。回答边生成边输出，结束后列出所引用的出处。
- **留在你的机器上：** 模型端点必须是 `localhost`、`127.0.0.1` 或 `::1`，除非你设置 `allow_remote = true`。没有遥测，不需要账号。
- **便于脚本使用：** `search`、`ask` 和 `status` 支持 `--json`，退出码有文档说明，输出为英文或土耳其文。

## 工作原理

```mermaid
flowchart LR
    folder[你的文件夹] --> walk[遍历<br/>忽略文件、大小限制]
    walk --> extract[提取文本<br/>txt、md、代码、html、pdf、docx、csv]
    extract --> chunk[段落<br/>标题、自然段、重叠]
    chunk --> db[(.askdir.db<br/>段落、FTS5、向量)]
    chunk -. 可选 .-> emb[本地嵌入服务器]
    emb -.-> db
    q[问题] --> search[BM25 + 余弦<br/>排名融合]
    db --> search
    search --> results[askdir search<br/>排序后的段落]
    search --> chat[本地对话模型<br/>只依据段落回答]
    chat --> answer[askdir ask<br/>回答 + 编号出处]
```

索引是文件夹根目录下的单个 SQLite 文件 `.askdir.db`。其中的文件路径是相对路径，所以你可以把文件夹连同索引一起移动或复制。搜索词和被索引的文本在进入 SQLite 分词器之前经过同样的统一处理，所以大小写、变音符号以及土耳其文带点和不带点的 I 在两边表现一致。混合搜索从每种排序中各取前 50 个段落，用倒数排名融合（k = 60）合并，所以两种分数的尺度不需要相互调校。

## 与常见方案对比

| | askdir | 桌面搜索（Spotlight、Windows Search、recoll） | 支持上传文档的聊天应用 | 自托管 RAG 网页应用 |
|---|---|---|---|---|
| 能回答问题 | 能，通过你的本地模型，并引用段落 | 不能，只能找文件 | 能 | 能 |
| 无需模型的搜索 | 能，精确到段落并高亮 | 能，通常只到文件级别 | 不能 | 有时可以 |
| 你的文档去了哪里 | 哪儿也不去；除非你允许，模型必须在本机运行 | 留在本地 | 通常发给服务商 | 你的服务器 |
| 需要安装什么 | 一个二进制文件；索引是数据旁边的一个文件 | 系统自带或一个软件包 | 一个应用或浏览器 | 通常需要容器、向量数据库和一整套网页技术栈 |
| 扫描版 PDF（OCR） | 不支持 | 部分支持 | 通常支持 | 经常支持 |

如果你需要 OCR、团队共享的索引或网页界面，自托管的 RAG 应用更合适。askdir 面向的是一个人、一个文件夹，在终端里使用。

## 实测数据

在编译它的机器上用发布版二进制文件测得（Linux x86_64，glibc，2 核，同时与其他编译任务共用）。实际耗时和峰值常驻内存通过 Python 的 `subprocess`/`resource` 包裹每条命令获得。这些是实测数据，不是保证。

| | |
|---|---|
| 发布版二进制文件（`target/release/askdir`，已 strip） | 5.8 MiB（6 086 520 字节） |
| 首次索引 10 109 个文件（项目依赖源码中的所有 `.rs` 和 `.md` 文件，156 MiB） | 21 至 25 秒（两次运行），198 320 个段落，峰值内存 21.2 至 21.8 MiB |
| 该索引的大小（`.askdir.db`） | 242.4 MiB |
| 没有任何变化时重新索引 | 0.06 至 0.20 秒 |
| 在这 198 320 个段落中进行关键词搜索 | 每次查询 10 至 50 ms，峰值内存低于 14 MiB |
| 混合搜索，22 349 个带 384 维向量的段落 | 每次查询 30 至 50 ms，包括对查询进行嵌入的请求 |
| 这 22 349 个段落的索引，不带 / 带向量 | 22.4 MiB / 66.0 MiB |

混合搜索的数据使用了一个返回伪随机 384 维向量的本地 Python 模拟服务，而不是真实的嵌入模型，所以它反映的是 askdir 自身的开销（读取并比较每个向量），而不是任何模型的速度。使用真实模型时，`askdir index` 期间为每个段落生成嵌入所需的时间取决于你的硬件运行该模型的速度；每次搜索对查询进行嵌入会多一次模型调用。向量通过全量扫描进行比较，对数万个段落没有问题，超过这个规模会按比例变慢。

## 文档

完整参考见 [docs/reference.md](docs/reference.md)：每个命令和选项、退出码、每个配置项、字符统一和排序的工作方式、发送给模型的提示词、Ollama、llama.cpp 和 LM Studio 的设置、JSON 输出，以及索引文件的结构。带注释的示例配置见 [`askdir.example.toml`](askdir.example.toml)；`askdir init` 生成的也是这个文件。

## 局限

askdir 0.1 不做或只做了有限支持的事情：

- **没有 OCR。** 扫描版 PDF 和文字图片没有文本层，所以没有可索引的内容。`askdir index` 会把这类文件列为“没有可提取的文本”。
- **PDF 文本按文本层原样读取。** 多栏排版、表格和脚注可能以混乱的顺序出现；标题根据字号推测。加密的 PDF 会被跳过。旧版 `.doc`、`.odt`、`.rtf`、`.xlsx`、`.pptx` 和电子书不会被读取。
- **回答质量取决于你的模型。** askdir 负责挑选段落，并指示模型只依据它们回答、引用它们，但小型本地模型仍然可能误读段落、引用错误的编号或无视指示。请核对它列出的出处。
- **关键词搜索找不到同义改写。** 没有嵌入向量时，“cancel”找不到“terminate”。当你输入词根时，前缀匹配有助于处理土耳其文的后缀（“sözleşme”能找到“sözleşmesi”），但反过来不行，词干本身变化时也不行（“fesih”找不到“feshedebilir”）。没有词干提取或同义词表。
- **中文分词未经测试。** 关键词搜索使用 SQLite 默认的分词方式，它按空格和标点切词，不会对中文进行分词，因此中文文档的关键词搜索效果可能很有限。对中文文档，建议启用嵌入向量。
- **真实模型服务器只是被模拟过。** Ollama 和兼容 OpenAI 的 API（流式对话、嵌入、错误响应）是在根据公开 API 格式构建的本地模拟服务器上测试的，而不是在运行中的 Ollama、llama.cpp 或 LM Studio 上。上面的示例回答就来自这样的模拟服务器。
- **对话记忆较短。** 为了适应较小的上下文窗口，`askdir chat` 只保留最近六轮问答（不含其段落），所以很长的追问链会丢失对话的开头。
- **向量搜索是全量扫描。** 数万个段落以内很流畅；没有近似最近邻索引。
- **`askdir watch` 采用轮询**（默认每 10 秒），而不是使用文件系统通知，并且每次都遍历整个文件夹。
- **索引比文本更大。** 在上面的测量中约为源文本大小的 1.5 倍，带嵌入向量时更大。
- 即使使用 `--lang tr`，来自操作系统、SQLite 或模型服务器的错误详情仍是英文。

## 路线图

只是想法，不是承诺：

- 为 `askdir watch` 使用文件系统通知。
- 更多格式：ODT、XLSX、PPTX、EPUB、电子邮件（`.eml`、mbox）。
- 为关键词搜索提供可选的轻量土耳其文和英文词干提取。
- 用本地 cross-encoder 对检索到的段落重新排序。
- `askdir ask --files`，把问题限定在某些文件或文件夹。
- 为非常大的文件夹提供近似向量索引。
- 如果安装了外部 OCR 工具，通过它进行 OCR。

## 参与贡献

欢迎提交 bug 报告和 pull request，可以用英文或土耳其文，也欢迎使用中文。参见 [CONTRIBUTING.md](CONTRIBUTING.md)。

## 许可证

[MIT](LICENSE) © askdir 贡献者

---

<p align="center"><sub>由 <a href="https://nexnexus.com">NEXNEXUS</a> 开发和维护。</sub></p>
