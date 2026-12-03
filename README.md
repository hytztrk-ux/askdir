<p align="center">
  <img src="assets/banner.svg" alt="askdir: ask questions about a folder of documents" width="820">
</p>

<p align="center">
  Point it at a folder and ask questions about the documents in it, entirely on your own machine, with answers that cite the files and passages they come from.
</p>

<p align="center">
  <a href="https://github.com/hytztrk-ux/askdir/actions/workflows/ci.yml"><img src="https://github.com/hytztrk-ux/askdir/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/rust-1.88%2B-orange.svg" alt="Rust 1.88+">
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20Windows-lightgrey.svg" alt="Platforms: Linux, macOS, Windows">
</p>

<p align="center">
  <b>English</b> · <a href="README.tr.md">Türkçe</a> · <a href="README.zh-CN.md">简体中文</a>
</p>

---

askdir reads a folder of contracts, notes, manuals or code, splits the text
into passages and keeps them in one SQLite file next to your data. You can
search that index right away, with no model at all. If you run a model
locally (Ollama, llama.cpp, LM Studio and similar), `askdir ask` hands it the
best passages and the question, and prints the answer with numbered sources
you can open and check. Nothing is uploaded: askdir refuses to talk to a
model server that is not on your computer unless you allow it explicitly.
It is one binary with no runtime to install, for anyone who has a folder of
documents and a question about them.

<p align="center">
  <img src="assets/search.svg" alt="askdir index and askdir search: the folder is indexed, and the search finds the termination clause on page 2 of a PDF lease, with the matching word highlighted" width="820">
</p>

<p align="center"><sub>Real output of the release binary on a small sample folder (two PDFs,
two DOCX files, Markdown, HTML, CSV and text, in English and Turkish).</sub></p>

Search works the same in Turkish: case and diacritics are folded, so
"kombi basinc dusuk" typed without Turkish letters finds "Su basıncı düşük":

<p align="center">
  <img src="assets/search-tr.svg" alt="askdir search and askdir status with Turkish output; the query without Turkish letters matches words with them" width="820">
</p>

## Quick start

Building from source is the way to install it today (Rust 1.88 or newer).
Prebuilt binaries for Linux, macOS and Windows are on the [Releases page](https://github.com/hytztrk-ux/askdir/releases).

```sh
cargo install --git https://github.com/hytztrk-ux/askdir --locked

cd ~/Documents/contracts
askdir index                      # creates .askdir.db in this folder
askdir search "notice period"     # ranked passages, no model needed
```

To ask questions, run a model locally and tell askdir about it. With
[Ollama](https://ollama.com):

```sh
ollama pull llama3.1:8b
askdir init                       # writes a commented askdir.toml
$EDITOR askdir.toml               # [chat] model = "llama3.1:8b"
askdir ask "How much notice do I need to give to end the lease?"
askdir chat                       # several questions, with follow-ups
```

An answer looks like this. This one was produced by the release binary
against the scripted mock server from the test suite, not by a real model,
so the wording of the answer is canned; the layout is what askdir prints:

```text
$ askdir ask "How much notice do I need to give to end the lease?"
Asking llama3.1:8b with 5 passage(s)...
You need to give three months' written notice, sent by registered letter or
e-mail [1]. During the first year you may only terminate for job relocation [1].

Sources
  [1] contracts/lease-agreement.pdf, p. 2, 3. Termination
```

If the passages do not contain the answer, the model is told to say so, and
askdir prints "The indexed documents do not seem to contain the answer."
followed by the passages it was given, and exits with code 1.

## What it does

- **Formats:** plain text, Markdown, source code, HTML, PDF (text layer),
  DOCX and CSV/TSV. Each passage remembers where it came from: lines, page,
  paragraph or row, and the heading it sits under.
- **Passages that respect the structure:** a heading starts a new passage,
  paragraphs are packed up to about 1000 characters, long paragraphs are cut
  at sentence ends, and neighbouring passages overlap a little.
- **Incremental:** `askdir index` skips files whose size and modification
  time are unchanged, hashes the rest to skip files that were only touched,
  and removes files that were deleted. `askdir watch` repeats this every few
  seconds.
- **Respects your ignore files:** `.gitignore`, `.ignore` and
  `.askdirignore`, plus `exclude` patterns and a size limit in the config.
- **Search without a model:** SQLite FTS5 with BM25 ranking. Questions are
  reduced to their meaningful words (English and Turkish stopwords are
  dropped), any word may match, longer words also match as a prefix
  ("sözleşme" finds "sözleşmesi"), and matches are highlighted.
- **Turkish-aware folding:** `I`, `İ`, `ı` and `i` are the same letter for
  search, and diacritics are ignored, so "ISTANBUL", "İstanbul" and
  "istanbul" find each other. Old Windows-1254 text files are decoded.
- **Optional embeddings:** point askdir at a local embedding endpoint
  (Ollama or any OpenAI-compatible `/embeddings`) and vectors are stored in
  the same file. Search then fuses BM25 and cosine similarity by reciprocal
  rank, so a question about "cancelling the lease" can find "terminate the
  agreement". Without embeddings everything still works.
- **Answers only from your documents:** `ask` and `chat` send the best
  passages to a local chat model with instructions to answer only from them,
  cite passage numbers, and say when the answer is not there. The answer is
  streamed as it is written, and the cited sources are listed after it.
- **Stays on your machine:** model endpoints must be `localhost`,
  `127.0.0.1` or `::1` unless you set `allow_remote = true`. No telemetry,
  no account.
- **Scriptable:** `--json` on `search`, `ask` and `status`, documented exit
  codes, and output in English or Turkish.

## How it works

```mermaid
flowchart LR
    folder[Your folder] --> walk[Walk<br/>ignore files, size limit]
    walk --> extract[Extract text<br/>txt, md, code, html, pdf, docx, csv]
    extract --> chunk[Passages<br/>headings, paragraphs, overlap]
    chunk --> db[(.askdir.db<br/>passages, FTS5, vectors)]
    chunk -. optional .-> emb[Local embedding server]
    emb -.-> db
    q[Question] --> search[BM25 + cosine<br/>rank fusion]
    db --> search
    search --> results[askdir search<br/>ranked passages]
    search --> chat[Local chat model<br/>answer only from passages]
    chat --> answer[askdir ask<br/>answer + numbered sources]
```

The index is a single SQLite file, `.askdir.db`, in the root of the folder.
File paths in it are relative, so you can move or copy the folder together
with its index. Search terms and indexed text go through the same folding
step before they reach SQLite's tokenizer, so case, diacritics and the
Turkish dotted and dotless I behave the same on both sides. Hybrid search
takes the top 50 passages from each ranking and combines them with
reciprocal rank fusion (k = 60), so neither scale has to be tuned against the
other.

## Compared with the usual options

| | askdir | Desktop search (Spotlight, Windows Search, recoll) | Chat app with document upload | Self-hosted RAG web app |
|---|---|---|---|---|
| Answers questions | Yes, through your local model, with cited passages | No, finds files | Yes | Yes |
| Search without a model | Yes, passage-level with highlights | Yes, usually file-level | No | Sometimes |
| Where your documents go | Nowhere; the model must run on this machine unless you allow otherwise | Stay local | Usually to the provider | Your server |
| What you install | One binary; the index is one file next to the data | Built into the OS or a package | An app or a browser | Usually containers, a vector database and a web stack |
| Scanned PDFs (OCR) | No | Some do | Usually yes | Often |

If you need OCR, a team-wide shared index, or a web interface, a self-hosted
RAG application is the better fit. askdir is for one person and one folder,
from the terminal.

## Measured numbers

Measured on the machine this was built on (Linux x86_64, glibc, 2 cores
shared with other builds running at the same time), with the release binary.
Wall time and peak resident memory were taken from Python's
`subprocess`/`resource` around each command. They are measurements, not
guarantees.

| | |
|---|---|
| Release binary (`target/release/askdir`, stripped) | 5.8 MiB (6 086 520 bytes) |
| First index of 10 109 files (all `.rs` and `.md` files of the project's dependency sources, 156 MiB) | 21 to 25 s (two runs), 198 320 passages, peak memory 21.2 to 21.8 MiB |
| Size of that index (`.askdir.db`) | 242.4 MiB |
| Re-index with nothing changed | 0.06 to 0.20 s |
| Keyword search over those 198 320 passages | 10 to 50 ms per query, peak memory under 14 MiB |
| Hybrid search, 22 349 passages with 384-dimension vectors | 30 to 50 ms per query, including the request that embeds the query |
| Index of those 22 349 passages without / with vectors | 22.4 MiB / 66.0 MiB |

The hybrid numbers used a local Python mock that returns pseudo-random
384-dimension vectors, not a real embedding model, so they show askdir's own
cost (reading and comparing every vector) and not the speed of any model.
With a real model, embedding every passage during `askdir index` takes as
long as your hardware needs for that model; the query embedding adds one
model call per search. Vectors are compared by a full scan, which is fine for
tens of thousands of passages and gets slower in proportion beyond that.

## Documentation

The full reference is in [docs/reference.md](docs/reference.md): every
command and option, exit codes, every configuration key, how folding and
ranking work, the prompt sent to the model, setting up Ollama, llama.cpp and
LM Studio, the JSON output, and the index file layout. A commented example
config is in [`askdir.example.toml`](askdir.example.toml); `askdir init`
writes the same file.

## Limitations

Things askdir 0.1 does not do, or does in a limited way:

- **No OCR.** Scanned PDFs and images of text have no text layer, so there is
  nothing to index. `askdir index` lists such files as "without extractable
  text".
- **PDF text comes from the text layer as written.** Multi-column layouts,
  tables and footnotes can come out in a mixed-up order; headings are guessed
  from font size. Encrypted PDFs are skipped. Legacy `.doc`, `.odt`, `.rtf`,
  `.xlsx`, `.pptx` and e-books are not read.
- **Answer quality depends on your model.** askdir chooses the passages and
  instructs the model to answer only from them and to cite them, but a small
  local model can still misread a passage, cite the wrong number or ignore
  the instruction. Check the sources it lists.
- **Keyword search misses paraphrases.** Without embeddings, "cancel" does
  not find "terminate". Prefix matching helps with Turkish suffixes when you
  type the root ("sözleşme" finds "sözleşmesi"), but not the other way round,
  and not when the stem itself changes ("fesih" does not find
  "feshedebilir"). There is no stemming or synonym list.
- **Real model servers were only imitated.** The Ollama and
  OpenAI-compatible APIs (chat streaming, embeddings, error responses) were
  tested against local mock servers built from the published API formats,
  not against a running Ollama, llama.cpp or LM Studio. The example answer
  above is from such a mock.
- **Short chat memory.** `askdir chat` keeps the last six questions and
  answers (without their passages) to fit small context windows, so long
  follow-up chains lose the beginning of the conversation.
- **Vector search is a full scan.** Comfortable up to tens of thousands of
  passages; there is no approximate nearest-neighbour index.
- **`askdir watch` polls** (every 10 seconds by default) instead of using
  file-system notifications, and walks the whole folder each time.
- **The index is larger than the text.** About 1.5 times the size of the
  source text in the measurement above, and more with embeddings.
- Error details that come from the operating system, SQLite or a model
  server are in English even with `--lang tr`.

## Roadmap

Ideas, not promises:

- File-system notifications for `askdir watch`.
- More formats: ODT, XLSX, PPTX, EPUB, e-mail (`.eml`, mbox).
- A light Turkish and English stemmer as an option for keyword search.
- Re-ranking the retrieved passages with a local cross-encoder.
- `askdir ask --files` to restrict a question to some files or folders.
- An approximate vector index for very large folders.
- OCR through an external tool, if one is installed.

## Contributing

Bug reports and pull requests are welcome, in English or Turkish. See
[CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE) © The askdir contributors

---

<p align="center"><sub>Built and maintained at <a href="https://nexnexus.com">NEXNEXUS</a>.</sub></p>
