const INITIALS: [&str; 28] = [
    "", "b", "c", "ch", "d", "đ", "g", "gh", "gi", "h", "k", "kh", "l", "m", "n", "ng", "ngh",
    "nh", "p", "ph", "qu", "r", "s", "t", "th", "tr", "v", "x",
];

const RHYMES: [&str; 165] = [
    "a", "ac", "ach", "ai", "am", "an", "ang", "anh", "ao", "ap", "at", "au", "ay", "ăc", "ăk",
    "ăm", "ăn", "ăng", "ăp", "ăt", "âc", "âm", "ân", "âng", "âp", "ât", "âu", "ây", "e", "ec",
    "em", "en", "eng", "eo", "ep", "et", "ê", "êc", "êch", "êm", "ên", "êng", "ênh", "êp", "êt",
    "êu", "i", "ia", "ich", "im", "in", "inh", "ip", "it", "iu", "iêc", "iêm", "iên", "iêng",
    "iêp", "iêt", "iêu", "o", "oc", "oi", "om", "on", "ong", "op", "ot", "oa", "oac", "oach",
    "oai", "oam", "oan", "oang", "oanh", "oao", "oap", "oat", "oay", "oe", "oen", "oeo", "oet",
    "oong", "ooc", "oăc", "oăm", "oăn", "oăng", "oăp", "oăt", "ô", "ôc", "ôi", "ôm", "ôn", "ông",
    "ôp", "ôt", "ơ", "ơi", "ơm", "ơn", "ơp", "ơt", "u", "ua", "uc", "ui", "um", "un", "ung", "up",
    "ut", "uân", "uâng", "uât", "uây", "uê", "uêch", "uênh", "uơ", "uy", "uya", "uych", "uynh",
    "uyp", "uyt", "uyu", "uyên", "uyêt", "uôc", "uôi", "uôm", "uôn", "uông", "uôt", "ư", "ưa",
    "ưc", "ưi", "ưm", "ưng", "ưt", "ưu", "ươc", "ươi", "ươm", "ươn", "ương", "ươp", "ươt", "ươu",
    "y", "ych", "ynh", "yt", "yêm", "yên", "yêng", "yêt", "yêu",
];

const TONE_KEYS: [char; 5] = ['s', 'f', 'r', 'x', 'j'];

const TONED_VOWELS: [&str; 12] = [
    "aáàảãạ",
    "ăắằẳẵặ",
    "âấầẩẫậ",
    "eéèẻẽẹ",
    "êếềểễệ",
    "iíìỉĩị",
    "oóòỏõọ",
    "ôốồổỗộ",
    "ơớờởỡợ",
    "uúùủũụ",
    "ưứừửữự",
    "yýỳỷỹỵ",
];

pub fn is_tone_key(key: char) -> bool {
    TONE_KEYS.contains(&key)
}

pub fn is_vowel(letter: char) -> bool {
    "aăâeêioôơuưy".contains(letter)
}

/// Applies a lowercase Telex tone key to a lowercase vowel, returning `letter` unchanged when
/// either does not match.
pub fn with_tone(letter: char, tone: char) -> char {
    let row = TONED_VOWELS.iter().find(|row| row.starts_with(letter));
    let column = TONE_KEYS.iter().position(|key| *key == tone);
    match (row, column) {
        (Some(row), Some(column)) => row.chars().nth(column + 1).unwrap_or(letter),
        _ => letter,
    }
}

/// Strips tone marks from lowercase Vietnamese text and returns the untoned letters with the
/// first Telex tone key found.
pub fn split_tone(text: &str) -> (String, Option<char>) {
    let mut letters = String::new();
    let mut tone = None;
    for letter in text.chars() {
        let (base, letter_tone) = split_letter_tone(letter);
        letters.push(base);
        tone = tone.or(letter_tone);
    }
    (letters, tone)
}

fn split_letter_tone(letter: char) -> (char, Option<char>) {
    for row in TONED_VOWELS {
        let Some(column) = row.chars().position(|c| c == letter) else {
            continue;
        };
        let base = row.chars().next().unwrap_or(letter);
        let tone = column.checked_sub(1).map(|index| TONE_KEYS[index]);
        return (base, tone);
    }
    (letter, None)
}

/// Reports whether lowercase untoned letters with an optional Telex tone key can still grow
/// into a valid Vietnamese syllable.
pub fn can_grow(letters: &str, tone: Option<char>) -> bool {
    if letters.is_empty() {
        return true;
    }
    if INITIALS.iter().any(|initial| initial.starts_with(letters)) {
        return true;
    }
    has_rhyme(letters, |typed_rhyme, rhyme| {
        starts_loosely(rhyme, typed_rhyme) && allows_tone(rhyme, tone)
    })
}

/// Reports whether lowercase untoned letters with an optional Telex tone key form a complete
/// valid Vietnamese syllable.
pub fn is_complete(letters: &str, tone: Option<char>) -> bool {
    has_rhyme(letters, |typed_rhyme, rhyme| {
        let has_needed_tone = tone.is_some() || !ends_with_stop(rhyme);
        rhyme == typed_rhyme && has_needed_tone && allows_tone(rhyme, tone)
    })
}

/// Reports whether lowercase untoned text is a valid Vietnamese initial or an untoned complete
/// syllable.
pub fn is_plain_vietnamese(text: &str) -> bool {
    INITIALS.contains(&text) || is_complete(text, None)
}

/// Returns the index of the vowel that receives the tone mark in lowercase untoned letters,
/// using traditional Vietnamese tone placement, or `None` if there is no vowel.
pub fn tone_position(letters: &[char]) -> Option<usize> {
    let start = rhyme_start(letters);
    let vowel_count = letters[start..]
        .iter()
        .take_while(|c| is_vowel(**c))
        .count();
    if vowel_count == 0 {
        return None;
    }
    let end = start + vowel_count;
    let shaped = letters[start..end]
        .iter()
        .rposition(|c| "ăâêôơư".contains(*c));
    if let Some(offset) = shaped {
        return Some(start + offset);
    }
    let has_final = end < letters.len();
    let is_tone_on_second = vowel_count > 2 || (vowel_count == 2 && has_final);
    Some(start + usize::from(is_tone_on_second))
}

fn rhyme_start(letters: &[char]) -> usize {
    match letters {
        ['q', 'u', ..] => 2,
        ['g', 'i', next, ..] if is_vowel(*next) => 2,
        _ => letters
            .iter()
            .position(|c| is_vowel(*c))
            .unwrap_or(letters.len()),
    }
}

fn has_rhyme(letters: &str, matches: impl Fn(&str, &str) -> bool) -> bool {
    INITIALS.iter().any(|initial| {
        let Some(typed_rhyme) = letters.strip_prefix(initial) else {
            return false;
        };
        RHYMES
            .iter()
            .any(|rhyme| matches(typed_rhyme, rhyme) && fits(initial, rhyme))
    })
}

fn fits(initial: &str, rhyme: &str) -> bool {
    let is_before_i = rhyme.starts_with('i');
    let is_before_e = rhyme.starts_with(['e', 'ê']);
    let is_open_only = rhyme.starts_with("yê") || matches!(rhyme, "ych" | "ynh" | "yt");
    let is_after_gi_only = matches!(rhyme, "êc" | "êng");
    match initial {
        "gi" => !is_before_i && !rhyme.starts_with('y'),
        _ if is_after_gi_only => false,
        "qu" => {
            let is_listed = matches!(
                rhyme,
                "ôc" | "ơ" | "y" | "ych" | "ynh" | "yt" | "yên" | "yêt"
            );
            is_listed || rhyme.starts_with(['a', 'ă', 'â', 'e', 'ê', 'i'])
        }
        "" => !matches!(rhyme, "ych" | "ynh" | "yt"),
        _ if is_open_only => false,
        "c" => !is_before_i && !is_before_e && rhyme != "y",
        "gh" | "ngh" => is_before_i || is_before_e,
        "g" => !is_before_e && (!is_before_i || matches!(rhyme, "i" | "in")),
        "ng" => !is_before_e && !is_before_i,
        "k" => !rhyme.starts_with('ư'),
        _ => true,
    }
}

fn starts_loosely(rhyme: &str, typed_rhyme: &str) -> bool {
    let mut letters = rhyme.chars();
    typed_rhyme.chars().all(|typed| {
        letters
            .next()
            .is_some_and(|letter| typed == letter || typed == without_shape(letter))
    })
}

fn without_shape(letter: char) -> char {
    match letter {
        'ă' | 'â' => 'a',
        'ê' => 'e',
        'ô' | 'ơ' => 'o',
        'ư' => 'u',
        _ => letter,
    }
}

fn allows_tone(rhyme: &str, tone: Option<char>) -> bool {
    !ends_with_stop(rhyme) || !matches!(tone, Some('f' | 'r' | 'x'))
}

fn ends_with_stop(rhyme: &str) -> bool {
    rhyme.ends_with("ch") || rhyme.ends_with(['c', 'k', 'p', 't'])
}
