//! Korean in the Revised Romanization (2000): as it is pronounced, a consonant changed by the one it meets. Not told here,
//! since only a dictionary knows: the ㄴ that comes in between two words made one (but for 잎, "leaf", as in 꽃잎).

const INITIALS: [&str; 19] = ["g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t", "p", "h"];
const VOWELS: [&str; 21] = ["a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo", "we", "wi", "yu", "eu", "ui", "i"];
/// The two consonants a syllable may end in, each as the initial it is ('ㅇ' of its own).
const FINALS: [&str; 28] = ["", "ㄱ", "ㄲ", "ㄱㅅ", "ㄴ", "ㄴㅈ", "ㄴㅎ", "ㄷ", "ㄹ", "ㄹㄱ", "ㄹㅁ", "ㄹㅂ", "ㄹㅅ", "ㄹㅌ", "ㄹㅍ", "ㄹㅎ", "ㅁ", "ㅂ", "ㅂㅅ", "ㅅ", "ㅆ", "ㅇ", "ㅈ", "ㅊ", "ㅋ", "ㅌ", "ㅍ", "ㅎ"];
const LETTERS: &str = "ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ";
const VOWEL_LETTERS: &str = "ㅏㅐㅑㅒㅓㅔㅕㅖㅗㅘㅙㅚㅛㅜㅝㅞㅟㅠㅡㅢㅣ";

struct Syllable {
    initial: char,
    vowel: char,
    last: &'static str,
}

impl Syllable {
    /// What it ends in as `next` hears it. 밟다, alone of the ones in ㄼ, says the ㅂ and not the ㄹ (bapda); both are said
    /// where the ㅂ goes on to the next syllable (밟아, "balba"; 밟히다, "balpida").
    fn last_before(&self, next: Option<&Syllable>) -> &'static str {
        let is_balp = (self.initial, self.vowel, self.last) == ('ㅂ', 'ㅏ', "ㄹㅂ");
        let goes_on = next.is_some_and(|next| matches!(next.initial, 'ㅇ' | 'ㅎ'));
        if is_balp && !goes_on { "ㅂ" } else { self.last }
    }
}

fn syllable(ch: char) -> Option<Syllable> {
    let index = (ch as usize).checked_sub(0xAC00).filter(|index| *index < 11_172)?;
    Some(Syllable { initial: LETTERS.chars().nth(index / 588)?, vowel: VOWEL_LETTERS.chars().nth(index % 588 / 28)?, last: FINALS[index % 28] })
}

fn letter(ch: char) -> Option<&'static str> {
    let of = |letters: &str, read: &[&'static str]| letters.chars().position(|letter| letter == ch).map(|at| read[at]);
    of(LETTERS, &INITIALS).or_else(|| of(VOWEL_LETTERS, &VOWELS))
}

/// `text` is all Hangul: one word. Letters alone (ㅋㅋ) read one by one.
pub fn revised(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut syllables: Vec<Syllable> = Vec::new();
    for ch in chars {
        match syllable(ch) {
            Some(mut next) => {
                if let Some(before) = syllables.last() {
                    // 꽃잎 and its like are said with a ㄴ of their own (kkonnip).
                    if ch == '잎' && !before.last.is_empty() {
                        next.initial = 'ㄴ';
                    }
                }
                syllables.push(next);
            }
            None => {
                write(&mut syllables, &mut out);
                match letter(ch) {
                    Some(read) => out.push_str(read),
                    None => out.push(ch),
                }
            }
        }
    }
    write(&mut syllables, &mut out);
    out
}

fn write(syllables: &mut Vec<Syllable>, out: &mut String) {
    let mut initial = syllables.first().map(|first| initial_alone(first.initial)).unwrap_or_default();
    for (at, syllable) in syllables.iter().enumerate() {
        out.push_str(initial);
        out.push_str(letter(syllable.vowel).unwrap_or_default());
        let next = syllables.get(at + 1);
        let last = syllable.last_before(next);
        let (last, next) = match next {
            Some(next) => meet(last, next),
            None => (last_alone(last), ""),
        };
        out.push_str(last);
        initial = next;
    }
    syllables.clear();
}

fn initial_alone(initial: char) -> &'static str {
    letter(initial).unwrap_or_default()
}

/// The one sound of what a syllable ends in, with nothing after it that changes it.
fn last_alone(last: &str) -> &'static str {
    match last {
        "" => "",
        "ㄱ" | "ㄲ" | "ㅋ" | "ㄱㅅ" | "ㄹㄱ" => "k",
        "ㄴ" | "ㄴㅈ" | "ㄴㅎ" => "n",
        "ㄹ" | "ㄹㅂ" | "ㄹㅅ" | "ㄹㅌ" | "ㄹㅎ" => "l",
        "ㅁ" | "ㄹㅁ" => "m",
        "ㅂ" | "ㅍ" | "ㅂㅅ" | "ㄹㅍ" => "p",
        "ㅇ" => "ng",
        _ => "t",
    }
}

/// What a syllable ends in and what the next one starts with, as they sound together.
fn meet(last: &str, next: &Syllable) -> (&'static str, &'static str) {
    let alone = last_alone(last);
    let (first, second) = match last.chars().count() {
        2 => (last_alone(&last[..3]), last.chars().nth(1)),
        _ => ("", last.chars().next()),
    };
    let before_i = matches!(next.vowel, 'ㅣ' | 'ㅕ');
    match (next.initial, second) {
        (initial, None) => ("", initial_alone(initial)),
        // Nothing starts the next syllable: the last consonant does, and an ㅎ is not said.
        ('ㅇ', Some('ㅇ')) => ("ng", ""),
        ('ㅇ', Some('ㅎ')) => match first {
            "l" => ("", "r"),
            "n" => ("", "n"),
            _ => ("", ""),
        },
        ('ㅇ', Some('ㄷ')) if before_i => (first, "j"),
        ('ㅇ', Some('ㅌ')) if before_i => (first, "ch"),
        ('ㅇ', Some(moved)) => (first, initial_alone(moved)),
        // An ㅎ on either side is breathed into the other.
        ('ㄱ', Some('ㅎ')) => (first, "k"),
        ('ㄷ', Some('ㅎ')) => (first, "t"),
        ('ㅈ', Some('ㅎ')) => (first, "ch"),
        ('ㅅ', Some('ㅎ')) => (first, "s"),
        ('ㅎ', Some('ㅈ')) => (first, "ch"),
        ('ㅎ', Some('ㄷ')) if before_i => (first, "ch"),
        ('ㅎ', Some(last)) if matches!(alone, "k" | "t" | "p") || (last == 'ㄱ' || last == 'ㅂ') => (first, match last {
            'ㄱ' | 'ㄲ' | 'ㅋ' => "k",
            'ㅂ' | 'ㅍ' => "p",
            _ => "t",
        }),
        // Sounds through the nose, or by the side of the tongue, and brings the one before along.
        ('ㄴ', Some('ㅎ')) if first.is_empty() => ("n", "n"),
        ('ㄴ' | 'ㄹ', _) if alone == "l" => ("l", "l"),
        ('ㄹ', _) if alone == "n" => ("l", "l"),
        ('ㄴ' | 'ㅁ' | 'ㄹ', _) => (nasal(alone), if next.initial == 'ㅁ' { "m" } else { "n" }),
        // 읽고, "ilgo": before a ㄱ the ㄹ is what is heard.
        ('ㄱ', _) if last == "ㄹㄱ" => ("l", "g"),
        (initial, _) => (alone, initial_alone(initial)),
    }
}

fn nasal(last: &'static str) -> &'static str {
    match last {
        "k" => "ng",
        "t" => "n",
        "p" => "m",
        last => last,
    }
}
