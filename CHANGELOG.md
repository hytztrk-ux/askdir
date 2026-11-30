# Changelog

All notable changes to this project are documented in this file.
The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.0] - 2026-11-30

First public release.

### Added

- Single `askdir` binary with the commands `init`, `index`, `search`, `ask`,
  `chat`, `status` and `watch`.
- Text extraction from plain text, Markdown, source code, HTML, PDF (text
  layer only), DOCX and CSV/TSV, with line, paragraph, row or page numbers.
  Text files that are not UTF-8 are read as Windows-1254 (Turkish).
- Passages that follow headings and paragraphs, with overlap between
  neighbours and the heading path stored with each passage. PDF headings are
  recognised by font size.
- Index in one SQLite file (`.askdir.db`) next to the data, with FTS5 full-text
  search (SQLite is bundled). Incremental updates: unchanged files are skipped
  by size and modification time, then by content hash; deleted files are
  removed.
- Folding for search that treats `I`, `İ`, `ı` and `i` alike and ignores
  diacritics, so Turkish text matches with or without Turkish letters.
- `.gitignore`, `.ignore` and `.askdirignore` files, `exclude` patterns, a
  size limit and hidden-file handling.
- Optional embeddings through Ollama or any OpenAI-compatible `/embeddings`
  endpoint, stored in the same file; hybrid search fuses BM25 and cosine
  similarity by reciprocal rank.
- `ask` and `chat` through a local Ollama or OpenAI-compatible chat endpoint,
  with streamed answers, numbered citations and a dedicated "not in the
  documents" result. Endpoints that are not on this machine are refused
  unless `allow_remote = true`.
- `--json` output for `search`, `ask` and `status`.
- English and Turkish output (`--lang`, config, or the system locale).
- CI and release workflows.

[Unreleased]: https://github.com/hytztrk-ux/askdir/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/hytztrk-ux/askdir/releases/tag/v0.1.0
