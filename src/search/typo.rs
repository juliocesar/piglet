//! Matches bookmarks whose words are within a few edits of the query's.

use crate::model::{Bookmark, Hit, MARK_END, MARK_START};
use crate::text::{allowed_distance, edit_distance, fold, folded_words, word_spans};
use std::cmp::Reverse;

struct QueryWord {
    text: String,
    chars: Vec<char>,
    allowed: usize,
}

impl QueryWord {
    fn new(text: String) -> QueryWord {
        let chars: Vec<char> = text.chars().collect();
        let allowed = allowed_distance(chars.len());
        QueryWord { text, chars, allowed }
    }

    /// Edits needed to reach `word`, when few enough. `buffer` is reused between calls to save allocations.
    fn distance(&self, word: &str, buffer: &mut Vec<char>) -> Option<usize> {
        buffer.clear();
        buffer.extend(word.chars());
        if buffer.len().abs_diff(self.chars.len()) > self.allowed {
            return None;
        }
        Some(edit_distance(&self.chars, buffer)).filter(|distance| *distance <= self.allowed)
    }
}

/// The bookmarks that match every query word with the fewest edits, best first and newest first among equals.
pub fn find(bookmarks: &[Bookmark], terms: &[&str], limit: usize) -> Vec<Hit> {
    let words: Vec<QueryWord> = terms
        .iter()
        .flat_map(|term| folded_words(term))
        .map(QueryWord::new)
        .collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut buffer = Vec::new();
    let mut scored: Vec<(usize, &Bookmark)> = bookmarks
        .iter()
        .filter_map(|bookmark| Some((score(bookmark, &words, &mut buffer)?, bookmark)))
        .collect();
    scored.sort_by_key(|(score, b)| (*score, Reverse(b.date_added.as_str()), b.guid.as_str()));
    scored.truncate(limit);
    scored
        .into_iter()
        .map(|(_, b)| Hit {
            guid: b.guid.clone(),
            name: b.name.clone(),
            path: b.path.clone(),
            date_added: b.date_added.clone(),
            name_marked: mark(&b.name, &words, &mut buffer),
            url_marked: b.url.as_deref().map(|url| mark(url, &words, &mut buffer)),
        })
        .collect()
}

/// Total edits over all query words, or `None` when one of them matches nothing.
fn score(bookmark: &Bookmark, words: &[QueryWord], buffer: &mut Vec<char>) -> Option<usize> {
    let text = fold(&format!(
        "{} {} {}",
        bookmark.name,
        bookmark.url.as_deref().unwrap_or_default(),
        bookmark.path
    ));
    let candidates = word_spans(&text);
    let mut total = 0;
    for word in words {
        total += if word.allowed == 0 {
            // Too short to allow edits, so match it anywhere instead.
            text.contains(&word.text).then_some(0)?
        } else {
            candidates
                .iter()
                .filter_map(|span| word.distance(&text[span.clone()], buffer))
                .min()?
        };
    }
    Some(total)
}

fn mark(text: &str, words: &[QueryWord], buffer: &mut Vec<char>) -> String {
    let mut marked = String::with_capacity(text.len() + 8);
    let mut done = 0;
    for span in word_spans(text) {
        let folded = fold(&text[span.clone()]);
        if words.iter().any(|word| word.distance(&folded, buffer).is_some()) {
            marked.push_str(&text[done..span.start]);
            marked.push(MARK_START);
            marked.push_str(&text[span.clone()]);
            marked.push(MARK_END);
            done = span.end;
        }
    }
    marked.push_str(&text[done..]);
    marked
}
