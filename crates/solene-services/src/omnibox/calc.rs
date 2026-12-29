//! Sums typed in the address bar: `2 + 2`, `15% of 80`, `sqrt(2) * pi`.

const MAX_DEPTH: u8 = 48;

/// A result worth showing. `None` for anything that is not clearly a sum, so
/// plain numbers, dates and phone numbers stay searches.
pub fn evaluate(input: &str) -> Option<f64> {
    let input = input.trim().trim_end_matches('=').trim_end();
    if input.len() > 256 || looks_like_date(input) {
        return None;
    }
    let tokens = tokenize(input)?;
    let mut parser = Parser {
        tokens: &tokens,
        at: 0,
        depth: 0,
        operations: 0,
    };
    let value = parser.sum()?.plain();
    (parser.at == tokens.len() && parser.operations > 0 && value.is_finite()).then_some(value)
}

/// Rounds away binary noise: `0.1 + 0.2` is `0.3`.
pub fn format_number(value: f64, significant: usize) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    let exponent = value.abs().log10().floor() as i32;
    if !(-7..15).contains(&exponent) {
        let text = format!("{value:.*e}", significant.saturating_sub(1).min(8));
        let (mantissa, power) = text.split_once('e').unwrap_or((&text, "0"));
        return format!("{}e{power}", trim_zeros(mantissa));
    }
    let decimals = (significant as i32 - 1 - exponent).clamp(0, 20) as usize;
    let text = format!("{value:.decimals$}");
    let text = trim_zeros(&text);
    if text == "-0" { "0" } else { text }.to_string()
}

fn trim_zeros(text: &str) -> &str {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        text
    }
}

fn looks_like_date(input: &str) -> bool {
    ['-', '/', '.'].iter().any(|separator| {
        let parts: Vec<&str> = input.split(*separator).collect();
        parts.len() == 3
            && parts
                .iter()
                .all(|p| (1..=4).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
            && (parts[0].len() == 4 || parts[2].len() == 4)
    })
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Word(String),
    Symbol(char),
}

/// Reads `1234.5`, `1,234.5`, `1,5` and `.5`. A leading zero as in `0612` marks
/// a code, not a quantity.
pub(super) fn parse_number(text: &str) -> Option<f64> {
    let text = text.replace('_', "");
    let commas = text.matches(',').count();
    let text = if commas == 0 {
        text
    } else {
        let whole = text.split('.').next().unwrap_or_default();
        let mut groups = whole.split(',');
        let first = groups.next().unwrap_or_default();
        if (1..=3).contains(&first.len())
            && first != "0"
            && groups.all(|g| g.len() == 3)
            && whole.matches(',').count() == commas
        {
            text.replace(',', "")
        } else if commas == 1 && !text.contains('.') {
            text.replace(',', ".")
        } else {
            return None;
        }
    };
    let digits = text.as_bytes();
    if digits.len() > 1 && digits[0] == b'0' && digits[1].is_ascii_digit() {
        return None;
    }
    if !text.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn tokenize(input: &str) -> Option<Vec<Token>> {
    let mut out = Vec::new();
    let mut rest = input;
    while let Some(c) = rest.chars().next() {
        let length = if c.is_ascii_digit() || (c == '.' && rest.len() > 1) {
            let mut end = rest
                .find(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | ',' | '_'))
                .unwrap_or(rest.len());
            // 1e9 and 2.5e-3
            if let Some(tail) = rest[end..].strip_prefix(['e', 'E']) {
                let sign = usize::from(tail.starts_with(['+', '-']));
                let digits = tail[sign..].bytes().take_while(u8::is_ascii_digit).count();
                if digits > 0 {
                    let mantissa = parse_number(&rest[..end])?;
                    let power = &tail[..sign + digits];
                    end += 1 + sign + digits;
                    out.push(Token::Number(mantissa * 10f64.powi(power.parse().ok()?)));
                    rest = &rest[end..];
                    continue;
                }
            }
            out.push(Token::Number(parse_number(&rest[..end])?));
            end
        } else if c.is_alphabetic() {
            // Letters may be followed by digits only for names such as log2.
            let end = rest
                .find(|c: char| !c.is_alphanumeric())
                .unwrap_or(rest.len());
            out.push(Token::Word(rest[..end].to_lowercase()));
            end
        } else {
            match c {
                ' ' | '\u{a0}' | '\u{202f}' => {}
                '×' | '·' | '⋅' => out.push(Token::Symbol('*')),
                '÷' | '∕' => out.push(Token::Symbol('/')),
                '−' | '–' => out.push(Token::Symbol('-')),
                '√' => out.push(Token::Word("sqrt".to_string())),
                '²' | '³' => {
                    out.push(Token::Symbol('^'));
                    out.push(Token::Number(if c == '²' { 2.0 } else { 3.0 }));
                }
                '*' if rest.starts_with("**") => {
                    out.push(Token::Symbol('^'));
                    rest = &rest[2..];
                    continue;
                }
                '+' | '-' | '*' | '/' | '^' | '%' | '(' | ')' | '!' => out.push(Token::Symbol(c)),
                _ => return None,
            }
            c.len_utf8()
        };
        rest = &rest[length..];
    }
    Some(out)
}

#[derive(Clone, Copy)]
enum Value {
    Plain(f64),
    /// Written with a percent sign, already divided by 100.
    Percent(f64),
}

impl Value {
    fn plain(self) -> f64 {
        match self {
            Self::Plain(value) | Self::Percent(value) => value,
        }
    }
}

struct Parser<'a> {
    tokens: &'a [Token],
    at: usize,
    depth: u8,
    operations: u32,
}

impl Parser<'_> {
    fn peek_symbol(&self, symbol: char) -> bool {
        self.tokens.get(self.at) == Some(&Token::Symbol(symbol))
    }

    fn take_symbol(&mut self, symbol: char) -> bool {
        let found = self.peek_symbol(symbol);
        self.at += usize::from(found);
        found
    }

    fn take_word(&mut self, word: &str) -> bool {
        let found = matches!(self.tokens.get(self.at), Some(Token::Word(w)) if w == word);
        self.at += usize::from(found);
        found
    }

    fn sum(&mut self) -> Option<Value> {
        let mut left = self.product()?;
        loop {
            let sign = if self.take_symbol('+') {
                1.0
            } else if self.take_symbol('-') {
                -1.0
            } else {
                return Some(left);
            };
            self.operations += 1;
            left = match (left, self.product()?) {
                // 80 + 15% adds 15% of the 80.
                (Value::Plain(base), Value::Percent(part)) => {
                    Value::Plain(base * (1.0 + sign * part))
                }
                (Value::Percent(a), Value::Percent(b)) => Value::Percent(a + sign * b),
                (a, b) => Value::Plain(a.plain() + sign * b.plain()),
            };
        }
    }

    fn product(&mut self) -> Option<Value> {
        let mut left = self.unary()?;
        loop {
            if self.take_symbol('*') {
                left = Value::Plain(left.plain() * self.unary()?.plain());
            } else if self.take_symbol('/') {
                left = Value::Plain(left.plain() / self.unary()?.plain());
            } else if self.take_symbol('%') {
                left = Value::Plain(left.plain() % self.unary()?.plain());
            } else if let Value::Percent(part) = left
                && self.take_word("of")
            {
                left = Value::Plain(part * self.unary()?.plain());
            } else if let Value::Percent(part) = left
                && self.take_word("off")
            {
                left = Value::Plain((1.0 - part) * self.unary()?.plain());
            } else if self.peek_symbol('(')
                || matches!(self.tokens.get(self.at), Some(Token::Word(w)) if w != "of" && w != "off")
            {
                left = Value::Plain(left.plain() * self.power()?.plain());
            } else {
                return Some(left);
            }
            self.operations += 1;
        }
    }

    fn unary(&mut self) -> Option<Value> {
        if self.depth >= MAX_DEPTH {
            return None;
        }
        self.depth += 1;
        let value = if self.take_symbol('-') {
            self.unary().map(|value| match value {
                Value::Plain(v) => Value::Plain(-v),
                Value::Percent(v) => Value::Percent(-v),
            })
        } else if self.take_symbol('+') {
            self.unary()
        } else {
            self.power()
        };
        self.depth -= 1;
        value
    }

    fn power(&mut self) -> Option<Value> {
        let base = self.postfix()?;
        if !self.take_symbol('^') {
            return Some(base);
        }
        self.operations += 1;
        let exponent = self.unary()?.plain();
        Some(Value::Plain(base.plain().powf(exponent)))
    }

    fn postfix(&mut self) -> Option<Value> {
        let mut value = Value::Plain(self.atom()?);
        loop {
            if self.take_symbol('!') {
                self.operations += 1;
                value = Value::Plain(factorial(value.plain())?);
            } else if self.peek_symbol('%') && !self.percent_is_modulo() {
                self.at += 1;
                value = Value::Percent(value.plain() / 100.0);
            } else {
                return Some(value);
            }
        }
    }

    /// `10 % 3` is a remainder, `10%`, `10% of` and `10% - 3` are percentages.
    fn percent_is_modulo(&self) -> bool {
        match self.tokens.get(self.at + 1) {
            Some(Token::Number(_) | Token::Symbol('(')) => true,
            Some(Token::Word(word)) => word != "of" && word != "off",
            _ => false,
        }
    }

    fn atom(&mut self) -> Option<f64> {
        let token = self.tokens.get(self.at)?;
        self.at += 1;
        match token {
            Token::Number(value) => Some(*value),
            Token::Symbol('(') => self.group(),
            Token::Symbol(_) => None,
            Token::Word(word) => {
                if let Some(value) = constant(word) {
                    return Some(value);
                }
                let function = function(word)?;
                self.operations += 1;
                let argument = if self.take_symbol('(') {
                    self.group()?
                } else {
                    self.unary()?.plain()
                };
                Some(function(argument))
            }
        }
    }

    fn group(&mut self) -> Option<f64> {
        if self.depth >= MAX_DEPTH {
            return None;
        }
        self.depth += 1;
        let value = self.sum()?.plain();
        self.depth -= 1;
        self.take_symbol(')').then_some(value)
    }
}

fn constant(word: &str) -> Option<f64> {
    use std::f64::consts;
    Some(match word {
        "pi" | "π" => consts::PI,
        "tau" | "τ" => consts::TAU,
        "e" => consts::E,
        "phi" | "φ" => (1.0 + 5f64.sqrt()) / 2.0,
        _ => return None,
    })
}

fn function(word: &str) -> Option<fn(f64) -> f64> {
    Some(match word {
        "sqrt" => f64::sqrt,
        "cbrt" => f64::cbrt,
        "sin" => f64::sin,
        "cos" => f64::cos,
        "tan" => f64::tan,
        "asin" => f64::asin,
        "acos" => f64::acos,
        "atan" => f64::atan,
        "ln" => f64::ln,
        "log" | "log10" => f64::log10,
        "log2" => f64::log2,
        "exp" => f64::exp,
        "abs" => f64::abs,
        "round" => f64::round,
        "floor" => f64::floor,
        "ceil" => f64::ceil,
        _ => return None,
    })
}

fn factorial(value: f64) -> Option<f64> {
    if !(0.0..=170.0).contains(&value) || value.fract() != 0.0 {
        return None;
    }
    Some((1..=value as u32).map(f64::from).product())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgen::Gen;

    fn show(input: &str) -> Option<String> {
        evaluate(input).map(|value| format_number(value, 12))
    }

    #[test]
    fn sums() {
        for (input, expected) in [
            ("2+2", "4"),
            ("2 + 2 =", "4"),
            ("2+3*4", "14"),
            ("(2+3)*4", "20"),
            ("2^3^2", "512"),
            ("-2^2", "-4"),
            ("2^-1", "0.5"),
            ("2**10", "1024"),
            ("0.1+0.2", "0.3"),
            ("1/3", "0.333333333333"),
            ("10 % 3", "1"),
            ("10%3", "1"),
            ("15% of 80", "12"),
            ("80 + 15%", "92"),
            ("80 - 10%", "72"),
            ("200 * 10%", "20"),
            ("25% off 80", "60"),
            ("sqrt(16) + 1", "5"),
            ("sqrt 16", "4"),
            ("√2 * √2", "2"),
            ("2pi", "6.28318530718"),
            ("2(3+4)", "14"),
            ("5!", "120"),
            ("1,000 * 3", "3000"),
            ("1,5 * 2", "3"),
            ("6 × 7", "42"),
            ("9 ÷ 3 − 1", "2"),
            ("1e3 + 1", "1001"),
            ("2^100", "1.2676506e30"),
            ("sin(pi)", "1.2246468e-16"),
            ("ln e", "1"),
            ("log2(8)", "3"),
        ] {
            assert_eq!(show(input).as_deref(), Some(expected), "{input}");
        }
    }

    #[test]
    fn plain_text_is_not_a_sum() {
        for input in [
            "",
            "42",
            "-5",
            "3.14",
            "50%",
            "pi",
            "e",
            "c++",
            "2024-12-29",
            "29/12/2026",
            "06-12345678",
            "covid-19",
            "1/0",
            "2 +",
            "(1+2",
            "1 2",
            "hello",
            "a+b",
            "5 of 3",
            "192.168.1.1",
            "0/0",
        ] {
            assert_eq!(show(input), None, "{input}");
        }
    }

    #[test]
    fn never_panics_or_overflows_the_stack() {
        let mut g = Gen::new(3);
        let parts = [
            "1", "2.5", "(", ")", "-", "+", "*", "/", "^", "%", "!", "sin", "of", "pi", " ", ",",
            "e", ".",
        ];
        for _ in 0..20_000 {
            if let Some(value) = evaluate(&g.text(&parts, 16)) {
                format_number(value, 12);
            }
        }
        assert_eq!(evaluate(&"(".repeat(250)), None);
        assert_eq!(evaluate(&"-".repeat(250)), None);
        assert_eq!(evaluate(&"sin ".repeat(64)), None);
    }
}
