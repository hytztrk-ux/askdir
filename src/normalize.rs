//! Text folding and query building shared by indexing, search and snippets.
//!
//! Both the indexed text and the query go through [`fold`], so matching is
//! case-insensitive and ignores diacritics. Turkish needs special care:
//! `I`, `İ`, `ı` and `i` all fold to `i`, so "İSTANBUL", "istanbul" and
//! "Istanbul" match each other, and a query typed without Turkish letters
//! ("sozlesme") finds "Sözleşme".

/// Appends the folded form of `c` to `out`. Combining marks are dropped,
/// letters are lowercased and stripped of diacritics.
pub fn fold_char_into(c: char, out: &mut String) {
    if is_combining_mark(c) {
        return;
    }
    match c {
        'I' | 'İ' | 'ı' | 'i' => {
            out.push('i');
            return;
        }
        'ß' => {
            out.push_str("ss");
            return;
        }
        'æ' | 'Æ' => {
            out.push_str("ae");
            return;
        }
        'œ' | 'Œ' => {
            out.push_str("oe");
            return;
        }
        _ => {}
    }
    if c.is_ascii() {
        out.push(c.to_ascii_lowercase());
        return;
    }
    for lower in c.to_lowercase() {
        if is_combining_mark(lower) {
            continue;
        }
        out.push(strip_diacritic(lower));
    }
}

/// Folds a whole string; see [`fold_char_into`].
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        fold_char_into(c, &mut out);
    }
    out
}

fn is_combining_mark(c: char) -> bool {
    matches!(c, '\u{0300}'..='\u{036F}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20FF}' | '\u{FE20}'..='\u{FE2F}')
}

fn strip_diacritic(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' | 'đ' | 'ð' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => 's',
        'ţ' | 'ť' | 'ŧ' | 'ț' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        other => other,
    }
}

/// Whether `c` belongs to a word. Matches the separator rules of SQLite's
/// `unicode61` tokenizer closely enough for highlighting.
pub fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || is_combining_mark(c)
}

/// A word in some original text: byte range plus its folded form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub start: usize,
    pub end: usize,
    pub folded: String,
}

/// Splits `text` into words, remembering where each one is in the original.
pub fn tokens(text: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let mut folded = String::new();
    for (i, c) in text.char_indices() {
        if is_word_char(c) {
            if start.is_none() {
                start = Some(i);
            }
            fold_char_into(c, &mut folded);
        } else if let Some(s) = start.take() {
            if !folded.is_empty() {
                out.push(Token {
                    start: s,
                    end: i,
                    folded: std::mem::take(&mut folded),
                });
            }
            folded.clear();
        }
    }
    if let Some(s) = start {
        if !folded.is_empty() {
            out.push(Token {
                start: s,
                end: text.len(),
                folded,
            });
        }
    }
    out
}

/// Terms shorter than this are matched exactly, longer ones also as a prefix
/// ("sözleşme" finds "sözleşmesi", "contract" finds "contracts").
pub const PREFIX_MIN_CHARS: usize = 4;

/// Folded words that carry little meaning in a question, in English and
/// Turkish. Stored already folded.
const STOPWORDS: &[&str] = &[
    // English
    "a", "about", "after", "all", "also", "am", "an", "and", "any", "are", "as", "at", "be", "been",
    "before", "being", "but", "by", "can", "could", "did", "do", "does", "for", "from", "had",
    "has", "have", "he", "her", "his", "how", "i", "if", "in", "into", "is", "it", "its", "just",
    "me", "my", "no", "not", "of", "on", "or", "our", "she", "should", "so", "some", "such",
    "than", "that", "the", "their", "them", "then", "there", "these", "they", "this", "those",
    "to", "up", "was", "we", "were", "what", "when", "where", "which", "who", "whom", "why",
    "will", "with", "would", "you", "your", "tell", "please", "s",
    // Turkish (folded: "için" -> "icin", "değil" -> "degil")
    "acaba", "ama", "ben", "bir", "biz", "bu", "da", "daha", "de", "degil", "en", "gibi", "hangi",
    "hem", "her", "icin", "ile", "ise", "kadar", "ki", "kim", "mi", "mu", "nasil", "ne", "neden",
    "nedir", "nerede", "nicin", "o", "olan", "olarak", "sen", "siz", "su", "ve", "veya", "ya",
    "yani", "midir", "musun", "misin", "var", "yok", "zaman",
];

pub fn is_stopword(folded: &str) -> bool {
    STOPWORDS.contains(&folded)
}

/// Turns a free-text query into the folded terms used for matching.
/// Stopwords are dropped unless nothing else is left. Duplicates are removed
/// while keeping the original order.
pub fn query_terms(query: &str) -> Vec<String> {
    let all: Vec<String> = tokens(query).into_iter().map(|t| t.folded).collect();
    let mut kept: Vec<String> = all.iter().filter(|t| !is_stopword(t)).cloned().collect();
    if kept.is_empty() {
        kept = all;
    }
    let mut seen = std::collections::HashSet::new();
    kept.retain(|t| seen.insert(t.clone()));
    kept
}

/// Builds an FTS5 MATCH expression from folded terms: any term may match
/// (OR), and BM25 ranks passages that match more and rarer terms higher.
/// Terms consist only of word characters, so quoting them is safe.
pub fn fts_query(terms: &[String]) -> Option<String> {
    if terms.is_empty() {
        return None;
    }
    let parts: Vec<String> = terms
        .iter()
        .map(|t| {
            if t.chars().count() >= PREFIX_MIN_CHARS {
                format!("\"{t}\"*")
            } else {
                format!("\"{t}\"")
            }
        })
        .collect();
    Some(parts.join(" OR "))
}

/// Whether a folded word from a document matches a folded query term, using
/// the same exact/prefix rule as [`fts_query`].
pub fn term_matches(word: &str, term: &str) -> bool {
    if term.chars().count() >= PREFIX_MIN_CHARS {
        word.starts_with(term)
    } else {
        word == term
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turkish_dotted_and_dotless_i_fold_together() {
        assert_eq!(fold("İSTANBUL"), "istanbul");
        assert_eq!(fold("Istanbul"), "istanbul");
        assert_eq!(fold("ılık IŞIK"), "ilik isik");
        assert_eq!(fold("KİRA SÖZLEŞMESİ"), "kira sozlesmesi");
        assert_eq!(fold("Çağrı Ünlü Göğüş"), "cagri unlu gogus");
    }

    #[test]
    fn decomposed_input_folds_like_precomposed() {
        // "i" + combining dot above, as produced by some lowercasing of "İ".
        assert_eq!(fold("i\u{0307}stanbul"), "istanbul");
        // "s" + combining cedilla.
        assert_eq!(fold("s\u{0327}irket"), "sirket");
    }

    #[test]
    fn other_latin_diacritics_are_removed() {
        assert_eq!(fold("Crème Brûlée"), "creme brulee");
        assert_eq!(fold("Straße Æble"), "strasse aeble");
    }

    #[test]
    fn tokens_keep_original_offsets() {
        let text = "Kira'nın süresi: 12 ay.";
        let toks = tokens(text);
        let words: Vec<&str> = toks.iter().map(|t| &text[t.start..t.end]).collect();
        assert_eq!(words, ["Kira", "nın", "süresi", "12", "ay"]);
        assert_eq!(toks[2].folded, "suresi");
    }

    #[test]
    fn query_terms_drop_stopwords_but_not_everything() {
        assert_eq!(
            query_terms("What is the notice period?"),
            ["notice", "period"]
        );
        assert_eq!(
            query_terms("Kira sözleşmesi ne zaman biter?"),
            ["kira", "sozlesmesi", "biter"]
        );
        assert_eq!(query_terms("the of"), ["the", "of"]);
        assert_eq!(query_terms("rent RENT Rent"), ["rent"]);
    }

    #[test]
    fn fts_query_uses_prefix_for_longer_terms() {
        let q = fts_query(&["kira".into(), "ay".into()]).unwrap();
        assert_eq!(q, "\"kira\"* OR \"ay\"");
        assert!(fts_query(&[]).is_none());
        assert!(term_matches("sozlesmesi", "sozlesme"));
        assert!(!term_matches("ayna", "ay"));
        assert!(term_matches("ay", "ay"));
    }
}
