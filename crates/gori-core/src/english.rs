const ENGLISH: &str = include_str!("../data/english.txt");
const AFTER_ENGLISH: &str = include_str!("../data/after_english.txt");
const DOUBLED: &str = include_str!("../data/doubled.txt");
const ENGLISH_AT_SENTENCE_START: [&str; 3] = ["there", "these", "this"];

/// Reports whether a lowercase word should stay English instead of converting to Vietnamese,
/// using the previous word and `is_after_english` for words that could be either language.
pub fn is_english(word: &str, previous_word: &str, is_after_english: bool) -> bool {
    if ENGLISH.lines().any(|line| line == word) {
        return true;
    }
    let Some(previous_words) = words_before(word) else {
        return false;
    };
    if previous_word.is_empty() && ENGLISH_AT_SENTENCE_START.contains(&word) {
        return true;
    }
    if previous_words.is_empty() {
        return is_after_english;
    }
    previous_words.contains(&previous_word)
}

fn words_before(word: &str) -> Option<Vec<&'static str>> {
    AFTER_ENGLISH.lines().find_map(|line| {
        let mut words = line.split(' ');
        (words.next() == Some(word)).then(|| words.collect())
    })
}

pub fn starts_english(prefix: &str) -> bool {
    ENGLISH.lines().any(|line| line.starts_with(prefix))
}

/// Reports whether a lowercase word appears on either English list, including words that depend
/// on surrounding English context.
pub fn is_listed(word: &str) -> bool {
    ENGLISH.lines().any(|line| line == word) || words_before(word).is_some()
}

pub fn starts_listed(prefix: &str) -> bool {
    starts_english(prefix) || AFTER_ENGLISH.lines().any(|line| line.starts_with(prefix))
}

/// Reports whether a lowercase word or prefix matches an English word with a doubled tone key,
/// so both letters stay instead of cancelling a tone.
pub fn has_doubled_letter(prefix: &str) -> bool {
    DOUBLED
        .lines()
        .any(|line| line.starts_with(prefix) || prefix.starts_with(line))
}

#[cfg(test)]
mod tests {
    use super::{AFTER_ENGLISH, DOUBLED, ENGLISH};
    use crate::{is_collapse_wanted, telex, text_at_separator};

    fn after_english_words() -> Vec<&'static str> {
        let first_word = |line: &'static str| line.split(' ').next().unwrap();
        AFTER_ENGLISH.lines().map(first_word).collect()
    }

    fn assert_sorted_lower_case(words: &[&str]) {
        for pair in words.windows(2) {
            assert!(pair[0] < pair[1], "{pair:?} is out of order");
        }
        for word in words {
            let is_lower_case = word.chars().all(|c| c.is_ascii_lowercase());
            assert!(is_lower_case && !word.is_empty(), "{word:?}");
        }
    }

    #[test]
    fn lists_are_sorted_lower_case_and_disjoint() {
        let english_words: Vec<&str> = ENGLISH.lines().collect();
        let after_english_words = after_english_words();
        assert_sorted_lower_case(&english_words);
        assert_sorted_lower_case(&after_english_words);
        for word in after_english_words {
            assert!(!english_words.contains(&word), "{word} is in both lists");
            assert_sorted_lower_case(&super::words_before(word).unwrap());
        }
    }

    #[test]
    fn listed_words_change_without_the_lists() {
        for word in ENGLISH.lines().chain(after_english_words()) {
            let is_changed = (1..=word.len()).any(|end| {
                let Some(rendering) = telex::render(&word[..end]) else {
                    return false;
                };
                let is_ended = end == word.len();
                match rendering.keys_after_cancel {
                    None | Some(0) => is_ended && text_at_separator(word) != word,
                    Some(_) => is_collapse_wanted(&rendering.text),
                }
            });
            assert!(is_changed, "{word} needs no list");
        }
    }

    #[test]
    fn doubled_words_are_sorted_and_cancel_a_tone() {
        let words: Vec<&str> = DOUBLED.lines().collect();
        assert_sorted_lower_case(&words);
        for word in words {
            let is_used = (1..=word.len()).any(|end| {
                telex::render(&word[..end]).is_some_and(|rendering| {
                    let is_tone_key = word[..end].ends_with(['s', 'f', 'r', 'x', 'j']);
                    rendering.keys_after_cancel == Some(0)
                        && is_tone_key
                        && rendering.text.is_ascii()
                })
            });
            assert!(is_used, "{word} needs no list");
        }
    }
}
