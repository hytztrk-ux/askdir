# askdir reference

**English** | [Türkçe](reference.tr.md) · [Back to the README](../README.md)

- [Commands](#commands)
- [Exit codes](#exit-codes)
- [Where askdir looks for things](#where-askdir-looks-for-things)
- [Configuration reference](#configuration-reference)
- [Supported formats](#supported-formats)
- [How search works](#how-search-works)
- [How answers are produced](#how-answers-are-produced)
- [Why only local model servers](#why-only-local-model-servers)
- [Setting up a local model](#setting-up-a-local-model)
- [JSON output](#json-output)
- [The index file](#the-index-file)

## Commands

| Command | What it does |
|---|---|
| `askdir init [--global] [--force]` | Writes a commented `askdir.toml` into the folder (or the per-user config with `--global`, or the path given with `--config`). |
| `askdir index [DIR] [--rebuild] [--no-embed]` | Indexes `DIR` (default: the current directory) into `DIR/.askdir.db`, or brings an existing index up to date. `--rebuild` starts from scratch; `--no-embed` skips embeddings even if they are configured. |
| `askdir search QUERY... [-n N] [--keyword-only] [--json]` | Prints the best passages with file, location, heading and a highlighted snippet. Needs no model. `--keyword-only` ignores configured embeddings. |
| `askdir ask QUESTION... [-m MODEL] [-k N] [--json]` | Retrieves `N` passages (default `chat.passages`, 6), sends them with the question to the local chat model, streams the answer and lists the cited sources. With `--json` the answer is not streamed. |
| `askdir chat [-m MODEL] [-k N]` | Reads questions from standard input, one per line, and answers each like `ask`. Follow-up questions see the previous questions and answers. `/sources` lists the last passages, `/clear` forgets the conversation, an empty line or `/quit` ends it. |
| `askdir status [--json]` | Shows the folder, the index file and its size, the config in use, file and passage counts, embedding coverage, the chat model, the time of the last run, and how many files are new, modified or deleted since. |
| `askdir watch [DIR] [--interval SECONDS]` | Indexes once, then checks the folder every `SECONDS` (default 10) and re-indexes what changed, until stopped with Ctrl-C. |

Global options, accepted before or after the command:

| Option | Description |
|---|---|
| `-C, --dir DIR` | Start looking for the index in `DIR` instead of the current directory. |
| `--index FILE` | Use this index file (also `ASKDIR_INDEX`). With `askdir index`, the index can live outside the folder; the folder is then recorded in the index. |
| `-c, --config FILE` | Use this configuration file (also `ASKDIR_CONFIG`). |
| `--lang en\|tr` | Language of the output. Default: `language` from the config, else `LC_ALL`, `LC_MESSAGES` or `LANG`, else the system locale. |
| `--color auto\|always\|never` | Colors in the output. `auto` uses colors on a terminal unless `NO_COLOR` is set. Without colors, matched words in snippets are shown in `[brackets]`. |

Every command has `--help`.

## Exit codes

| Code | Meaning |
|---|---|
| `0` | Success. |
| `1` | Nothing found: `search` had no results, or `ask` found no matching passages or the model said the documents do not contain the answer. |
| `2` | Usage, configuration or index error (bad option, invalid config, no index found, unreadable file). |
| `3` | A model server failed: it could not be reached, answered with an error, sent something unusable, or is not on this machine and remote hosts are not allowed. |

`askdir index` exits with `0` even if embeddings could not be computed; it
prints a warning, the keyword index is complete, and the next run continues
where the embeddings stopped. `askdir status --json` shows how many passages
still lack a vector.

## Where askdir looks for things

**The index.** `askdir index` writes `.askdir.db` into the root of the folder
it indexes. All other commands look for `.askdir.db` in the current directory
(or `--dir`) and then in each parent directory, the way git finds its
repository, so `askdir search` works from any subfolder. `--index` overrides
this.

**The configuration**, first match wins:

1. `--config FILE` or `ASKDIR_CONFIG`,
2. `askdir.toml` in the root of the indexed folder,
3. the per-user file: `$XDG_CONFIG_HOME/askdir/askdir.toml`, else
   `~/.config/askdir/askdir.toml`; on Windows `%APPDATA%\askdir\askdir.toml`,
4. built-in defaults (keyword search only, no chat model).

A per-user file is convenient when all your folders use the same local
models.

**What is never indexed:** `.askdir.db` itself, `askdir.toml` and
`.askdirignore` in the root, the explicit config file, hidden files and
folders (unless `include_hidden = true`), anything matched by `.gitignore`,
`.ignore` or `.askdirignore` files in the folder or its subfolders (git does
not need to be installed, and the folder does not need to be a repository),
anything matched by `exclude`, files above `max_file_mb`, and files of
unsupported types.

## Configuration reference

A complete, commented example is in [`askdir.example.toml`](../askdir.example.toml).
`askdir init` writes the same file. Unknown keys are rejected, so typos are
caught, and invalid values are reported together.

### Top level

| Key | Default | Description |
|---|---|---|
| `language` | `"auto"` | `"en"`, `"tr"` or `"auto"`. |

### `[index]`

| Key | Default | Description |
|---|---|---|
| `max_file_mb` | `25` | Files larger than this many MiB are skipped and listed. |
| `include_hidden` | `false` | Index hidden files and folders (names starting with a dot, or with the hidden attribute on Windows). |
| `follow_symlinks` | `false` | Follow symbolic links. |
| `exclude` | `[]` | Extra patterns in `.gitignore` syntax, e.g. `["node_modules/", "*.min.js", "archive/2019/"]`. |
| `chunk_chars` | `1000` | Maximum passage size in characters (at least 200). |
| `overlap_chars` | `150` | How much text of a passage is repeated at the start of the next one (at most half of `chunk_chars`). |

Changing `chunk_chars` or `overlap_chars` rebuilds the index on the next
`askdir index`, because passages of two shapes should not be mixed.

### `[search]`

| Key | Default | Description |
|---|---|---|
| `limit` | `10` | Number of results of `askdir search` (override with `-n`). |
| `min_similarity` | `0.3` | With embeddings: vector matches below this cosine similarity are ignored, so a query about something absent does not return the "least unrelated" passages. Good values depend on the embedding model; lower it if hybrid search finds too little. |

### `[chat]`

| Key | Default | Description |
|---|---|---|
| `api` | `"ollama"` | `"ollama"` (Ollama's own API) or `"openai"` (any OpenAI-compatible server). |
| `url` | `"http://127.0.0.1:11434"` | Base URL. For `openai`, include the `/v1` part, e.g. `http://127.0.0.1:8080/v1`. |
| `model` | – | Model name as the server knows it. Required for `ask` and `chat` (or pass `--model`). |
| `passages` | `6` | Passages sent with each question (override with `-k`). |
| `temperature` | `0.1` | Sampling temperature; low values keep the model close to the passages. |
| `timeout_secs` | `300` | How long to wait for the next piece of the answer. |
| `api_key_env` | – | Name of an environment variable holding an API key, sent as `Authorization: Bearer ...`. For servers started with an API key. |

### `[embeddings]` (optional)

| Key | Default | Description |
|---|---|---|
| `api` | `"ollama"` | `"ollama"` (`POST /api/embed`) or `"openai"` (`POST /embeddings`). |
| `url` | `"http://127.0.0.1:11434"` | Base URL, as for `[chat]`. |
| `model` | – | Embedding model, e.g. `nomic-embed-text`. Required. |
| `batch_size` | `16` | Passages per request during indexing. |
| `timeout_secs` | `120` | Time limit for one request. |
| `api_key_env` | – | As for `[chat]`. |

When this section is present, `askdir index` computes a vector for every
passage that has none for this model yet, after the text index is up to date.
Changing the model computes new vectors on the next run, which replace the
old ones; until then, search uses only vectors of the configured model. Each
passage is embedded as its
path, heading and the first 2000 characters of its text.

### `[network]`

| Key | Default | Description |
|---|---|---|
| `allow_remote` | `false` | Allow `[chat]` and `[embeddings]` URLs that are not on this machine. See [below](#why-only-local-model-servers). |

## Supported formats

| Format | Extensions | Location shown | Notes |
|---|---|---|---|
| Plain text | `txt`, `text`, `log`, `rst`, `org`, `adoc`, `tex`, `srt`, `vtt`, ... and `README`, `LICENSE`, `Makefile`, ... without extension | lines (`L12-18`) | UTF-8, UTF-16 with BOM; anything else is read as Windows-1254 (Turkish, a superset of Windows-1252 except for six letters). |
| Markdown | `md`, `markdown`, `mdx`, ... | lines | `#` and underlined headings start passages; fenced code stays together; YAML front matter is kept as one block. |
| Source code and config | `rs`, `py`, `js`, `ts`, `go`, `java`, `c`, `cpp`, `cs`, `rb`, `php`, `sh`, `sql`, `toml`, `yaml`, `json`, `xml`, `css`, ... | lines | Split at blank lines. |
| HTML | `html`, `htm`, `xhtml` | lines | Visible text only; `<title>` and `h1`-`h6` become headings; `script`, `style` and similar are skipped; entities are decoded. |
| PDF | `pdf` | pages (`p. 3`) | Text layer only, no OCR. Lines and paragraphs are inferred from text positions; short lines in a clearly larger font become headings. Encrypted PDFs are skipped. |
| DOCX | `docx` | paragraphs (`¶ 12`) | Paragraphs in document order, including tables; Word heading styles (also Turkish "Başlık") and outline levels become headings. |
| CSV, TSV | `csv`, `tsv` | lines | The first row is the header. Each row becomes `column: value | column: value`, so a passage reads well on its own. The delimiter (`,` `;` tab `|`) is detected from the first line. |

A file that cannot be read is recorded with its error and listed by
`askdir index`, but not retried until it changes. A file that gives no text
(a scanned PDF) is listed as "without extractable text".

## How search works

1. **Folding.** The indexed text and the query go through the same step:
   lowercase, `I`/`İ`/`ı`/`i` all become `i`, diacritics are removed (`ş`→`s`,
   `ğ`→`g`, `é`→`e`, ...), `ß`→`ss`. "KİRA SÖZLEŞMESİ", "kira sozlesmesi"
   and "Kira Sözleşmesi" are the same for search. The original text is kept
   for display.
2. **Query terms.** The query is split into words; common English and
   Turkish words ("the", "what", "ve", "için", "nedir", ...) are dropped
   unless nothing else is left.
3. **Matching.** Any term may match. Terms of four or more letters also match
   as a prefix, so "contract" finds "contracts" and "sözleşme" finds
   "sözleşmesi". Shorter terms must match exactly.
4. **Ranking.** SQLite FTS5 ranks by BM25 over three columns: the passage
   text, its heading path (weighted double) and the file path. Passages that
   match more of the terms, and rarer terms, come first.
5. **Hybrid (with embeddings).** The query is embedded by the same model, the
   cosine similarity to every stored vector is computed, and vectors below
   `min_similarity` are dropped. The top 50 of each ranking are combined with
   reciprocal rank fusion: each passage scores the sum of `1 / (60 + rank)`
   over the rankings it appears in. A passage found by both rises to the top.
   If the embedding server cannot be reached at search time, askdir warns and
   uses keywords only.
6. **Snippets.** The window of about 240 characters with the most matched
   words is shown, and the matches are highlighted in the original spelling.

## How answers are produced

`askdir ask` retrieves the best `passages` passages with the search above and
sends two messages to the chat model. The system message:

```text
You answer questions about the user's own documents. You are given numbered passages taken from those documents.

Rules:
1. Answer only from the passages. Do not use outside knowledge, and do not guess.
2. After each statement, cite the passage numbers it comes from in square brackets, like [1] or [2][3].
3. If the passages do not contain the answer, reply with exactly NOT_IN_DOCUMENTS and nothing else.
4. If the passages answer only part of the question, answer that part and say what is missing.
5. Answer in the language of the question. Be concise.
```

The user message lists the passages as `[n] (path, location, heading)`
followed by the text, then `Question: ...`.

- The answer is printed as it arrives. askdir holds back the first few
  characters until it is clear whether the reply is the `NOT_IN_DOCUMENTS`
  marker; if it is, askdir prints "The indexed documents do not seem to
  contain the answer." instead, lists the passages the model was given, and
  exits with `1`.
- Citations such as `[1]`, `[2][3]`, `[1, 4]` and `[2-3]` are read from the
  answer, and the cited passages are listed under "Sources". If the answer
  cites nothing usable, all passages that were sent are listed instead.
- If no passage matches the question at all, nothing is sent to the model.
- In `askdir chat`, retrieval for a follow-up question also uses the previous
  question, so "and the deposit?" still finds the lease. The last six
  questions and answers are sent as conversation history, without their
  passages.

A small model may still ignore these rules. The listed sources are there so
you can check.

## Why only local model servers

The point of askdir is that your documents stay on your computer. Asking a
question sends the text of several passages to the model server; computing
embeddings sends every passage in the folder. If the configured URL pointed
to another machine, a mistyped host, a copied config or a cloud API would
receive your contracts or notes.

So askdir accepts only `localhost`, names ending in `.localhost`, `127.0.0.0/8`
and `::1` (also as `::ffff:127.0.0.1`). Host names are not resolved for this
check, so a DNS answer cannot redirect the traffic. Anything else is refused
with exit code `3` before a connection is made, unless you set:

```toml
[network]
allow_remote = true
```

Do that only for a server you trust with the files, for example your own
model server on your home network. The check applies to `[chat]` and
`[embeddings]`. askdir makes no other network connections.

## Setting up a local model

The ports below are the defaults of these servers at the time of writing;
check your server's documentation if they differ. Only the API formats were
tested, against mock servers (see Limitations in the README).

### Ollama

```sh
ollama pull llama3.1:8b          # a chat model
ollama pull nomic-embed-text     # optional, for hybrid search
```

```toml
[chat]
api = "ollama"
url = "http://127.0.0.1:11434"
model = "llama3.1:8b"

[embeddings]
api = "ollama"
url = "http://127.0.0.1:11434"
model = "nomic-embed-text"
```

### llama.cpp (`llama-server`)

Start the server with a chat model (and, for embeddings, a second server with
an embedding model and `--embedding`):

```toml
[chat]
api = "openai"
url = "http://127.0.0.1:8080/v1"
model = "local"          # llama-server serves whatever model it loaded
```

### LM Studio

Start the local server in LM Studio, load a model, and use its name:

```toml
[chat]
api = "openai"
url = "http://127.0.0.1:1234/v1"
model = "the-model-name-shown-in-lm-studio"
```

Any other server with OpenAI-compatible `/v1/chat/completions` (streaming) and
`/v1/embeddings` endpoints (vLLM, LocalAI, Ollama's `/v1`) works the same way.
Models with a larger context window can take more passages (`passages`).

## JSON output

`askdir search --json "notice"` on the sample folder from the README (keys
are printed in alphabetical order; `text` shortened here):

```json
{
  "mode": "keyword",
  "query": "notice",
  "results": [
    {
      "heading": "3. Termination",
      "highlights": [[68, 74]],
      "keyword_rank": 1,
      "kind": "pdf",
      "line_end": null,
      "line_start": null,
      "location": "p. 2",
      "page_end": 2,
      "page_start": 2,
      "path": "contracts/lease-agreement.pdf",
      "rank": 1,
      "score": 2.2674941494668377,
      "similarity": null,
      "snippet": "Either party may terminate this agreement with three months written notice, sent by registered letter or e-mail to the address in section 9. During the first year, the tenant may terminate only for job relocation.",
      "text": "Either party may terminate this agreement with three months written notice, sent ...",
      "vector_rank": null
    }
  ],
  "terms": ["notice"],
  "warning": null
}
```

`mode` is `keyword` or `hybrid`. `score` is the negated BM25 score in keyword
mode and the fused score in hybrid mode; higher is better in both, but the
two are not comparable. `highlights` are `[start, end)` offsets in characters
(not bytes) into `snippet`. `warning` is set when the vector search failed.

`askdir ask --json "How much notice do I need to give?"` prints, after the
model has finished (the answer here came from the mock server used in the
tests):

```json
{
  "answer": "You need to give three months' written notice [1].",
  "answered": true,
  "citations": [1],
  "mode": "keyword",
  "model": "llama3.1:8b",
  "question": "How much notice do I need to give?",
  "reason": null,
  "sources": [
    {
      "cited": true,
      "heading": "3. Termination",
      "location": "p. 2",
      "n": 1,
      "path": "contracts/lease-agreement.pdf",
      "text": "Either party may terminate this agreement with three months written notice, ..."
    }
  ]
}
```

When the documents do not contain the answer, `answer` is `null`, `answered`
is `false` and `reason` is `"not_in_documents"`; when no passage matched,
`reason` is `"no_passages"` and `sources` is empty.

`askdir status --json` has the keys `root`, `index`, `index_bytes`, `config`,
`files`, `files_without_text`, `passages`, `embeddings` (`model`, `api`,
`url`, `embedded`, `missing`, or `null`), `chat` (`model`, `api`, `url`, or
`null`), `allow_remote`, `last_indexed` (Unix time) and `stale` (`new`,
`modified`, `deleted`).

## The index file

`.askdir.db` is an ordinary SQLite 3 database (schema version 1 in
`PRAGMA user_version`). You can open it with the `sqlite3` tool:

| Table | Contents |
|---|---|
| `files` | Relative path, format, size, modification time (ns), content hash (XXH3-64), number of passages, extraction error. |
| `passages` | Text, heading path, line or paragraph range, page range, order within the file. |
| `passages_fts` | FTS5 index (contentless) over the folded text, heading and path. |
| `embeddings` | One vector per passage and model: little-endian `f32` values. |
| `meta` | Chunking settings, time of the last run, and the folder when the index lives elsewhere. |

The file uses SQLite's rollback journal, so while `askdir index` writes, a
temporary `.askdir.db-journal` appears next to it and disappears afterwards.
Deleting `.askdir.db` is always safe; `askdir index` builds a new one. Add
`.askdir.db` to your `.gitignore` if the folder is a repository.
