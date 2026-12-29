//! A simple estimate of how many guesses a password survives.
//!
//! The password is cut into the pieces that are cheapest to guess: known
//! words, keyboard rows, sequences, repeats, years and dates, and single
//! characters for the rest.

/// Words and passwords that attackers try first, most common first.
const COMMON: &str = "password 123456 qwerty admin welcome letmein monkey dragon login master hello \
freedom whatever trustno1 football baseball superman batman iloveyou sunshine princess shadow \
michael jordan charlie daniel thomas jessica ashley andrew robert george harry secret summer \
winter spring autumn love angel flower computer internet samsung google apple computer pokemon \
starwars soccer hockey killer pepper ginger cookie banana orange purple yellow silver golden \
diamond hunter ranger tigger buster maggie jennifer michelle nicole joshua matthew anthony \
william richard martin alex test guest user root changeme default pass access mustang corvette \
ferrari mercedes porsche cheese chocolate coffee pizza london paris berlin amsterdam welkom \
wachtwoord geheim hallo passwort schatz soleil bonjour motdepasse contrasena amor azerty \
liverpool chelsea arsenal barcelona ajax feyenoord juventus january february march april june \
july august september october november december monday tuesday wednesday thursday friday \
saturday sunday the and you for with this that have from what your when can said there which \
their time will about would people water first house world school family friend money music \
night happy lucky magic power black white green blue red heart life star moon fire cat dog \
horse tiger lion bear eagle correct battery staple";

const ROWS: &[&str] = &[
    "`1234567890-=",
    "qwertyuiop[]\\",
    "asdfghjkl;'",
    "zxcvbnm,./",
    "azertyuiop",
    "qwertzuiop",
    "qazwsxedcrfvtgbyhnujmikolp",
    "1qaz2wsx3edc4rfv5tgb6yhn7ujm8ik9ol0p",
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strength {
    /// Guesses as a power of two.
    pub bits: f64,
    /// 0 very weak, 1 weak, 2 fair, 3 strong, 4 very strong.
    pub score: u8,
    /// What makes it weak, when something does.
    pub advice: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Piece {
    Character,
    Word,
    Personal,
    Row,
    Sequence,
    Repeat,
    Date,
}

/// `personal` holds words an attacker would try, such as the user name and the
/// site. Text beyond 100 characters is not looked at.
pub fn strength(password: &str, personal: &[&str]) -> Strength {
    let chars: Vec<char> = password.chars().take(100).collect();
    if chars.is_empty() {
        return Strength {
            bits: 0.0,
            score: 0,
            advice: None,
        };
    }
    let lower: Vec<char> = chars
        .iter()
        .map(|c| c.to_lowercase().next().unwrap_or(*c))
        .collect();
    let plain: Vec<char> = lower.iter().map(|c| unleet(*c)).collect();
    let personal: Vec<Vec<char>> = personal
        .iter()
        .flat_map(|text| text.split(|c: char| !c.is_alphanumeric()))
        .map(|word| word.to_lowercase().chars().collect::<Vec<char>>())
        .filter(|word| word.len() >= 3)
        .collect();
    let common: Vec<Vec<char>> = COMMON
        .split_whitespace()
        .map(|word| word.chars().collect())
        .collect();
    let single = character_bits(&chars);

    // best[end] is the cheapest way to build the first `end` characters.
    let mut best: Vec<(f64, usize, Piece)> = vec![(0.0, 0, Piece::Character)];
    for end in 1..=chars.len() {
        let mut choice = (best[end - 1].0 + single, end - 1, Piece::Character);
        for start in 0..end {
            let span = start..end;
            let length = end - start;
            let mut offer = |bits: f64, piece: Piece| {
                // One more bit for knowing where the piece ends.
                let total = best[start].0 + bits + 1.0;
                if total < choice.0 {
                    choice = (total, start, piece);
                }
            };
            let variation = || {
                let changed = chars[span.clone()]
                    .iter()
                    .zip(&lower[span.clone()])
                    .filter(|(a, b)| a != b)
                    .count();
                let leet = lower[span.clone()]
                    .iter()
                    .zip(&plain[span.clone()])
                    .filter(|(a, b)| a != b)
                    .count();
                let capitals = match changed {
                    0 => 0.0,
                    1 if chars[start] != lower[start] => 1.0,
                    count if count == length => 1.0,
                    count => count as f64 * 1.5,
                };
                capitals + leet as f64
            };
            let is_word = |word: &Vec<char>| {
                word.len() == length
                    && (word[..] == lower[span.clone()] || word[..] == plain[span.clone()])
            };
            if length >= 3 {
                if personal.iter().any(is_word) {
                    offer(2.0 + variation(), Piece::Personal);
                }
                if let Some(rank) = common.iter().position(is_word) {
                    offer(((rank + 2) as f64).log2() + variation(), Piece::Word);
                }
                if is_row(&lower[span.clone()]) {
                    offer(5.0 + (length as f64).log2() + variation(), Piece::Row);
                }
                if is_sequence(&chars[span.clone()]) {
                    offer(5.0 + (length as f64).log2(), Piece::Sequence);
                }
                if let Some(unit) = repeated_unit(&chars[span.clone()]) {
                    offer(
                        single * unit as f64 + (length as f64 / unit as f64).log2(),
                        Piece::Repeat,
                    );
                }
            }
            if is_year(&chars[span.clone()]) {
                offer(6.5, Piece::Date);
            } else if is_date(&chars[span.clone()]) {
                offer(15.0, Piece::Date);
            }
        }
        best.push(choice);
    }

    let bits = best[chars.len()].0;
    let score = match bits {
        b if b < 28.0 => 0,
        b if b < 40.0 => 1,
        b if b < 56.0 => 2,
        b if b < 72.0 => 3,
        _ => 4,
    };
    // Report the piece that covers the most characters.
    let mut covered = [0usize; 7];
    let mut end = chars.len();
    while end > 0 {
        let (_, start, piece) = best[end];
        covered[piece as usize] += end - start;
        end = start;
    }
    let advice = if score >= 3 {
        None
    } else {
        const TEXT: [(Piece, &str); 6] = [
            (
                Piece::Personal,
                "It contains your name or the name of the site.",
            ),
            (Piece::Word, "It contains words that are tried first."),
            (Piece::Row, "Keys next to each other are easy to guess."),
            (
                Piece::Sequence,
                "Sequences such as abc or 123 are easy to guess.",
            ),
            (Piece::Repeat, "Repeating characters adds little."),
            (Piece::Date, "Years and dates are easy to guess."),
        ];
        TEXT.iter()
            .rev()
            .filter(|(piece, _)| covered[*piece as usize] > 0)
            .max_by_key(|(piece, _)| covered[*piece as usize])
            .map(|(_, text)| *text)
            .or(Some("A longer password is stronger."))
    };
    Strength {
        bits,
        score,
        advice,
    }
}

fn unleet(c: char) -> char {
    match c {
        '0' => 'o',
        '1' | '!' => 'i',
        '3' => 'e',
        '4' | '@' => 'a',
        '5' | '$' => 's',
        '7' => 't',
        '8' => 'b',
        '9' => 'g',
        c => c,
    }
}

/// Bits for one unpredictable character, given the kinds that occur.
fn character_bits(chars: &[char]) -> f64 {
    let has = |test: fn(&char) -> bool| chars.iter().any(test);
    let mut kinds = 0;
    if has(char::is_ascii_lowercase) {
        kinds += 26;
    }
    if has(char::is_ascii_uppercase) {
        kinds += 26;
    }
    if has(char::is_ascii_digit) {
        kinds += 10;
    }
    if has(|c| c.is_ascii() && !c.is_ascii_alphanumeric()) {
        kinds += 20;
    }
    if has(|c| !c.is_ascii()) {
        kinds += 60;
    }
    f64::from(kinds).log2()
}

fn is_row(text: &[char]) -> bool {
    text.len() >= 4
        && ROWS.iter().any(|row| {
            let forward: Vec<char> = row.chars().collect();
            let backward: Vec<char> = row.chars().rev().collect();
            forward
                .windows(text.len())
                .chain(backward.windows(text.len()))
                .any(|part| part == text)
        })
}

fn is_sequence(text: &[char]) -> bool {
    let step = |pair: &[char]| i64::from(u32::from(pair[1])) - i64::from(u32::from(pair[0]));
    let first = step(text);
    first.abs() == 1 && text.windows(2).all(|pair| step(pair) == first)
}

/// Length of the shortest part that repeated gives the whole text.
fn repeated_unit(text: &[char]) -> Option<usize> {
    (1..=text.len() / 2).find(|unit| {
        text.len().is_multiple_of(*unit) && text.chunks(*unit).all(|chunk| chunk == &text[..*unit])
    })
}

fn is_year(text: &[char]) -> bool {
    let digits: String = text.iter().collect();
    text.len() == 4
        && digits
            .parse()
            .is_ok_and(|year: u32| (1920..2050).contains(&year))
}

fn is_date(text: &[char]) -> bool {
    let digits: Vec<u32> = text.iter().filter_map(|c| c.to_digit(10)).collect();
    let separated = text.len() == 10
        && [2, 4].iter().any(|at| {
            matches!(text[*at], '-' | '/' | '.')
                && text.iter().filter(|c| **c == text[*at]).count() == 2
        });
    if !(digits.len() == 8 && (separated || text.len() == 8)) {
        return false;
    }
    let two = |at: usize| digits[at] * 10 + digits[at + 1];
    let day_month =
        |a: u32, b: u32| (1..=31).contains(&a) && (1..=31).contains(&b) && a.min(b) <= 12;
    let century = |at: usize| matches!(two(at), 19 | 20);
    (century(4) && day_month(two(0), two(2))) || (century(0) && day_month(two(4), two(6)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::password::{PasswordOptions, generate};
    use crate::testgen::Gen;

    #[test]
    fn weak_passwords_are_called_weak() {
        for password in [
            "",
            "a",
            "password",
            "P@ssw0rd",
            "Password1!",
            "qwertyuiop",
            "abcdefgh",
            "12345678",
            "aaaaaaaaaaaa",
            "abcabcabcabc",
            "29-12-1990",
            "Welkom2026",
            "letmein123",
            "19901229",
        ] {
            let result = strength(password, &[]);
            assert_eq!(result.score, 0, "{password}: {result:?}");
        }
    }

    #[test]
    fn strong_passwords_are_called_strong() {
        for _ in 0..50 {
            let password = generate(PasswordOptions::default()).unwrap();
            assert_eq!(strength(&password, &[]).score, 4, "{password}");
        }
        assert!(strength("gT7#pq9!Lx2v", &[]).score >= 3);
        assert!(strength("velvet mountain gravity teapot", &[]).score >= 3);
    }

    #[test]
    fn personal_words_count_against_it() {
        let name = &["damian.example@mail.example", "github.com"];
        let with = strength("Damian!github", name);
        assert!(with.bits + 20.0 < strength("Damian!github", &[]).bits);
        assert_eq!(
            with.advice,
            Some("It contains your name or the name of the site.")
        );
        assert_eq!(
            strength("qwertyuiop", &[]).advice,
            Some("Keys next to each other are easy to guess.")
        );
    }

    #[test]
    fn more_text_never_makes_it_weaker_by_much_and_junk_is_safe() {
        let mut g = Gen::new(19);
        for _ in 0..400 {
            let text = g.text(
                &["a", "Pass", "word", "123", "é", "2020", "!", "qwer", "ab"],
                12,
            );
            let bits = strength(&text, &["pass"]).bits;
            assert!(bits.is_finite() && bits >= 0.0);
            assert!(strength(&format!("{text}{text}x"), &["pass"]).bits + 1.0 >= bits);
        }
        strength(&"é1".repeat(5000), &[""]);
    }
}
