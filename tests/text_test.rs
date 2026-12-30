//! Folding, words and edit distance.

use piglet::text::{allowed_distance, edit_distance, fold, folded_words};

fn distance(a: &str, b: &str) -> usize {
    let chars = |text: &str| text.chars().collect::<Vec<_>>();
    edit_distance(&chars(a), &chars(b))
}

#[test]
fn folds_case_and_accents_in_either_unicode_form() {
    assert_eq!(fold("ELEIÇÃO"), "eleicao");
    assert_eq!(fold("eleic\u{327}a\u{303}o"), "eleicao");
}

#[test]
fn splits_on_anything_that_is_not_a_letter_or_digit() {
    assert_eq!(
        folded_words("Open-Source: a eleic\u{327}a\u{303}o_2024!"),
        ["open", "source", "a", "eleicao", "2024"]
    );
    assert!(folded_words(" -- ").is_empty());
}

#[test]
fn counts_edits_by_character() {
    for (a, b, expected) in [
        ("", "", 0),
        ("", "abc", 3),
        ("abc", "", 3),
        ("reakt", "react", 1),
        ("reakt", "real", 2),
        ("form", "from", 1),
        ("ca", "abc", 3),
        ("kitten", "sitting", 3),
        ("ação", "açao", 1),
    ] {
        assert_eq!(distance(a, b), expected, "{a} to {b}");
        assert_eq!(distance(b, a), expected, "{b} to {a}");
    }
}

#[test]
fn longer_words_allow_more_edits() {
    let allowed: Vec<usize> = [1, 2, 3, 4, 5, 8, 9, 30].map(allowed_distance).to_vec();
    assert_eq!(allowed, [0, 0, 1, 1, 2, 2, 3, 3]);
}
