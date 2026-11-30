# Contributing to askdir

Thank you for your interest in askdir. Bug reports, ideas and pull requests are
welcome, in English or Turkish.

## Reporting bugs

Please open an issue with:

- the askdir version (`askdir --version`) and your operating system,
- the relevant part of your `askdir.toml`,
- for extraction problems, a small file that shows the problem, if you can
  share one (**never send documents with private content**),
- for `ask` problems, which server and model you use (Ollama, llama.cpp,
  LM Studio, ...), and what you expected and what happened.

## Development

You need a stable Rust toolchain (1.88 or newer). No other system libraries are
required: SQLite is bundled and TLS uses rustls.

```sh
cargo build
cargo test
cargo fmt --all
cargo clippy --all-targets -- -D warnings
```

CI runs exactly these checks on Linux, Windows and macOS, so please run them
before opening a pull request.

### Tests

- Tests must not need the internet or a real model. Model servers are imitated
  by the small HTTP server in `tests/common/mod.rs` (`MockServer`), which also
  has helpers that build PDF and DOCX fixtures.
- Extraction, chunking, folding and citation parsing are tested without I/O in
  the modules themselves. Please keep it that way.
- A new file format needs an extraction test with a fixture built in the test and an
  entry in `tests/extract.rs::every_format_is_indexed_and_searchable`.
- Ranking changes should keep `tests/ranking.rs` passing in both languages.

### Project layout

| Path | Contents |
|---|---|
| `src/extract.rs` | Text extraction per format |
| `src/chunk.rs` | Splitting blocks into overlapping passages |
| `src/normalize.rs` | Folding (case, diacritics, Turkish I), query terms |
| `src/walk.rs` | Finding files, ignore rules, size limit |
| `src/indexer.rs` | Incremental indexing and embedding |
| `src/store.rs` | SQLite schema, FTS5, vectors |
| `src/search.rs` | BM25, reciprocal rank fusion, snippets |
| `src/llm.rs` | Embedding and chat clients, the loopback guard |
| `src/ask.rs` | Prompt, "not in the documents" marker, citations |
| `src/config.rs` | `askdir.toml` loading and validation |
| `src/i18n.rs` | English and Turkish texts |
| `src/main.rs` | Command-line interface |
| `tests/` | Integration tests |

### Guidelines

- Keep the binary small and the dependency tree lean. Discuss new dependencies
  in an issue first.
- Nothing may send document content to a host that is not on this machine
  unless the user set `allow_remote = true`. No telemetry, ever.
- User-visible text must exist in both English and Turkish (`src/i18n.rs`).
- Update `README.md`, `README.tr.md`, `docs/` and `CHANGELOG.md` when behaviour or
  configuration changes.

## License

By contributing, you agree that your contributions are licensed under the MIT
license of this project.
