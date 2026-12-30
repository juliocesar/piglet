//! Matches bookmarks whose words are within a few edits of the query's.

use crate::model::{Bookmark, Hit, MARK_END, MARK_START};
use crate::text::{allowed_distance, edit_distance, fold, folded_words, word_spans};
use std::cmp::Reverse;

struct QueryWord {
    chars: Vec<char>,
    allowed: usize,
}

impl QueryWord {
    fn new(text: &str) -> QueryWord {
        let chars: Vec<char> = text.chars().collect();
        let allowed = allowed_distance(chars.len());
        QueryWord { chars, allowed }
    }

    /// Edits needed to reach a folded word, when few enough.
    fn distance(&self, word: &[char]) -> Option<usize> {
        if word.len().abs_diff(self.chars.len()) > self.allowed {
            return None;
        }
        Some(edit_distance(&self.chars, word)).filter(|distance| *distance <= self.allowed)
    }

    /// Like `distance`, but words too short to allow edits match inside longer ones.
    fn score(&self, word: &[char]) -> Option<usize> {
        if self.allowed == 0 {
            return word
                .windows(self.chars.len())
                .any(|part| part == self.chars)
                .then_some(0);
        }
        self.distance(word)
    }
}

/// Folds a word into `buffer`, which is reused because a search goes through every word in the index.
fn fold_into(word: &str, buffer: &mut Vec<char>) {
    buffer.clear();
    if word.is_ascii() {
        buffer.extend(word.bytes().map(|byte| char::from(byte.to_ascii_lowercase())));
    } else {
        buffer.extend(fold(word).chars());
    }
}

/// The bookmarks that match every query word with the fewest edits, best first and newest first among equals.
pub fn find(bookmarks: &[Bookmark], terms: &[&str], limit: usize) -> Vec<Hit> {
    let words: Vec<QueryWord> = terms
        .iter()
        .flat_map(|term| folded_words(term))
        .map(|word| QueryWord::new(&word))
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
    let mut best: Vec<Option<usize>> = vec![None; words.len()];
    // A path ends with the bookmark's own name, which would only be scanned twice.
    let folder = bookmark.path.strip_suffix(&bookmark.name).unwrap_or(&bookmark.path);
    let texts = [Some(bookmark.name.as_str()), bookmark.url.as_deref(), Some(folder)];
    for text in texts.into_iter().flatten() {
        for span in word_spans(text) {
            fold_into(&text[span], buffer);
            for (word, best) in words.iter().zip(&mut best) {
                if let Some(score) = word.score(buffer) {
                    *best = Some(best.map_or(score, |best| best.min(score)));
                }
            }
        }
    }
    best.into_iter().sum()
}

fn mark(text: &str, words: &[QueryWord], buffer: &mut Vec<char>) -> String {
    let mut marked = String::with_capacity(text.len() + 8);
    let mut done = 0;
    for span in word_spans(text) {
        fold_into(&text[span.clone()], buffer);
        if words.iter().any(|word| word.distance(buffer).is_some()) {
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
