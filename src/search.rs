//! Ranking: BM25 over the full-text index, optionally fused with vector
//! similarity, plus highlighted snippets.

use std::collections::HashMap;

use crate::llm::{cosine, Embedder, LlmError};
use crate::normalize::{fts_query, query_terms, term_matches, tokens};
use crate::store::{PassageRow, Store};

/// Constant of reciprocal rank fusion; 60 is the value from the original
/// paper and works without tuning.
pub const RRF_K: f64 = 60.0;
/// How many candidates each ranking contributes before fusion.
const CANDIDATES: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Keyword,
    Hybrid,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Keyword => "keyword",
            Mode::Hybrid => "hybrid",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub passage: PassageRow,
    /// Fused score (hybrid) or negated BM25 (keyword); higher is better.
    pub score: f64,
    /// 1-based rank in the keyword ranking, if it was there.
    pub keyword_rank: Option<usize>,
    /// 1-based rank in the vector ranking, if it was there.
    pub vector_rank: Option<usize>,
    pub similarity: Option<f32>,
}

#[derive(Debug)]
pub struct Outcome {
    pub hits: Vec<Hit>,
    pub mode: Mode,
    pub terms: Vec<String>,
    /// Set when embeddings are configured but the query could not be
    /// embedded; the search then fell back to keywords.
    pub vector_error: Option<LlmError>,
}

/// Fuses several rankings (lists of ids, best first) by reciprocal rank.
pub fn rrf(rankings: &[Vec<i64>], k: f64) -> Vec<(i64, f64)> {
    let mut scores: HashMap<i64, f64> = HashMap::new();
    for ranking in rankings {
        for (i, id) in ranking.iter().enumerate() {
            *scores.entry(*id).or_default() += 1.0 / (k + i as f64 + 1.0);
        }
    }
    let mut out: Vec<(i64, f64)> = scores.into_iter().collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    out
}

/// Searches the index. With an embedder, the query is embedded and the
/// result is hybrid; if that fails, it falls back to keywords and reports
/// why in `vector_error`.
pub fn search(
    store: &Store,
    query: &str,
    limit: usize,
    embedder: Option<&Embedder>,
    min_similarity: f32,
) -> Result<Outcome, String> {
    let terms = query_terms(query);
    let keyword: Vec<(i64, f64)> = match fts_query(&terms) {
        Some(q) => store.search_fts(&q, CANDIDATES.max(limit))?,
        None => Vec::new(),
    };

    let mut vector: Vec<(i64, f32)> = Vec::new();
    let mut vector_error = None;
    let mut mode = Mode::Keyword;
    if let Some(e) = embedder {
        match e.embed(&[query.to_string()]) {
            Ok(mut v) => {
                let q = v.pop().unwrap_or_default();
                store.for_each_embedding(e.model(), |id, vec| {
                    let s = cosine(&q, vec);
                    if s >= min_similarity {
                        vector.push((id, s));
                    }
                })?;
                vector.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
                vector.truncate(CANDIDATES.max(limit));
                mode = Mode::Hybrid;
            }
            Err(err) => vector_error = Some(err),
        }
    }

    let keyword_rank: HashMap<i64, usize> = keyword
        .iter()
        .enumerate()
        .map(|(i, (id, _))| (*id, i + 1))
        .collect();
    let vector_rank: HashMap<i64, (usize, f32)> = vector
        .iter()
        .enumerate()
        .map(|(i, (id, s))| (*id, (i + 1, *s)))
        .collect();

    let ranked: Vec<(i64, f64)> = match mode {
        Mode::Keyword => keyword.iter().map(|(id, bm25)| (*id, -bm25)).collect(),
        Mode::Hybrid => rrf(
            &[
                keyword.iter().map(|(id, _)| *id).collect(),
                vector.iter().map(|(id, _)| *id).collect(),
            ],
            RRF_K,
        ),
    };

    let mut hits = Vec::new();
    for (id, score) in ranked.into_iter().take(limit) {
        if let Some(passage) = store.passage(id)? {
            hits.push(Hit {
                passage,
                score,
                keyword_rank: keyword_rank.get(&id).copied(),
                vector_rank: vector_rank.get(&id).map(|(r, _)| *r),
                similarity: vector_rank.get(&id).map(|(_, s)| *s),
            });
        }
    }
    Ok(Outcome {
        hits,
        mode,
        terms,
        vector_error,
    })
}

/// A short excerpt of a passage around the matched terms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snippet {
    pub text: String,
    /// Byte ranges of matched words within `text`.
    pub marks: Vec<(usize, usize)>,
}

/// Picks the window of about `max_chars` with the most matches and marks
/// the matched words. Without matches it returns the start of the text.
pub fn snippet(text: &str, terms: &[String], max_chars: usize) -> Snippet {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let toks = tokens(&flat);
    let matches: Vec<(usize, usize)> = toks
        .iter()
        .filter(|t| terms.iter().any(|term| term_matches(&t.folded, term)))
        .map(|t| (t.start, t.end))
        .collect();

    // Work in byte offsets; max_chars is approximated as bytes of the
    // flattened text converted at char boundaries.
    let total_chars = flat.chars().count();
    if total_chars <= max_chars {
        return Snippet {
            text: flat,
            marks: matches,
        };
    }
    let char_to_byte: Vec<usize> = flat
        .char_indices()
        .map(|(i, _)| i)
        .chain(std::iter::once(flat.len()))
        .collect();
    let byte_to_char = |b: usize| char_to_byte.partition_point(|&x| x < b);

    let mut best_start_char = 0usize;
    if !matches.is_empty() {
        let mut best = 0usize;
        for &(s, _) in &matches {
            let sc = byte_to_char(s);
            let count = matches
                .iter()
                .filter(|&&(ms, me)| ms >= s && byte_to_char(me) <= sc + max_chars)
                .count();
            if count > best {
                best = count;
                best_start_char = sc;
            }
        }
        // Leave some context before the first match.
        best_start_char = best_start_char.saturating_sub(max_chars / 5);
    }
    let mut start_char = best_start_char.min(total_chars.saturating_sub(max_chars));
    let mut end_char = (start_char + max_chars).min(total_chars);
    // Snap to word boundaries.
    let chars: Vec<char> = flat.chars().collect();
    while start_char > 0 && start_char < total_chars && !chars[start_char - 1].is_whitespace() {
        start_char += 1;
        if start_char >= end_char {
            break;
        }
    }
    while end_char < total_chars && end_char > start_char && !chars[end_char].is_whitespace() {
        end_char -= 1;
    }
    let (sb, eb) = (char_to_byte[start_char], char_to_byte[end_char]);
    let body = flat[sb..eb].trim();
    let lead = flat[sb..eb].len() - flat[sb..eb].trim_start().len();
    let prefix = if start_char > 0 { "… " } else { "" };
    let suffix = if end_char < total_chars { " …" } else { "" };
    let shift = prefix.len();
    let body_start = sb + lead;
    let body_end = body_start + body.len();
    let marks = matches
        .into_iter()
        .filter(|&(s, e)| s >= body_start && e <= body_end)
        .map(|(s, e)| (s - body_start + shift, e - body_start + shift))
        .collect();
    Snippet {
        text: format!("{prefix}{body}{suffix}"),
        marks,
    }
}

/// Human-readable location of a passage: lines, paragraphs, rows or pages.
pub fn location(p: &PassageRow) -> String {
    let range = |a: Option<u32>, b: Option<u32>| match (a, b) {
        (Some(a), Some(b)) if b > a => format!("{a}-{b}"),
        (Some(a), _) => a.to_string(),
        _ => String::new(),
    };
    match p.kind.as_str() {
        "pdf" => match (p.page_start, p.page_end) {
            (Some(_), _) => format!("p. {}", range(p.page_start, p.page_end)),
            _ => String::new(),
        },
        "docx" => match p.line_start {
            Some(_) => format!("¶ {}", range(p.line_start, p.line_end)),
            None => String::new(),
        },
        _ => match p.line_start {
            Some(_) => format!("L{}", range(p.line_start, p.line_end)),
            None => String::new(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rrf_rewards_agreement() {
        let fused = rrf(&[vec![1, 2, 3], vec![3, 4, 1]], 60.0);
        let ids: Vec<i64> = fused.iter().map(|(id, _)| *id).collect();
        // 1 is ranked 1st and 3rd, 3 is ranked 3rd and 1st: tie, broken by id.
        assert_eq!(ids, [1, 3, 2, 4]);
        assert!((fused[0].1 - (1.0 / 61.0 + 1.0 / 63.0)).abs() < 1e-12);
    }

    #[test]
    fn rrf_single_list_keeps_order() {
        let fused = rrf(&[vec![9, 7, 8]], 60.0);
        assert_eq!(fused.iter().map(|x| x.0).collect::<Vec<_>>(), [9, 7, 8]);
    }

    #[test]
    fn snippet_marks_matches_in_original_text() {
        let s = snippet(
            "Kiracı, SÖZLEŞMESİNİ iki ay önceden bildirerek feshedebilir.",
            &["sozlesme".into(), "iki".into()],
            200,
        );
        let marked: Vec<&str> = s.marks.iter().map(|&(a, b)| &s.text[a..b]).collect();
        assert_eq!(marked, ["SÖZLEŞMESİNİ", "iki"]);
    }

    #[test]
    fn snippet_windows_around_the_densest_match() {
        let filler = "lorem ipsum dolor sit amet ".repeat(30);
        let text = format!("{filler} the deposit is returned within thirty days {filler}");
        let s = snippet(&text, &["deposit".into(), "returned".into()], 120);
        assert!(
            s.text.starts_with("… ") && s.text.ends_with(" …"),
            "{}",
            s.text
        );
        assert!(s.text.chars().count() <= 126);
        let marked: Vec<&str> = s.marks.iter().map(|&(a, b)| &s.text[a..b]).collect();
        assert_eq!(marked, ["deposit", "returned"]);
    }

    #[test]
    fn snippet_without_matches_shows_the_start() {
        let text = "word ".repeat(100);
        let s = snippet(&text, &["absent".into()], 50);
        assert!(!s.text.starts_with('…'));
        assert!(s.marks.is_empty());
    }
}
