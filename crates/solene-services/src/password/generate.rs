//! Random passwords from the operating system's random source.

use std::fs::File;
use std::io::{self, Read};

const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";
const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &str = "0123456789";
/// Accepted by nearly every site and safe to paste into a shell or a form.
const SYMBOLS: &str = "!#$%&*+-=?@_";
/// Hard to tell apart when read from a screen or paper.
const LOOKALIKES: &str = "0O1lI5S2Z8B";

const GROUP: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PasswordOptions {
    /// Total length, kept between 8 and 128.
    pub length: usize,
    pub lowercase: bool,
    pub uppercase: bool,
    pub digits: bool,
    pub symbols: bool,
    /// Without look-alikes and in groups of six joined by hyphens, for typing
    /// on another device. The hyphens replace other symbols.
    pub readable: bool,
}

impl Default for PasswordOptions {
    fn default() -> Self {
        Self {
            length: 20,
            lowercase: true,
            uppercase: true,
            digits: true,
            symbols: true,
            readable: false,
        }
    }
}

/// Fails only when the system has no random source.
pub fn generate(options: PasswordOptions) -> io::Result<String> {
    generate_from(&mut File::open("/dev/urandom")?, options)
}

fn generate_from(random: &mut impl Read, options: PasswordOptions) -> io::Result<String> {
    let mut classes: Vec<Vec<char>> = [
        (options.lowercase, LOWER),
        (options.uppercase, UPPER),
        (options.digits, DIGITS),
        (options.symbols && !options.readable, SYMBOLS),
    ]
    .into_iter()
    .filter(|(wanted, _)| *wanted)
    .map(|(_, class)| {
        class
            .chars()
            .filter(|c| !options.readable || !LOOKALIKES.contains(*c))
            .collect()
    })
    .collect();
    if classes.is_empty() {
        classes.push(LOWER.chars().collect());
    }
    let alphabet: Vec<char> = classes.iter().flatten().copied().collect();
    let length = options.length.clamp(8, 128);
    let is_hyphen = |at: usize| options.readable && at % (GROUP + 1) == GROUP && at + 1 < length;
    // Drawing again until every class occurs keeps all valid passwords equally
    // likely. Placing one of each class by hand would not.
    loop {
        let mut password = String::with_capacity(length);
        for at in 0..length {
            password.push(if is_hyphen(at) {
                '-'
            } else {
                alphabet[below(random, alphabet.len())?]
            });
        }
        if classes
            .iter()
            .all(|class| password.contains(class.as_slice()))
        {
            return Ok(password);
        }
    }
}

/// An unbiased number below `bound`, which is at most 256.
fn below(random: &mut impl Read, bound: usize) -> io::Result<usize> {
    let limit = 256 - 256 % bound;
    loop {
        let mut byte = [0];
        random.read_exact(&mut byte)?;
        let value = usize::from(byte[0]);
        if value < limit {
            return Ok(value % bound);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn contains_every_class_and_never_repeats() {
        let mut seen = HashSet::new();
        for length in [8, 8, 8, 12, 20, 64] {
            for _ in 0..50 {
                let password = generate(PasswordOptions {
                    length,
                    ..PasswordOptions::default()
                })
                .unwrap();
                assert_eq!(password.len(), length);
                for class in [LOWER, UPPER, DIGITS, SYMBOLS] {
                    assert!(password.contains(|c| class.contains(c)), "{password}");
                }
                assert!(seen.insert(password));
            }
        }
    }

    #[test]
    fn readable_passwords() {
        let options = PasswordOptions {
            readable: true,
            ..PasswordOptions::default()
        };
        for _ in 0..100 {
            let password = generate(options).unwrap();
            assert_eq!(password.len(), 20);
            assert_eq!(
                password.split('-').map(str::len).collect::<Vec<_>>(),
                [6, 6, 6]
            );
            assert!(!password.contains(|c| LOOKALIKES.contains(c)));
        }
        let ends = generate(PasswordOptions {
            length: 14,
            ..options
        })
        .unwrap();
        assert!(!ends.ends_with('-'));
    }

    #[test]
    fn limits() {
        let none = PasswordOptions {
            length: 0,
            lowercase: false,
            uppercase: false,
            digits: false,
            symbols: false,
            readable: false,
        };
        let password = generate(none).unwrap();
        assert!(password.len() == 8 && password.bytes().all(|b| b.is_ascii_lowercase()));
        assert_eq!(
            generate(PasswordOptions {
                length: 9999,
                ..none
            })
            .unwrap()
            .len(),
            128
        );
        assert!(
            generate_from(&mut io::empty(), none).is_err(),
            "no random source, no password"
        );
    }

    #[test]
    fn choices_are_even() {
        // Every byte value once: a biased draw would favour small numbers.
        let all: Vec<u8> = (0..=255).collect();
        let mut source = all.as_slice();
        let mut counts = [0; 74];
        while let Ok(value) = below(&mut source, 74) {
            counts[value] += 1;
        }
        assert!(counts.iter().all(|count| *count == 3));
    }
}
