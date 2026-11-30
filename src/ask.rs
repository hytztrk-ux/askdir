//! Building the prompt for a question, filtering the streamed answer and
//! reading the citations out of it.

use crate::llm::Message;
use crate::search::{location, Hit};

/// What the model is told to answer when the passages do not contain the
/// answer. askdir recognises it and prints a translated message instead.
pub const NOT_FOUND: &str = "NOT_IN_DOCUMENTS";

pub const SYSTEM_PROMPT: &str = "You answer questions about the user's own documents. \
You are given numbered passages taken from those documents.

Rules:
1. Answer only from the passages. Do not use outside knowledge, and do not guess.
2. After each statement, cite the passage numbers it comes from in square brackets, like [1] or [2][3].
3. If the passages do not contain the answer, reply with exactly NOT_IN_DOCUMENTS and nothing else.
4. If the passages answer only part of the question, answer that part and say what is missing.
5. Answer in the language of the question. Be concise.";

/// The label of one passage as the model and the user see it, e.g.
/// `contracts/lease.md, L12-20, Lease > Termination`.
pub fn source_label(hit: &Hit) -> String {
    let p = &hit.passage;
    let mut label = p.path.clone();
    let loc = location(p);
    if !loc.is_empty() {
        label.push_str(", ");
        label.push_str(&loc);
    }
    if let Some(h) = &p.heading {
        label.push_str(", ");
        label.push_str(h);
    }
    label
}

/// The user message: numbered passages followed by the question.
pub fn user_message(question: &str, hits: &[Hit]) -> String {
    let mut s = String::from("Passages:\n\n");
    for (i, hit) in hits.iter().enumerate() {
        s.push_str(&format!(
            "[{}] ({})\n{}\n\n",
            i + 1,
            source_label(hit),
            hit.passage.text.trim()
        ));
    }
    s.push_str("Question: ");
    s.push_str(question.trim());
    s
}

/// Messages for one question. `history` holds earlier questions and
/// answers of a chat session (without their passages, to save context).
pub fn messages(question: &str, hits: &[Hit], history: &[(String, String)]) -> Vec<Message> {
    let mut out = vec![Message::system(SYSTEM_PROMPT)];
    for (q, a) in history {
        out.push(Message::user(q.clone()));
        out.push(Message::assistant(a.clone()));
    }
    out.push(Message::user(user_message(question, hits)));
    out
}

/// Holds back the start of a streamed answer until it is clear whether it
/// is the "not in the documents" marker, then passes text through.
#[derive(Debug, Default)]
pub struct MarkerFilter {
    buf: String,
    state: FilterState,
}

#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
enum FilterState {
    #[default]
    Undecided,
    Answer,
    NotFound,
}

fn strip_decoration(s: &str) -> &str {
    s.trim_start()
        .trim_start_matches(['*', '"', '`', '\'', '_', ' '])
}

impl MarkerFilter {
    /// Feeds a piece of the answer; returns what may be printed now.
    pub fn push(&mut self, piece: &str) -> String {
        match self.state {
            FilterState::Answer => piece.to_string(),
            FilterState::NotFound => String::new(),
            FilterState::Undecided => {
                self.buf.push_str(piece);
                let head = strip_decoration(&self.buf);
                if head.starts_with(NOT_FOUND) {
                    self.state = FilterState::NotFound;
                    String::new()
                } else if head.is_empty() || NOT_FOUND.starts_with(head) {
                    String::new()
                } else {
                    self.state = FilterState::Answer;
                    std::mem::take(&mut self.buf)
                }
            }
        }
    }

    /// Ends the stream. Returns any held-back text and whether the answer
    /// was the marker.
    pub fn finish(&mut self) -> (String, bool) {
        match self.state {
            FilterState::NotFound => (String::new(), true),
            FilterState::Answer => (String::new(), false),
            FilterState::Undecided => {
                let rest = std::mem::take(&mut self.buf);
                let head =
                    strip_decoration(&rest).trim_end_matches(['*', '"', '`', '.', ' ', '\n']);
                if head == NOT_FOUND {
                    (String::new(), true)
                } else {
                    (rest, false)
                }
            }
        }
    }
}

/// Whether a complete answer is the marker (used when not streaming).
pub fn is_not_found(answer: &str) -> bool {
    let mut f = MarkerFilter::default();
    f.push(answer);
    f.finish().1 || strip_decoration(answer).starts_with(NOT_FOUND)
}

/// Passage numbers cited in an answer as `[1]`, `[2][3]`, `[1, 4]` or
/// `[1-3]`, sorted and without duplicates, limited to `1..=max`.
pub fn citations(answer: &str, max: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut rest = answer;
    while let Some(open) = rest.find('[') {
        rest = &rest[open + 1..];
        let Some(close) = rest.find(']') else { break };
        let inner = &rest[..close];
        if inner.len() <= 20
            && !inner.is_empty()
            && inner
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, ',' | ' ' | '-' | '–'))
        {
            for part in inner.split(',') {
                let part = part.trim();
                if let Some((a, b)) = part.split_once(['-', '–']) {
                    if let (Ok(a), Ok(b)) = (a.trim().parse::<usize>(), b.trim().parse::<usize>()) {
                        if a <= b && b - a < 20 {
                            out.extend(a..=b);
                        }
                    }
                } else if let Ok(n) = part.parse::<usize>() {
                    out.push(n);
                }
            }
        }
        rest = &rest[close..];
    }
    out.retain(|n| (1..=max).contains(n));
    out.sort_unstable();
    out.dedup();
    out
}

/// For a follow-up question in a chat, the previous question is added to
/// the retrieval query so that "and the deposit?" still finds the lease.
pub fn retrieval_query(question: &str, history: &[(String, String)]) -> String {
    match history.last() {
        Some((prev, _)) => format!("{question} {prev}"),
        None => question.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(pieces: &[&str]) -> (String, bool) {
        let mut f = MarkerFilter::default();
        let mut out = String::new();
        for p in pieces {
            out.push_str(&f.push(p));
        }
        let (rest, nf) = f.finish();
        out.push_str(&rest);
        (out, nf)
    }

    #[test]
    fn marker_is_recognised_across_pieces() {
        assert_eq!(run(&["NOT_", "IN_DOC", "UMENTS"]), (String::new(), true));
        assert_eq!(run(&["  **NOT_IN_DOCUMENTS**"]), (String::new(), true));
        assert_eq!(
            run(&["NOT_IN_DOCUMENTS. The passages only"]),
            (String::new(), true)
        );
        assert_eq!(run(&["NOT_IN"]), ("NOT_IN".to_string(), false));
    }

    #[test]
    fn normal_answers_pass_through_early() {
        let mut f = MarkerFilter::default();
        assert_eq!(f.push("N"), "");
        assert_eq!(
            f.push("otice is two months [1]."),
            "Notice is two months [1]."
        );
        assert_eq!(f.push(" More."), " More.");
        assert_eq!(f.finish(), (String::new(), false));
        assert_eq!(
            run(&["Kira ", "12 ay [2]."]),
            ("Kira 12 ay [2].".to_string(), false)
        );
    }

    #[test]
    fn citations_are_collected() {
        let a =
            "Two months [1]. Deposit [2][3], see also [1, 4] and [5-6]. Not [x] or [12] or [a1].";
        assert_eq!(citations(a, 6), [1, 2, 3, 4, 5, 6]);
        assert_eq!(citations("none", 3), Vec::<usize>::new());
        assert_eq!(citations("[2] [9]", 3), [2]);
    }

    #[test]
    fn prompt_rules_cover_grounding_and_refusal() {
        assert!(SYSTEM_PROMPT.contains("only from the passages"));
        assert!(SYSTEM_PROMPT.contains(NOT_FOUND));
        assert!(is_not_found("NOT_IN_DOCUMENTS"));
        assert!(!is_not_found("The rent is 100 [1]."));
    }
}
