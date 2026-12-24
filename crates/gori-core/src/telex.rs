use crate::syllable;

/// The result of interpreting raw typed keys as Vietnamese Telex. `is_complete` marks a
/// finished syllable or vowelless abbreviation, and `keys_after_cancel` counts keys typed
/// after a repeated modifier cancelled its effect.
pub struct Rendering {
    pub text: String,
    pub is_complete: bool,
    pub keys_after_cancel: Option<usize>,
}

/// Applies Telex rules to raw typed keys while checking Vietnamese spelling. Returns `None`
/// when the keys can no longer form a valid Vietnamese syllable.
pub fn render(raw: &str) -> Option<Rendering> {
    render_keys(raw, true)
}

/// Applies Telex rules to raw typed keys without enforcing Vietnamese spelling, always
/// returning the rendered text.
pub fn render_unchecked(raw: &str) -> String {
    render_keys(raw, false).map_or_else(|| raw.to_string(), |rendering| rendering.text)
}

fn render_keys(raw: &str, is_checked: bool) -> Option<Rendering> {
    let mut syllable = Syllable::default();
    let mut last_modifier: Option<(char, Syllable)> = None;
    for (index, key) in raw.char_indices() {
        let cancelled = last_modifier.filter(|(modifier, _)| modifier.eq_ignore_ascii_case(&key));
        if let Some((modifier, before)) = cancelled {
            let is_letter_from_modifier = syllable.letters.len() > before.letters.len();
            let plain_key = if is_letter_from_modifier {
                modifier
            } else {
                key
            };
            return Some(cancelled_rendering(&before, plain_key, &raw[index + 1..]));
        }
        let mut candidates = syllable.modified_by(key);
        let literal = syllable.with_letter(key);
        let chosen = candidates.iter().position(Syllable::is_possible);
        if chosen.is_none() && is_checked && !literal.is_possible() {
            return None;
        }
        let is_literal = candidates.is_empty() || (chosen.is_none() && literal.is_possible());
        if is_literal {
            last_modifier = None;
            syllable = literal;
            continue;
        }
        last_modifier = Some((key, syllable));
        syllable = candidates.swap_remove(chosen.unwrap_or(0));
    }
    Some(Rendering {
        text: syllable.text(),
        is_complete: syllable.is_complete(),
        keys_after_cancel: None,
    })
}

fn cancelled_rendering(before: &Syllable, plain_key: char, later_keys: &str) -> Rendering {
    let text = match before.with_long_o(plain_key, later_keys) {
        Some(syllable) => syllable.text(),
        None => format!("{}{plain_key}{later_keys}", before.text()),
    };
    Rendering {
        text,
        is_complete: false,
        keys_after_cancel: Some(later_keys.len()),
    }
}

#[derive(Clone, Copy)]
struct Letter {
    shape: char,
    is_upper: bool,
}

#[derive(Clone, Default)]
struct Syllable {
    letters: Vec<Letter>,
    tone: Option<char>,
}

impl Syllable {
    fn letters(&self) -> String {
        self.letters.iter().map(|letter| letter.shape).collect()
    }

    fn text(&self) -> String {
        let shapes: Vec<char> = self.letters().chars().collect();
        let tone_position = syllable::tone_position(&shapes);
        let mut text = String::new();
        for (index, letter) in self.letters.iter().enumerate() {
            let mut shown = letter.shape;
            if let Some(tone) = self.tone.filter(|_| Some(index) == tone_position) {
                shown = syllable::with_tone(shown, tone);
            }
            if letter.is_upper {
                text.extend(shown.to_uppercase());
            } else {
                text.push(shown);
            }
        }
        text
    }

    fn has_vowel(&self) -> bool {
        self.letters().contains(syllable::is_vowel)
    }

    fn can_grow(&self) -> bool {
        syllable::can_grow(&self.letters(), self.tone)
    }

    fn is_possible(&self) -> bool {
        !self.has_vowel() || self.can_grow()
    }

    fn is_complete(&self) -> bool {
        !self.has_vowel() || syllable::is_complete(&self.letters(), self.tone)
    }

    fn with_long_o(&self, third_o: char, later_keys: &str) -> Option<Self> {
        if !third_o.eq_ignore_ascii_case(&'o') {
            return None;
        }
        later_keys
            .chars()
            .try_fold(self.with_letter(third_o), |syllable, key| {
                let next = syllable
                    .toned(key.to_ascii_lowercase())
                    .unwrap_or_else(|| syllable.with_letter(key));
                Some(next).filter(Self::can_grow)
            })
    }

    fn with_letter(&self, key: char) -> Self {
        let mut next = self.clone();
        next.letters.push(Letter {
            shape: key.to_lowercase().next().unwrap_or(key),
            is_upper: key.is_uppercase(),
        });
        next.pair_horns();
        next
    }

    fn with_shape(&self, index: usize, shape: char) -> Self {
        let mut next = self.clone();
        next.letters[index].shape = shape;
        next.pair_horns();
        next
    }

    fn with_tone(&self, tone: Option<char>) -> Self {
        Self {
            letters: self.letters.clone(),
            tone,
        }
    }

    fn modified_by(&self, key: char) -> Vec<Self> {
        match key.to_ascii_lowercase() {
            'z' if self.tone.is_some() => vec![self.with_tone(None)],
            'd' => self.stroked().into_iter().collect(),
            'w' => {
                let standalone_key = if key.is_uppercase() { 'Ư' } else { 'ư' };
                let mut candidates = self.reshaped(horned);
                candidates.push(self.with_letter(standalone_key));
                candidates
            }
            vowel @ ('a' | 'e' | 'o') => self.reshaped(|shape| circumflexed(shape, vowel)),
            tone => self.toned(tone).into_iter().collect(),
        }
    }

    fn toned(&self, tone: char) -> Option<Self> {
        let shapes: Vec<char> = self.letters().chars().collect();
        let has_toned_letter = syllable::tone_position(&shapes).is_some();
        if !syllable::is_tone_key(tone) || !has_toned_letter || self.tone == Some(tone) {
            return None;
        }
        Some(self.with_tone(Some(tone)))
    }

    fn stroked(&self) -> Option<Self> {
        let index = if self.has_vowel() {
            0
        } else {
            self.letters.len().checked_sub(1)?
        };
        (self.letters[index].shape == 'd').then(|| self.with_shape(index, 'đ'))
    }

    fn reshaped(&self, reshape: impl Fn(char) -> Option<char>) -> Vec<Self> {
        let indexes = (0..self.letters.len()).rev();
        indexes
            .filter_map(|index| {
                let shape = reshape(self.letters[index].shape)?;
                Some(self.with_shape(index, shape))
            })
            .collect()
    }

    fn pair_horns(&mut self) {
        let shapes: Vec<char> = self.letters().chars().collect();
        for index in 0..shapes.len().saturating_sub(2) {
            let is_glide = index > 0 && shapes[index - 1] == 'q';
            let is_half_horned = matches!(shapes[index..index + 2], ['u', 'ơ'] | ['ư', 'o']);
            if is_half_horned && !is_glide {
                self.letters[index].shape = 'ư';
                self.letters[index + 1].shape = 'ơ';
            }
        }
    }
}

fn circumflexed(shape: char, vowel: char) -> Option<char> {
    match shape {
        'a' if vowel == 'a' => Some('â'),
        'e' if vowel == 'e' => Some('ê'),
        'o' if vowel == 'o' => Some('ô'),
        _ => None,
    }
}

fn horned(shape: char) -> Option<char> {
    match shape {
        'a' | 'â' => Some('ă'),
        'o' | 'ô' => Some('ơ'),
        'u' => Some('ư'),
        _ => None,
    }
}
