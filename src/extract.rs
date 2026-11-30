//! Text extraction for the supported formats.
//!
//! Every extractor returns a list of [`Block`]s (paragraphs, headings, table
//! rows) with line, paragraph or page numbers, which [`crate::chunk`] then
//! packs into passages.

use std::io::{Cursor, Read};
use std::path::Path;

use crate::chunk::{Block, BlockKind};

/// The formats askdir can read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Markdown,
    Code,
    Html,
    Pdf,
    Docx,
    Csv,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::Markdown => "markdown",
            Kind::Code => "code",
            Kind::Html => "html",
            Kind::Pdf => "pdf",
            Kind::Docx => "docx",
            Kind::Csv => "csv",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Some(match s {
            "text" => Kind::Text,
            "markdown" => Kind::Markdown,
            "code" => Kind::Code,
            "html" => Kind::Html,
            "pdf" => Kind::Pdf,
            "docx" => Kind::Docx,
            "csv" => Kind::Csv,
            _ => return None,
        })
    }
}

const TEXT_EXT: &[&str] = &[
    "txt", "text", "log", "rst", "org", "adoc", "asciidoc", "tex", "nfo", "srt", "vtt",
];
const MARKDOWN_EXT: &[&str] = &["md", "markdown", "mdown", "mkd", "mdx"];
const CODE_EXT: &[&str] = &[
    "rs", "py", "js", "mjs", "cjs", "ts", "tsx", "jsx", "go", "java", "kt", "kts", "scala", "c",
    "h", "cc", "cpp", "cxx", "hpp", "hh", "cs", "fs", "vb", "rb", "php", "pl", "pm", "lua", "r",
    "jl", "swift", "m", "mm", "dart", "ex", "exs", "erl", "hs", "ml", "clj", "zig", "nim", "sh",
    "bash", "zsh", "fish", "ps1", "bat", "cmd", "sql", "toml", "yaml", "yml", "json", "ini", "cfg",
    "conf", "xml", "css", "scss", "less", "vue", "svelte", "gradle", "cmake", "proto", "graphql",
    "tf", "nix",
];

/// File names without a useful extension that are still text.
const TEXT_NAMES: &[&str] = &[
    "readme",
    "license",
    "changelog",
    "makefile",
    "dockerfile",
    "authors",
    "notice",
    "todo",
];

/// Picks the extractor for a path, or `None` for unsupported files.
pub fn kind_for(path: &Path) -> Option<Kind> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    match ext.as_deref() {
        Some("pdf") => Some(Kind::Pdf),
        Some("docx") => Some(Kind::Docx),
        Some("csv" | "tsv") => Some(Kind::Csv),
        Some("html" | "htm" | "xhtml") => Some(Kind::Html),
        Some(e) if MARKDOWN_EXT.contains(&e) => Some(Kind::Markdown),
        Some(e) if TEXT_EXT.contains(&e) => Some(Kind::Text),
        Some(e) if CODE_EXT.contains(&e) => Some(Kind::Code),
        Some(_) => None,
        None => {
            let name = path.file_name()?.to_str()?.to_ascii_lowercase();
            TEXT_NAMES.contains(&name.as_str()).then_some(Kind::Text)
        }
    }
}

/// Extracts blocks from file contents.
pub fn extract(kind: Kind, bytes: &[u8], path: &Path) -> Result<Vec<Block>, String> {
    match kind {
        Kind::Text | Kind::Code => Ok(paragraphs(&decode_text(bytes))),
        Kind::Markdown => Ok(markdown(&decode_text(bytes))),
        Kind::Html => Ok(html(&decode_text(bytes))),
        Kind::Csv => {
            let tab = path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("tsv"));
            Ok(csv(
                &decode_text(bytes),
                if tab { Some('\t') } else { None },
            ))
        }
        Kind::Docx => docx(bytes),
        Kind::Pdf => guarded(|| pdf(bytes)),
    }
}

/// Runs a third-party parser so that a panic on a malformed file becomes an
/// error for that file instead of ending the whole run.
fn guarded<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    std::panic::set_hook(previous);
    match result {
        Ok(r) => r,
        Err(_) => Err("the parser failed on this file (malformed or unsupported)".into()),
    }
}

// ---------------------------------------------------------------------------
// Plain text

/// Decodes text: UTF-8 (with or without BOM), UTF-16 with BOM, and as a
/// fallback Windows-1254 (Turkish; identical to Windows-1252 except for six
/// letters), which is what older Turkish text files usually are.
pub fn decode_text(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| cp1254(b)).collect(),
    }
}

fn cp1254(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{FFFD}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{FFFD}',
        '\u{FFFD}', '\u{FFFD}', '\u{FFFD}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›',
        'œ', '\u{FFFD}', '\u{FFFD}', 'Ÿ',
    ];
    match b {
        0x80..=0x9F => HIGH[(b - 0x80) as usize],
        0xD0 => 'Ğ',
        0xDD => 'İ',
        0xDE => 'Ş',
        0xF0 => 'ğ',
        0xFD => 'ı',
        0xFE => 'ş',
        _ => b as char,
    }
}

/// Paragraphs separated by blank lines, with their line numbers.
pub fn paragraphs(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut buf: Vec<&str> = Vec::new();
    let mut start = 0u32;
    for (i, line) in text.lines().enumerate() {
        let n = i as u32 + 1;
        if line.trim().is_empty() {
            flush_lines(&mut out, &mut buf, start, n - 1);
        } else {
            if buf.is_empty() {
                start = n;
            }
            buf.push(line.trim_end());
        }
    }
    let last = text.lines().count() as u32;
    flush_lines(&mut out, &mut buf, start, last);
    out
}

fn flush_lines(out: &mut Vec<Block>, buf: &mut Vec<&str>, start: u32, end: u32) {
    if !buf.is_empty() {
        out.push(Block::text(buf.join("\n"), Some(start), Some(end)));
        buf.clear();
    }
}

// ---------------------------------------------------------------------------
// Markdown

fn atx_heading(line: &str) -> Option<(u8, &str)> {
    let t = line.trim_start();
    if line.len() - t.len() > 3 {
        return None;
    }
    let level = t.bytes().take_while(|&b| b == b'#').count();
    if level == 0 || level > 6 {
        return None;
    }
    let rest = &t[level..];
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
        return None;
    }
    let text = rest.trim().trim_end_matches('#').trim();
    Some((level as u8, text))
}

fn fence_marker(line: &str) -> Option<&str> {
    let t = line.trim_start();
    if t.starts_with("```") {
        Some("```")
    } else if t.starts_with("~~~") {
        Some("~~~")
    } else {
        None
    }
}

/// Markdown: ATX (`#`) and setext headings, paragraphs, fenced code kept
/// together, YAML front matter kept as one block.
pub fn markdown(text: &str) -> Vec<Block> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut buf: Vec<&str> = Vec::new();
    let mut start = 0u32;
    let mut i = 0usize;

    if lines.first().is_some_and(|l| l.trim() == "---") {
        if let Some(end) = lines.iter().skip(1).position(|l| l.trim() == "---") {
            let body = lines[1..=end].join("\n");
            if !body.trim().is_empty() {
                out.push(Block::text(body, Some(2), Some(end as u32 + 1)));
            }
            i = end + 2;
        }
    }

    while i < lines.len() {
        let line = lines[i];
        let n = i as u32 + 1;
        if let Some(marker) = fence_marker(line) {
            flush_lines(&mut out, &mut buf, start, n - 1);
            let mut j = i + 1;
            while j < lines.len() && !lines[j].trim_start().starts_with(marker) {
                j += 1;
            }
            let body = lines[i + 1..j.min(lines.len())].join("\n");
            if !body.trim().is_empty() {
                out.push(Block::text(body, Some(n + 1), Some(j as u32)));
            }
            i = j + 1;
            continue;
        }
        if let Some((level, title)) = atx_heading(line) {
            flush_lines(&mut out, &mut buf, start, n - 1);
            if !title.is_empty() {
                out.push(Block::heading(level, title, Some(n)));
            }
        } else if buf.len() == 1 && is_setext_underline(line) {
            let level = if line.trim().starts_with('=') { 1 } else { 2 };
            out.push(Block::heading(level, buf[0].trim(), Some(start)));
            buf.clear();
        } else if line.trim().is_empty() {
            flush_lines(&mut out, &mut buf, start, n - 1);
        } else {
            if buf.is_empty() {
                start = n;
            }
            buf.push(line.trim_end());
        }
        i += 1;
    }
    flush_lines(&mut out, &mut buf, start, lines.len() as u32);
    out
}

fn is_setext_underline(line: &str) -> bool {
    let t = line.trim();
    !t.is_empty()
        && (t.bytes().all(|b| b == b'=') || (t.len() >= 2 && t.bytes().all(|b| b == b'-')))
}

// ---------------------------------------------------------------------------
// HTML

const SKIP_TAGS: &[&str] = &[
    "script", "style", "noscript", "template", "svg", "math", "iframe", "object",
];
const BLOCK_TAGS: &[&str] = &[
    "p",
    "div",
    "li",
    "ul",
    "ol",
    "tr",
    "table",
    "section",
    "article",
    "header",
    "footer",
    "nav",
    "main",
    "aside",
    "pre",
    "blockquote",
    "dd",
    "dt",
    "dl",
    "hr",
    "form",
    "figure",
    "figcaption",
    "caption",
    "thead",
    "tbody",
    "body",
    "address",
    "details",
    "summary",
];

struct HtmlState {
    out: Vec<Block>,
    buf: String,
    kind: BlockKind,
    start: u32,
    line: u32,
}

impl HtmlState {
    fn push_char(&mut self, c: char) {
        if c.is_whitespace() {
            if !self.buf.is_empty() && !self.buf.ends_with(' ') {
                self.buf.push(' ');
            }
        } else {
            if self.buf.is_empty() {
                self.start = self.line;
            }
            self.buf.push(c);
        }
    }

    fn flush(&mut self) {
        let text = self.buf.trim();
        if !text.is_empty() {
            let mut b = Block::text(text, Some(self.start), Some(self.line));
            b.kind = self.kind;
            self.out.push(b);
        }
        self.buf.clear();
    }
}

/// HTML: visible text only. `h1`-`h6` and `<title>` become headings, block
/// elements end paragraphs, scripts and styles are skipped, entities decoded.
pub fn html(src: &str) -> Vec<Block> {
    let mut st = HtmlState {
        out: Vec::new(),
        buf: String::new(),
        kind: BlockKind::Text,
        start: 1,
        line: 1,
    };
    let bytes = src.as_bytes();
    let mut i = 0usize;
    while i < src.len() {
        let c = src[i..].chars().next().unwrap();
        if c == '<' {
            let rest = &src[i..];
            if rest.starts_with("<!--") {
                let end = rest.find("-->").map(|e| e + 3).unwrap_or(rest.len());
                st.line += rest[..end].matches('\n').count() as u32;
                i += end;
                continue;
            }
            // Find the end of the tag, ignoring '>' inside quotes.
            let mut j = i + 1;
            let mut quote: Option<u8> = None;
            while j < bytes.len() {
                let b = bytes[j];
                match quote {
                    Some(q) if b == q => quote = None,
                    Some(_) => {}
                    None if b == b'"' || b == b'\'' => quote = Some(b),
                    None if b == b'>' => break,
                    None => {}
                }
                j += 1;
            }
            let tag = &src[i + 1..j.min(src.len())];
            st.line += tag.matches('\n').count() as u32;
            i = (j + 1).min(src.len());
            let closing = tag.starts_with('/');
            let name: String = tag
                .trim_start_matches('/')
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
                .to_ascii_lowercase();
            if name.is_empty() {
                continue;
            }
            if !closing && SKIP_TAGS.contains(&name.as_str()) && !tag.ends_with('/') {
                let lower = src[i..].to_ascii_lowercase();
                let end = lower
                    .find(&format!("</{name}"))
                    .map(|e| {
                        lower[e..]
                            .find('>')
                            .map(|g| e + g + 1)
                            .unwrap_or(lower.len())
                    })
                    .unwrap_or(lower.len());
                st.line += src[i..i + end].matches('\n').count() as u32;
                i += end;
                continue;
            }
            let heading_level = match name.as_str() {
                "title" => Some(1),
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => Some(name.as_bytes()[1] - b'0'),
                _ => None,
            };
            if let Some(level) = heading_level {
                st.flush();
                st.kind = if closing {
                    BlockKind::Text
                } else {
                    BlockKind::Heading(level)
                };
            } else if name == "br" {
                st.push_char('\n');
            } else if name == "td" || name == "th" {
                if !closing && !st.buf.is_empty() {
                    st.buf.push_str(" | ");
                }
            } else if BLOCK_TAGS.contains(&name.as_str()) {
                st.flush();
            }
            continue;
        }
        if c == '&' {
            if let Some((decoded, len)) = decode_entity(&src[i..]) {
                st.push_char(decoded);
                i += len;
                continue;
            }
        }
        if c == '\n' {
            st.line += 1;
        }
        st.push_char(c);
        i += c.len_utf8();
    }
    st.flush();
    st.out
}

/// Decodes one entity at the start of `s`; returns the char and its length.
fn decode_entity(s: &str) -> Option<(char, usize)> {
    let end = s[..s.len().min(12)].find(';')?;
    let body = &s[1..end];
    let c = if let Some(num) = body.strip_prefix('#') {
        let code = if let Some(hex) = num.strip_prefix(['x', 'X']) {
            u32::from_str_radix(hex, 16).ok()?
        } else {
            num.parse().ok()?
        };
        char::from_u32(code)?
    } else {
        match body {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            "nbsp" => ' ',
            "copy" => '©',
            "reg" => '®',
            "euro" => '€',
            "mdash" => '—',
            "ndash" => '–',
            "hellip" => '…',
            "laquo" => '«',
            "raquo" => '»',
            "lsquo" => '‘',
            "rsquo" => '’',
            "ldquo" => '“',
            "rdquo" => '”',
            "ccedil" => 'ç',
            "Ccedil" => 'Ç',
            "ouml" => 'ö',
            "Ouml" => 'Ö',
            "uuml" => 'ü',
            "Uuml" => 'Ü',
            "auml" => 'ä',
            "Auml" => 'Ä',
            "eacute" => 'é',
            "egrave" => 'è',
            "agrave" => 'à',
            "szlig" => 'ß',
            "scedil" => 'ş',
            "Scedil" => 'Ş',
            "gbreve" => 'ğ',
            "Gbreve" => 'Ğ',
            "inodot" | "imath" => 'ı',
            "Idot" => 'İ',
            _ => return None,
        }
    };
    Some((c, end + 1))
}

// ---------------------------------------------------------------------------
// CSV

/// CSV/TSV: one block per data row, written as `column: value` pairs so
/// that a passage reads well on its own. The delimiter is detected from the
/// first line (comma, semicolon or tab) unless given.
pub fn csv(text: &str, delimiter: Option<char>) -> Vec<Block> {
    let first = text.lines().next().unwrap_or("");
    let delim = delimiter.unwrap_or_else(|| {
        [',', ';', '\t', '|']
            .into_iter()
            .max_by_key(|d| first.matches(*d).count())
            .filter(|d| first.contains(*d))
            .unwrap_or(',')
    });
    let records = parse_csv(text, delim);
    let mut iter = records.into_iter();
    let Some((_, header)) = iter.next() else {
        return Vec::new();
    };
    let header: Vec<String> = header.into_iter().map(|h| h.trim().to_string()).collect();
    let mut out = Vec::new();
    for (line, row) in iter {
        let mut parts = Vec::new();
        for (i, value) in row.iter().enumerate() {
            let value = value.trim();
            if value.is_empty() {
                continue;
            }
            match header.get(i).filter(|h| !h.is_empty()) {
                Some(h) => parts.push(format!("{h}: {value}")),
                None => parts.push(value.to_string()),
            }
        }
        if !parts.is_empty() {
            out.push(Block::text(parts.join(" | "), Some(line), Some(line)));
        }
    }
    out
}

/// RFC 4180-style parser: quoted fields, doubled quotes, line breaks inside
/// quotes. Returns each record with the line it starts on.
fn parse_csv(text: &str, delim: char) -> Vec<(u32, Vec<String>)> {
    let mut records = Vec::new();
    let mut field = String::new();
    let mut row: Vec<String> = Vec::new();
    let mut in_quotes = false;
    let mut line = 1u32;
    let mut row_line = 1u32;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                if c == '\n' {
                    line += 1;
                }
                field.push(c);
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => in_quotes = true,
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                if row.iter().any(|f| !f.is_empty()) {
                    records.push((row_line, std::mem::take(&mut row)));
                } else {
                    row.clear();
                }
                line += 1;
                row_line = line;
            }
            c if c == delim => row.push(std::mem::take(&mut field)),
            c => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        if row.iter().any(|f| !f.is_empty()) {
            records.push((row_line, row));
        }
    }
    records
}

// ---------------------------------------------------------------------------
// DOCX

/// Uncompressed size limit for `word/document.xml`, against zip bombs.
const DOCX_XML_LIMIT: u64 = 64 * 1024 * 1024;

/// DOCX: paragraphs of `word/document.xml` in order, with Word heading styles
/// (also Turkish "Başlık" styles) and outline levels as headings. Location
/// numbers are paragraph numbers.
pub fn docx(bytes: &[u8]) -> Result<Vec<Block>, String> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("not a valid DOCX: {e}"))?;
    let mut xml = String::new();
    {
        let entry = archive
            .by_name("word/document.xml")
            .map_err(|_| "not a valid DOCX: word/document.xml is missing".to_string())?;
        entry
            .take(DOCX_XML_LIMIT)
            .read_to_string(&mut xml)
            .map_err(|e| format!("cannot read DOCX content: {e}"))?;
    }
    docx_xml(&xml)
}

fn docx_xml(xml: &str) -> Result<Vec<Block>, String> {
    use quick_xml::events::Event;
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut out = Vec::new();
    let mut para = String::new();
    let mut level: Option<u8> = None;
    let mut in_text = false;
    let mut in_para = false;
    let mut count = 0u32;

    let finish =
        |para: &mut String, level: &mut Option<u8>, count: &mut u32, out: &mut Vec<Block>| {
            *count += 1;
            let text = para.trim();
            if !text.is_empty() {
                match level {
                    Some(l) => out.push(Block::heading(*l, text, Some(*count))),
                    None => out.push(Block::text(text, Some(*count), Some(*count))),
                }
            }
            para.clear();
            *level = None;
        };

    loop {
        let ev = reader
            .read_event()
            .map_err(|e| format!("invalid DOCX XML: {e}"))?;
        match ev {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let is_empty = matches!(ev, Event::Empty(_));
                match e.name().as_ref() {
                    b"w:p" => {
                        if in_para {
                            finish(&mut para, &mut level, &mut count, &mut out);
                        }
                        in_para = !is_empty;
                        if is_empty {
                            count += 1;
                        }
                    }
                    b"w:t" if !is_empty => in_text = true,
                    b"w:tab" => para.push('\t'),
                    b"w:br" | b"w:cr" => para.push('\n'),
                    b"w:pStyle" => {
                        if let Some(v) = attr(e, b"w:val") {
                            level = level.or(heading_level_from_style(&v));
                        }
                    }
                    b"w:outlineLvl" => {
                        if let Some(n) = attr(e, b"w:val").and_then(|v| v.parse::<u8>().ok()) {
                            if n < 9 {
                                level = Some(n + 1);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::End(ref e) => match e.name().as_ref() {
                b"w:t" => in_text = false,
                b"w:p" => {
                    if in_para {
                        finish(&mut para, &mut level, &mut count, &mut out);
                    }
                    in_para = false;
                }
                _ => {}
            },
            Event::Text(t) if in_text => {
                let s = t.unescape().map_err(|e| format!("invalid DOCX XML: {e}"))?;
                para.push_str(&s);
            }
            Event::CData(t) if in_text => para.push_str(&String::from_utf8_lossy(&t)),
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(out)
}

fn attr(e: &quick_xml::events::BytesStart, name: &[u8]) -> Option<String> {
    e.try_get_attribute(name)
        .ok()
        .flatten()
        .and_then(|a| a.unescape_value().ok().map(|v| v.into_owned()))
}

fn heading_level_from_style(style: &str) -> Option<u8> {
    let s = style.to_ascii_lowercase();
    if s == "title" || s == "konuba" || s == "konubal" {
        return Some(1);
    }
    for prefix in ["heading", "balk", "baslik", "berschrift", "titre"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            let digits: String = rest.chars().filter(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.parse::<u8>() {
                return Some(n.clamp(1, 9));
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// PDF

/// PDF: the text layer of every page. Line breaks are inferred from text
/// positions and a larger vertical gap starts a new paragraph. Scanned pages
/// without a text layer yield nothing (there is no OCR).
pub fn pdf(bytes: &[u8]) -> Result<Vec<Block>, String> {
    let doc = lopdf::Document::load_mem(bytes).map_err(|e| format!("cannot read PDF: {e}"))?;
    if doc.is_encrypted() {
        return Err("the PDF is encrypted".into());
    }
    let mut paras: Vec<(u32, String, f32)> = Vec::new();
    for (page_no, page_id) in doc.get_pages() {
        let Ok(page) = pdf_page_text(&doc, page_id) else {
            continue;
        };
        for p in page {
            let joined = join_pdf_lines(&p.text);
            if !joined.is_empty() {
                paras.push((page_no, joined, p.size));
            }
        }
    }
    // The body size is the one most text is set in. Short paragraphs in a
    // clearly larger size are taken as headings, the largest as level 1.
    let key = |s: f32| (s * 2.0).round() as i64;
    let mut by_size: std::collections::HashMap<i64, usize> = std::collections::HashMap::new();
    for (_, t, s) in &paras {
        *by_size.entry(key(*s)).or_default() += t.chars().count();
    }
    let body = by_size
        .iter()
        .max_by_key(|(k, n)| (**n, -**k))
        .map(|(k, _)| *k)
        .unwrap_or(0);
    let is_heading = |t: &str, s: f32| {
        key(s) as f32 >= body as f32 * 1.15
            && t.chars().count() <= 150
            && t.chars().any(char::is_alphabetic)
    };
    let mut heading_sizes: Vec<i64> = paras
        .iter()
        .filter(|(_, t, s)| is_heading(t, *s))
        .map(|(_, _, s)| key(*s))
        .collect();
    heading_sizes.sort_unstable_by(|a, b| b.cmp(a));
    heading_sizes.dedup();
    let mut out = Vec::new();
    for (page, text, size) in paras {
        let mut b = if is_heading(&text, size) {
            let level = heading_sizes
                .iter()
                .position(|&k| k == key(size))
                .unwrap_or(0)
                .min(2) as u8
                + 1;
            Block::heading(level, text, None)
        } else {
            Block::text(text, None, None)
        };
        b.page = Some(page);
        out.push(b);
    }
    Ok(out)
}

/// Joins the lines of a PDF paragraph, undoing hyphenation at line ends.
fn join_pdf_lines(para: &str) -> String {
    let mut out = String::new();
    for line in para.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if out.ends_with('-')
            && !out.ends_with(" -")
            && line.chars().next().is_some_and(char::is_lowercase)
        {
            out.pop();
        } else if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(line);
    }
    out
}

fn num(o: &lopdf::Object) -> Option<f32> {
    match o {
        lopdf::Object::Integer(i) => Some(*i as f32),
        lopdf::Object::Real(r) => Some(*r),
        _ => None,
    }
}

/// A paragraph of a PDF page and the font size it starts with.
struct PdfPara {
    text: String,
    size: f32,
}

fn pdf_page_text(doc: &lopdf::Document, page_id: lopdf::ObjectId) -> Result<Vec<PdfPara>, String> {
    use lopdf::content::Content;
    use lopdf::Object;

    const LIMIT: usize = 64 * 1024 * 1024;
    let fonts = doc.get_page_fonts(page_id).map_err(|e| e.to_string())?;
    let encodings: std::collections::BTreeMap<Vec<u8>, lopdf::Encoding> = fonts
        .into_iter()
        .filter_map(|(name, font)| {
            font.get_font_encoding_with_limit(doc, LIMIT)
                .ok()
                .map(|e| (name, e))
        })
        .collect();
    let data = doc
        .get_page_content_with_limit(page_id, LIMIT)
        .map_err(|e| e.to_string())?;
    let content = Content::decode(&data).map_err(|e| e.to_string())?;

    let mut paras: Vec<PdfPara> = Vec::new();
    let mut enc: Option<&lopdf::Encoding> = None;
    let mut size = 12.0f32;
    let mut scale = 1.0f32;
    let mut y = 0.0f32;
    let mut leading = 0.0f32;
    let mut last_y: Option<f32> = None;
    // Vertical part of the current transformation matrix (scale, offset),
    // with the q/Q stack. Generators such as reportlab place each paragraph
    // with `cm` and use small text matrices inside it.
    let mut ctm = (1.0f32, 0.0f32);
    let mut ctm_stack: Vec<(f32, f32)> = Vec::new();

    let show = |paras: &mut Vec<PdfPara>,
                last_y: &mut Option<f32>,
                y: f32,
                size: f32,
                scale: f32,
                s: &str| {
        let eff = (size * scale).abs().max(1.0);
        let mut new_para = paras.is_empty();
        if let Some(ly) = *last_y {
            let gap = (ly - y).abs();
            let cur = paras.last().map(|p| p.size).unwrap_or(eff);
            if gap > 1.8 * eff {
                new_para = true;
            } else if gap > 0.3 * eff {
                // A new line in a clearly different font size starts a new
                // paragraph (a heading followed by body text).
                if (eff - cur).abs() > 0.15 * cur.max(eff) {
                    new_para = true;
                } else if let Some(p) = paras.last_mut() {
                    if !p.text.ends_with('\n') {
                        p.text.push('\n');
                    }
                }
            }
        }
        if new_para {
            paras.push(PdfPara {
                text: String::new(),
                size: eff,
            });
        }
        if let Some(p) = paras.last_mut() {
            p.text.push_str(s);
        }
        *last_y = Some(y);
    };
    let decode = |enc: Option<&lopdf::Encoding>, bytes: &[u8]| -> String {
        match enc {
            Some(e) => lopdf::Document::decode_text(e, bytes)
                .unwrap_or_else(|_| bytes.iter().map(|&b| b as char).collect()),
            None => bytes.iter().map(|&b| b as char).collect(),
        }
    };

    for op in &content.operations {
        let ops = &op.operands;
        match op.operator.as_str() {
            "q" => ctm_stack.push(ctm),
            "Q" => ctm = ctm_stack.pop().unwrap_or((1.0, 0.0)),
            "cm" => {
                let d = ops.get(3).and_then(num).unwrap_or(1.0);
                let f = ops.get(5).and_then(num).unwrap_or(0.0);
                ctm = (ctm.0 * d, ctm.0 * f + ctm.1);
            }
            "BT" => {
                y = 0.0;
                scale = 1.0;
            }
            "Tf" => {
                if let Some(Object::Name(name)) = ops.first() {
                    enc = encodings.get(name);
                }
                if let Some(s) = ops.get(1).and_then(num) {
                    size = s;
                }
            }
            "TL" => leading = ops.first().and_then(num).unwrap_or(leading),
            "Td" | "TD" => {
                let ty = ops.get(1).and_then(num).unwrap_or(0.0);
                if op.operator == "TD" {
                    leading = -ty;
                }
                y += ty * scale;
            }
            "Tm" => {
                scale = ops.get(3).and_then(num).unwrap_or(1.0).abs().max(0.01);
                y = ops.get(5).and_then(num).unwrap_or(0.0);
            }
            "T*" => y -= leading.max(size) * scale,
            "Tj" | "'" | "\"" => {
                if op.operator != "Tj" {
                    y -= leading.max(size) * scale;
                }
                if let Some(Object::String(bytes, _)) = ops.last() {
                    let s = decode(enc, bytes);
                    let (py, ps) = (ctm.0 * y + ctm.1, (ctm.0 * scale).abs());
                    show(&mut paras, &mut last_y, py, size, ps, &s);
                }
            }
            "TJ" => {
                if let Some(Object::Array(items)) = ops.first() {
                    let mut s = String::new();
                    for item in items {
                        match item {
                            Object::String(bytes, _) => s.push_str(&decode(enc, bytes)),
                            other => {
                                if num(other).is_some_and(|n| n < -250.0) && !s.ends_with(' ') {
                                    s.push(' ');
                                }
                            }
                        }
                    }
                    let (py, ps) = (ctm.0 * y + ctm.1, (ctm.0 * scale).abs());
                    show(&mut paras, &mut last_y, py, size, ps, &s);
                }
            }
            _ => {}
        }
    }
    Ok(paras)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(blocks: &[Block]) -> Vec<String> {
        blocks
            .iter()
            .map(|b| match b.kind {
                BlockKind::Heading(l) => format!("H{l}:{}", b.text),
                BlockKind::Text => b.text.clone(),
            })
            .collect()
    }

    #[test]
    fn kinds_by_extension() {
        assert_eq!(kind_for(Path::new("a/B.PDF")), Some(Kind::Pdf));
        assert_eq!(kind_for(Path::new("notes.md")), Some(Kind::Markdown));
        assert_eq!(kind_for(Path::new("main.rs")), Some(Kind::Code));
        assert_eq!(kind_for(Path::new("x.tsv")), Some(Kind::Csv));
        assert_eq!(kind_for(Path::new("README")), Some(Kind::Text));
        assert_eq!(kind_for(Path::new("photo.jpg")), None);
        assert_eq!(kind_for(Path::new("binary")), None);
    }

    #[test]
    fn decodes_utf8_bom_utf16_and_windows_1254() {
        assert_eq!(decode_text(b"\xEF\xBB\xBFabc"), "abc");
        assert_eq!(decode_text(b"\xFF\xFEa\x00\xE7\x00"), "aç");
        // "Şişli ılık" in Windows-1254.
        assert_eq!(decode_text(b"\xDE\xEF\xFEli \xFDl\xFDk"), "Şïşli ılık");
        assert_eq!(decode_text(b"\xDEi\xFEli"), "Şişli");
    }

    #[test]
    fn plain_paragraphs_with_line_numbers() {
        let b = paragraphs("one\ntwo\n\n\nthree\n");
        assert_eq!(texts(&b), ["one\ntwo", "three"]);
        assert_eq!((b[0].line_start, b[0].line_end), (Some(1), Some(2)));
        assert_eq!((b[1].line_start, b[1].line_end), (Some(5), Some(5)));
    }

    #[test]
    fn markdown_headings_fences_and_front_matter() {
        let md = "---\ntitle: Notes\n---\n# Top\n\nPara one\ncontinues.\n\nSetext\n------\n\n```sh\n# not a heading\n```\n\n### Deep ###\ntext";
        let b = markdown(md);
        assert_eq!(
            texts(&b),
            [
                "title: Notes",
                "H1:Top",
                "Para one\ncontinues.",
                "H2:Setext",
                "# not a heading",
                "H3:Deep",
                "text"
            ]
        );
        assert_eq!(b[1].line_start, Some(4));
        assert_eq!(b[2].line_start, Some(6));
        assert!(atx_heading("#hashtag").is_none());
    }

    #[test]
    fn html_visible_text_headings_and_entities() {
        let src = "<html><head><title>Guide</title><style>p{color:red}</style>\n<script>var x = '<p>';</script></head>\n<body><h2 class=\"a\">Kurulum &amp; Ayarlar</h2>\n<p>First&nbsp;para with <b>bold</b>.<br>Next line.</p><!-- hidden -->\n<ul><li>One</li><li>Two &#252; &ccedil;</li></ul><table><tr><td>a</td><td>b</td></tr></table></body></html>";
        let b = html(src);
        assert_eq!(
            texts(&b),
            [
                "H1:Guide",
                "H2:Kurulum & Ayarlar",
                "First para with bold. Next line.",
                "One",
                "Two ü ç",
                "a | b"
            ]
        );
        assert_eq!(b[1].line_start, Some(3));
    }

    #[test]
    fn csv_rows_become_labelled_blocks() {
        let b = csv(
            "name;city;note\nAyşe;İzmir;\"says \"\"hi\"\"\nthere\"\n\nCan;Ankara;\n",
            None,
        );
        assert_eq!(
            texts(&b),
            [
                "name: Ayşe | city: İzmir | note: says \"hi\"\nthere",
                "name: Can | city: Ankara"
            ]
        );
        assert_eq!(b[0].line_start, Some(2));
        assert_eq!(b[1].line_start, Some(5));
    }

    #[test]
    fn docx_paragraphs_and_heading_styles() {
        let xml = r#"<w:document xmlns:w="x"><w:body>
            <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Kira</w:t></w:r></w:p>
            <w:p><w:r><w:t xml:space="preserve">Süre </w:t></w:r><w:r><w:t>12 ay &amp; daha.</w:t></w:r></w:p>
            <w:p/>
            <w:p><w:pPr><w:pStyle w:val="Balk2"/></w:pPr><w:r><w:t>Depozito</w:t></w:r></w:p>
            <w:p><w:r><w:t>A</w:t><w:tab/><w:t>B</w:t></w:r></w:p>
        </w:body></w:document>"#;
        let b = docx_xml(xml).unwrap();
        assert_eq!(
            texts(&b),
            ["H1:Kira", "Süre 12 ay & daha.", "H2:Depozito", "A\tB"]
        );
        assert_eq!(b[1].line_start, Some(2));
        assert_eq!(b[2].line_start, Some(4));
    }

    #[test]
    fn pdf_lines_are_joined_and_dehyphenated() {
        assert_eq!(
            join_pdf_lines("The ten-\nant must\n pay."),
            "The tenant must pay."
        );
        assert_eq!(join_pdf_lines("A -\nB"), "A - B");
    }

    #[test]
    fn garbage_pdf_is_an_error_not_a_panic() {
        assert!(extract(Kind::Pdf, b"%PDF-1.4 garbage", Path::new("x.pdf")).is_err());
        assert!(extract(Kind::Docx, b"PK nope", Path::new("x.docx")).is_err());
    }
}
