mod english;
mod syllable;
mod telex;

use telex::Rendering;

const MAX_TRACKED_KEYS: usize = 16;
const MAX_REMOVED_KEYS: usize = 5;
const UNITS: [&str; 4] = ["w", "kw", "mw", "vw"];
const ENGLISH_CONTEXT_WORDS: [&str; 7] = ["the", "my", "me", "he", "on", "go", "then"];

/// A text change to apply before the cursor. Delete `backspaces` characters, then insert
/// `insert`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub backspaces: usize,
    pub insert: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Form {
    #[default]
    Automatic,
    Vietnamese,
    English,
    Typed,
    Untracked,
}

#[derive(Debug, Default)]
struct Word {
    raw: String,
    shown: String,
    form: Form,
    follows_digit: bool,
}

#[derive(Debug)]
struct FinishedWord {
    word: Word,
    separator: char,
    context_before: Context,
}

#[derive(Debug, Clone, Default)]
struct Context {
    previous_word: String,
    is_after_english: bool,
}

/// Turns typed keys into incremental text edits for mixed Vietnamese Telex and English typing.
/// Tracks the current word, the just finished word, and recent word context across keystrokes.
#[derive(Debug, Default)]
pub struct Engine {
    word: Word,
    finished_word: Option<FinishedWord>,
    last_separator: Option<char>,
    context: Context,
}

impl Engine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Handles a typed ASCII letter and returns an edit when the displayed word should change.
    /// Apply a returned edit in place of the key, or let the key through unchanged on `None`.
    pub fn letter(&mut self, key: char) -> Option<Edit> {
        self.finished_word = None;
        if let Some(separator) = self.last_separator.take() {
            self.word.follows_digit = separator.is_ascii_digit();
        }
        self.word.raw.push(key);
        let appended = format!("{}{key}", self.word.shown);
        let text = match self.word.form {
            Form::Automatic => text_while_typing(&self.word.raw),
            Form::Vietnamese => telex::render_unchecked(&self.word.raw),
            Form::English | Form::Typed | Form::Untracked => appended.clone(),
        };
        if self.word.raw.len() > MAX_TRACKED_KEYS {
            self.word.form = Form::Untracked;
        }
        let old_text = std::mem::replace(&mut self.word.shown, text);
        if self.word.shown == appended {
            return None;
        }
        Some(edit_between(&old_text, &self.word.shown))
    }

    /// Handles a word-ending key such as a space, digit, punctuation, newline, or tab. Apply any
    /// returned edit first, then let the separator through.
    pub fn separator(&mut self, separator: char) -> Option<Edit> {
        self.finished_word = None;
        let mut word = std::mem::take(&mut self.word);
        let old_text = word.shown.clone();
        if word.form == Form::Automatic {
            word.finish(&self.context);
        }
        let next_context = self.context.after(&word.shown);
        let context_before = std::mem::replace(&mut self.context, next_context);
        let edit = (word.shown != old_text).then(|| edit_between(&old_text, &word.shown));

        let is_sentence_end = matches!(self.last_separator, Some('.' | '!' | '?'));
        self.last_separator = Some(separator);
        let is_new_line = matches!(separator, '\n' | '\t');
        if is_new_line || (word.shown.is_empty() && is_sentence_end) {
            self.context = Context::default();
        }
        let can_continue = !word.shown.is_empty() && !is_new_line;
        if can_continue {
            self.finished_word = Some(FinishedWord {
                word,
                separator,
                context_before,
            });
        }
        edit
    }

    /// Records a backspace so the engine stays in sync with the text before the cursor. This
    /// method returns no edit because the backspace key goes through unchanged.
    pub fn backspace(&mut self) {
        self.last_separator = None;
        if let Some(finished) = self.finished_word.take() {
            self.word = finished.word;
            self.context = finished.context_before;
            return;
        }
        let word = &mut self.word;
        word.drop_doubled_key();
        let was_shown_as_typed = word.shown == word.raw;
        word.shown.pop();
        if word.shown.is_empty() {
            *word = Word {
                follows_digit: word.follows_digit,
                ..Word::default()
            };
            return;
        }
        if word.form == Form::English {
            word.form = Form::Automatic;
        }
        if was_shown_as_typed {
            word.raw.pop();
            if word.form == Form::Untracked && word.raw.len() <= MAX_TRACKED_KEYS {
                word.form = Form::Automatic;
            }
            return;
        }
        if word.form == Form::Untracked {
            return;
        }
        match keys_left_for(word) {
            Some(raw) => word.raw = raw,
            None => word.form = Form::Untracked,
        }
    }

    /// Clears the current word and recent context. Call this whenever the cursor may have moved,
    /// such as on a click, arrow key, shortcut, or app switch.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Swaps the current or just finished word between Vietnamese and the typed keys. Returns an
    /// edit when the word switches form, or `None` when nothing changes.
    pub fn swap_last_word(&mut self) -> Option<Edit> {
        let Some(finished) = &mut self.finished_word else {
            return self.word.swap();
        };
        let mut edit = finished.word.swap()?;
        edit.backspaces += 1;
        edit.insert.push(finished.separator);
        self.context = finished.context_before.after(&finished.word.shown);
        Some(edit)
    }
}

impl Context {
    fn after(&self, text: &str) -> Self {
        if text.is_empty() {
            return self.clone();
        }
        let word = text.to_lowercase();
        let is_neutral =
            syllable::is_plain_vietnamese(&word) && !ENGLISH_CONTEXT_WORDS.contains(&word.as_str());
        let is_after_english = word.is_ascii() && (self.is_after_english || !is_neutral);
        Self {
            previous_word: word,
            is_after_english,
        }
    }
}

impl Word {
    fn finish(&mut self, context: &Context) {
        let word = self.raw.to_ascii_lowercase();
        if english::is_english(&word, &context.previous_word, context.is_after_english) {
            self.shown = self.raw.clone();
            self.form = Form::English;
            return;
        }
        let is_date_part = word == "dd" && !self.follows_digit;
        let is_unit = self.follows_digit && UNITS.contains(&word.as_str());
        self.shown = if is_date_part || is_unit {
            self.raw.clone()
        } else {
            text_at_separator(&self.raw)
        };
    }

    fn drop_doubled_key(&mut self) {
        let is_last_key_hidden =
            self.raw.len() == self.shown.len() + 1 && self.raw.starts_with(&self.shown);
        if self.form != Form::Automatic || !is_last_key_hidden {
            return;
        }
        let is_doubled = telex::render(&self.raw)
            .is_some_and(|rendering| is_english_doubled(&self.raw, &rendering));
        if is_doubled {
            self.raw.pop();
        }
    }

    fn swap(&mut self) -> Option<Edit> {
        if self.form == Form::Untracked {
            return None;
        }
        self.drop_doubled_key();
        let vietnamese = telex::render_unchecked(&self.raw);
        if vietnamese == self.raw {
            return None;
        }
        let (text, form) = if self.shown == self.raw {
            (vietnamese, Form::Vietnamese)
        } else {
            (self.raw.clone(), Form::Typed)
        };
        let old_text = std::mem::replace(&mut self.shown, text);
        self.form = form;
        Some(edit_between(&old_text, &self.shown))
    }
}

fn text_while_typing(raw: &str) -> String {
    let Some(rendering) = telex::render(raw) else {
        return raw.to_string();
    };
    if is_english_doubled(raw, &rendering) {
        return raw[..raw.len() - 1].to_string();
    }
    let is_past_cancel = rendering.keys_after_cancel.is_some_and(|count| count > 0);
    if !is_past_cancel {
        return rendering.text;
    }
    let is_english = english::starts_english(&raw.to_ascii_lowercase());
    if is_english {
        return raw.to_string();
    }
    if is_collapse_wanted(&rendering.text) || is_tone_cancelled(raw, &rendering) {
        return rendering.text;
    }
    raw.to_string()
}

fn text_at_separator(raw: &str) -> String {
    let Some(rendering) = telex::render(raw) else {
        return raw.to_string();
    };
    if is_english_doubled(raw, &rendering) {
        return raw[..raw.len() - 1].to_string();
    }
    let is_word = match rendering.keys_after_cancel {
        Some(0) if raw.ends_with(['w', 'W', 'x', 'X', 'j', 'J']) => true,
        Some(_) => is_collapsed_word(&rendering.text) || is_tone_cancelled(raw, &rendering),
        None => rendering.is_complete,
    };
    if is_word {
        rendering.text
    } else {
        raw.to_string()
    }
}

fn is_english_doubled(raw: &str, rendering: &Rendering) -> bool {
    let is_just_cancelled = rendering.keys_after_cancel == Some(0);
    if !is_just_cancelled || rendering.text.is_ascii() {
        return false;
    }
    let word = raw[..raw.len() - 1].to_ascii_lowercase();
    // `wss` is a name of its own, not `ws` with a doubled key.
    word != "ws" && english::is_listed(&word)
}

fn is_tone_cancelled(raw: &str, rendering: &Rendering) -> bool {
    // Option+Z cannot bring back the typed keys of a longer word.
    if raw.len() > MAX_TRACKED_KEYS {
        return false;
    }
    let Some(later_key_count) = rendering.keys_after_cancel else {
        return false;
    };
    let (keys, later_keys) = raw.as_bytes().split_at(raw.len() - later_key_count);
    let [.., first, second] = *keys else {
        return false;
    };
    let is_pressed_again = later_keys
        .first()
        .is_some_and(|key| key.eq_ignore_ascii_case(&second));
    let is_double_letter_wanted =
        !is_pressed_again && english::has_doubled_letter(&raw.to_ascii_lowercase());
    let is_new_camel_case_word = first.is_ascii_lowercase() && second.is_ascii_uppercase();
    syllable::is_tone_key(char::from(second.to_ascii_lowercase()))
        && rendering.text.is_ascii()
        && !is_new_camel_case_word
        && !is_double_letter_wanted
}

fn is_collapse_wanted(collapsed: &str) -> bool {
    let word = collapsed.to_lowercase();
    let (letters, tone) = syllable::split_tone(&word);
    english::starts_listed(&word) || syllable::can_grow(&letters, tone)
}

fn is_collapsed_word(collapsed: &str) -> bool {
    let word = collapsed.to_lowercase();
    let (letters, tone) = syllable::split_tone(&word);
    english::is_listed(&word) || syllable::is_complete(&letters, tone)
}

fn keys_left_for(word: &Word) -> Option<String> {
    let render = match word.form {
        Form::Vietnamese => telex::render_unchecked,
        _ => text_while_typing,
    };
    let target = comparable(&word.shown);
    let is_match = |raw: &str| comparable(&render(raw)) == target;
    (1..=MAX_REMOVED_KEYS)
        .find_map(|count| remove_keys(&word.raw, word.raw.len(), count, &is_match))
}

fn remove_keys(
    raw: &str,
    end: usize,
    count: usize,
    is_match: &impl Fn(&str) -> bool,
) -> Option<String> {
    if count == 0 {
        return is_match(raw).then(|| raw.to_string());
    }
    (0..end).rev().find_map(|index| {
        let mut shorter = raw.to_string();
        shorter.remove(index);
        remove_keys(&shorter, index, count - 1, is_match)
    })
}

/// Deleting a final letter leaves the tone and horns where the longer word had them, as when
/// "toàn" becomes "toà" or "người" becomes "ngườ", so neither position counts in a comparison.
fn comparable(text: &str) -> (String, Option<char>) {
    let (letters, tone) = syllable::split_tone(&text.to_lowercase());
    (letters.replace("ươ", "uơ"), tone)
}

fn edit_between(old_text: &str, new_text: &str) -> Edit {
    let kept_count = old_text
        .chars()
        .zip(new_text.chars())
        .take_while(|(a, b)| a == b)
        .count();
    Edit {
        backspaces: old_text.chars().count() - kept_count,
        insert: new_text.chars().skip(kept_count).collect(),
    }
}
