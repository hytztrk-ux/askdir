//! Splits extracted blocks into overlapping passages.
//!
//! A heading always starts a new passage, and the heading path ("Lease >
//! Termination") travels with every passage below it. Paragraphs are packed
//! together up to `max_chars`; a paragraph that is too long on its own is cut
//! at sentence ends, and only as a last resort between words. When a passage
//! is full, the next one starts with the tail of the previous one (up to
//! `overlap_chars`) so a sentence near the boundary is found in both.

/// What a block of extracted text is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    /// A heading with its level (1 is the top level).
    Heading(u8),
    Text,
}

/// One paragraph, heading, table row or similar unit from an extractor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub kind: BlockKind,
    pub text: String,
    /// First and last line (or paragraph / row number, depending on the
    /// format), 1-based. `None` when the format has no such notion.
    pub line_start: Option<u32>,
    pub line_end: Option<u32>,
    /// PDF page, 1-based.
    pub page: Option<u32>,
}

impl Block {
    pub fn text(text: impl Into<String>, line_start: Option<u32>, line_end: Option<u32>) -> Self {
        Block {
            kind: BlockKind::Text,
            text: text.into(),
            line_start,
            line_end,
            page: None,
        }
    }

    pub fn heading(level: u8, text: impl Into<String>, line: Option<u32>) -> Self {
        Block {
            kind: BlockKind::Heading(level),
            text: text.into(),
            line_start: line,
            line_end: line,
            page: None,
        }
    }
}

/// A passage as stored in the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage {
    pub text: String,
    /// Heading path, e.g. "Lease agreement > Termination".
    pub heading: Option<String>,
    pub line_start: Option<u32>,
    pub line_end: Option<u32>,
    pub page_start: Option<u32>,
    pub page_end: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkOptions {
    pub max_chars: usize,
    pub overlap_chars: usize,
}

impl Default for ChunkOptions {
    fn default() -> Self {
        ChunkOptions {
            max_chars: 1000,
            overlap_chars: 150,
        }
    }
}

#[derive(Debug, Clone)]
struct Piece {
    text: String,
    chars: usize,
    line_start: Option<u32>,
    line_end: Option<u32>,
    page: Option<u32>,
    /// True for text copied from the previous passage as overlap.
    overlap: bool,
}

struct Builder {
    opts: ChunkOptions,
    pieces: Vec<Piece>,
    chars: usize,
    heading: Option<String>,
    out: Vec<Passage>,
}

impl Builder {
    fn has_fresh(&self) -> bool {
        self.pieces.iter().any(|p| !p.overlap)
    }

    fn emit(&mut self) {
        if !self.has_fresh() {
            self.pieces.clear();
            self.chars = 0;
            return;
        }
        let text = self
            .pieces
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        let line_start = self.pieces.iter().find_map(|p| p.line_start);
        let line_end = self.pieces.iter().rev().find_map(|p| p.line_end);
        let page_start = self.pieces.iter().find_map(|p| p.page);
        let page_end = self.pieces.iter().rev().find_map(|p| p.page);
        self.out.push(Passage {
            text,
            heading: self.heading.clone(),
            line_start,
            line_end,
            page_start,
            page_end,
        });
        self.pieces.clear();
        self.chars = 0;
    }

    /// Emits the current passage and seeds the next one with its tail.
    fn emit_with_overlap(&mut self) {
        let budget = self.opts.overlap_chars;
        let mut carried: Vec<Piece> = Vec::new();
        if budget > 0 {
            let mut used = 0;
            for p in self.pieces.iter().rev() {
                if used + p.chars <= budget {
                    used += p.chars + 2;
                    carried.push(Piece {
                        overlap: true,
                        ..p.clone()
                    });
                } else {
                    if carried.is_empty() {
                        let tail = tail_at_boundary(&p.text, budget);
                        if !tail.is_empty() {
                            carried.push(Piece {
                                chars: tail.chars().count(),
                                text: tail.to_string(),
                                line_start: p.line_end,
                                line_end: p.line_end,
                                page: p.page,
                                overlap: true,
                            });
                        }
                    }
                    break;
                }
            }
            carried.reverse();
        }
        self.emit();
        self.chars = carried.iter().map(|p| p.chars + 2).sum();
        self.pieces = carried;
    }

    fn push(&mut self, piece: Piece) {
        if self.has_fresh() && self.chars + piece.chars > self.opts.max_chars {
            self.emit_with_overlap();
            // An overlap that leaves no room for the new piece is dropped.
            if self.chars + piece.chars > self.opts.max_chars {
                self.pieces.clear();
                self.chars = 0;
            }
        }
        self.chars += piece.chars + 2;
        self.pieces.push(piece);
    }
}

/// Splits blocks into passages.
pub fn chunk(blocks: &[Block], opts: ChunkOptions) -> Vec<Passage> {
    let opts = ChunkOptions {
        max_chars: opts.max_chars.max(100),
        overlap_chars: opts.overlap_chars.min(opts.max_chars / 2),
    };
    let mut b = Builder {
        opts,
        pieces: Vec::new(),
        chars: 0,
        heading: None,
        out: Vec::new(),
    };
    let mut stack: Vec<(u8, String)> = Vec::new();
    for block in blocks {
        let text = block.text.trim();
        if text.is_empty() {
            continue;
        }
        match block.kind {
            BlockKind::Heading(level) => {
                b.emit();
                while stack.last().is_some_and(|(l, _)| *l >= level) {
                    stack.pop();
                }
                stack.push((level, collapse_ws(text)));
                b.heading = Some(
                    stack
                        .iter()
                        .map(|(_, t)| t.as_str())
                        .collect::<Vec<_>>()
                        .join(" > "),
                );
            }
            BlockKind::Text => {
                for part in split_long(text, opts.max_chars) {
                    b.push(Piece {
                        chars: part.chars().count(),
                        text: part,
                        line_start: block.line_start,
                        line_end: block.line_end,
                        page: block.page,
                        overlap: false,
                    });
                }
            }
        }
    }
    b.emit();
    b.out
}

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Byte offsets just after each sentence end (". ", "! ", "? ", line break).
fn sentence_ends(text: &str) -> Vec<usize> {
    let mut ends = Vec::new();
    let mut prev: Option<char> = None;
    for (i, c) in text.char_indices() {
        if c == '\n' || (c.is_whitespace() && matches!(prev, Some('.' | '!' | '?' | ';' | ':'))) {
            ends.push(i + c.len_utf8());
        }
        prev = Some(c);
    }
    ends
}

/// Cuts a text that is longer than `max` chars into parts of at most `max`
/// chars, preferring sentence ends, then whitespace.
fn split_long(text: &str, max: usize) -> Vec<String> {
    if text.chars().count() <= max {
        return vec![text.to_string()];
    }
    let mut parts = Vec::new();
    let mut rest = text;
    while rest.chars().count() > max {
        let limit = byte_at_char(rest, max);
        let cut = sentence_ends(rest)
            .into_iter()
            .rfind(|&e| e <= limit && e > limit / 3)
            .or_else(|| {
                rest[..limit]
                    .char_indices()
                    .filter(|(_, c)| c.is_whitespace())
                    .map(|(i, _)| i)
                    .rfind(|&i| i > limit / 3)
            })
            .unwrap_or(limit);
        let (head, tail) = rest.split_at(cut);
        let head = head.trim();
        if !head.is_empty() {
            parts.push(head.to_string());
        }
        rest = tail.trim_start();
    }
    if !rest.trim().is_empty() {
        parts.push(rest.trim().to_string());
    }
    parts
}

fn byte_at_char(s: &str, n: usize) -> usize {
    s.char_indices().nth(n).map(|(i, _)| i).unwrap_or(s.len())
}

/// The last `max` chars of `text`, moved forward to start at a sentence
/// beginning if there is one, otherwise at a word beginning.
fn tail_at_boundary(text: &str, max: usize) -> &str {
    let total = text.chars().count();
    if total <= max {
        return text;
    }
    let start = byte_at_char(text, total - max);
    let window = &text[start..];
    if let Some(&e) = sentence_ends(window).first() {
        if e < window.len() {
            return window[e..].trim_start();
        }
    }
    match window.find(char::is_whitespace) {
        Some(i) => window[i..].trim_start(),
        None => window,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(max: usize, overlap: usize) -> ChunkOptions {
        ChunkOptions {
            max_chars: max,
            overlap_chars: overlap,
        }
    }

    #[test]
    fn headings_start_new_passages_and_build_a_path() {
        let blocks = vec![
            Block::heading(1, "Lease", Some(1)),
            Block::text("Intro paragraph.", Some(3), Some(3)),
            Block::heading(2, "Termination", Some(5)),
            Block::text("Two months notice.", Some(7), Some(7)),
            Block::heading(2, "Deposit", Some(9)),
            Block::text("One month rent.", Some(11), Some(11)),
            Block::heading(1, "Annex", Some(13)),
            Block::text("Inventory.", Some(15), Some(15)),
        ];
        let p = chunk(&blocks, opts(1000, 100));
        let got: Vec<(&str, &str)> = p
            .iter()
            .map(|p| (p.heading.as_deref().unwrap(), p.text.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("Lease", "Intro paragraph."),
                ("Lease > Termination", "Two months notice."),
                ("Lease > Deposit", "One month rent."),
                ("Annex", "Inventory."),
            ]
        );
        assert_eq!(p[1].line_start, Some(7));
    }

    #[test]
    fn paragraphs_are_packed_up_to_the_limit_with_overlap() {
        let para = |i: u32| {
            Block::text(
                format!("Paragraph {i} has some words in it. It ends here."),
                Some(i),
                Some(i),
            )
        };
        let blocks: Vec<Block> = (1..=10).map(para).collect();
        let p = chunk(&blocks, opts(200, 60));
        assert!(p.len() > 2);
        for passage in &p {
            assert!(passage.text.chars().count() <= 200, "{}", passage.text);
        }
        // Every paragraph appears in some passage, in order.
        for i in 1..=10 {
            assert!(p
                .iter()
                .any(|x| x.text.contains(&format!("Paragraph {i} "))));
        }
        // The second passage starts with the last paragraph of the first.
        let last_of_first = p[0].text.rsplit("\n\n").next().unwrap();
        assert!(p[1].text.starts_with(last_of_first), "{:?}", p);
        assert_eq!(p[0].line_start, Some(1));
    }

    #[test]
    fn long_paragraph_is_cut_at_sentence_ends() {
        let sentence = "This sentence is exactly fifty characters long ok. ";
        let text = sentence.repeat(10);
        let p = chunk(&[Block::text(text.trim(), Some(1), Some(1))], opts(120, 0));
        assert!(p.len() >= 5);
        for passage in &p {
            assert!(passage.text.ends_with("ok."), "{:?}", passage.text);
            assert!(passage.text.chars().count() <= 120);
        }
    }

    #[test]
    fn text_without_spaces_is_still_cut() {
        let text = "x".repeat(450);
        let p = chunk(&[Block::text(text, None, None)], opts(100, 20));
        assert!(p.iter().all(|x| x.text.chars().count() <= 100));
        let total: usize = p.iter().map(|x| x.text.len()).sum();
        assert!(total >= 450);
    }

    #[test]
    fn multibyte_text_is_cut_on_char_boundaries() {
        let text = "Şirketin çalışanları ğüşıöç İçerik. ".repeat(40);
        let p = chunk(&[Block::text(text, None, None)], opts(150, 40));
        assert!(p.len() > 3);
        assert!(p.iter().all(|x| x.text.chars().count() <= 150));
    }

    #[test]
    fn overlap_tail_starts_at_a_sentence() {
        let t = "First sentence here. Second sentence is longer. Third one.";
        assert_eq!(tail_at_boundary(t, 30), "Third one.");
        assert_eq!(tail_at_boundary("short", 30), "short");
    }

    #[test]
    fn empty_sections_produce_no_passages() {
        let blocks = vec![
            Block::heading(1, "A", None),
            Block::heading(1, "B", None),
            Block::text("   ", None, None),
        ];
        assert!(chunk(&blocks, ChunkOptions::default()).is_empty());
    }

    #[test]
    fn pages_are_tracked() {
        let mut a = Block::text("Page one text.", None, None);
        a.page = Some(1);
        let mut b = Block::text("Page two text.", None, None);
        b.page = Some(2);
        let p = chunk(&[a, b], ChunkOptions::default());
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].page_start, p[0].page_end), (Some(1), Some(2)));
    }
}
