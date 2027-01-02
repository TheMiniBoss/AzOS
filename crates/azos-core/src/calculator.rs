//! The calculator: reads a calculation as it is written, and keeps its fractions exact.

/// Longer than this is not a calculation but something pasted.
const LONGEST: usize = 500;

/// The most parentheses and signs inside one another: each takes some of the stack.
const DEEPEST: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrong {
    /// Something is missing at the end.
    Unfinished,
    Unreadable,
    ByZero,
    /// Such as the square root of -1.
    NoNumber,
    TooLarge,
}

impl Wrong {
    pub fn words(self) -> &'static str {
        match self {
            Wrong::Unfinished => "Something is missing",
            Wrong::Unreadable => "This is not a calculation",
            Wrong::ByZero => "A number cannot be divided by zero",
            Wrong::NoNumber => "There is no such number",
            Wrong::TooLarge => "The result is too large",
        }
    }
}

type Result<T> = std::result::Result<T, Wrong>;

/// A number: a fraction as long as it holds, so that 0.1 + 0.2 - 0.3 is 0.
#[derive(Debug, Clone, Copy)]
enum Number {
    /// Above and below the line, without a common divisor; below is positive.
    Exact(i128, i128),
    Near(f64),
}

use Number::{Exact, Near};

fn divisor(a: u128, b: u128) -> u128 {
    if b == 0 { a } else { divisor(b, a % b) }
}

impl Number {
    fn exact(above: i128, below: i128) -> Option<Number> {
        let by = i128::try_from(divisor(above.unsigned_abs(), below.unsigned_abs())).ok()?;
        let sign = if below < 0 { -1 } else { 1 };
        Some(Exact(
            (above / by).checked_mul(sign)?,
            (below / by).checked_mul(sign)?,
        ))
    }

    fn near(self) -> f64 {
        match self {
            Exact(above, below) => above as f64 / below as f64,
            Near(x) => x,
        }
    }

    /// The exact way when both are and the result holds, or else the near one.
    fn with(
        self,
        other: Number,
        exact: impl Fn((i128, i128), (i128, i128)) -> Option<(i128, i128)>,
        near: impl Fn(f64, f64) -> f64,
    ) -> Result<Number> {
        if let (Exact(a, b), Exact(c, d)) = (self, other)
            && let Some(exact) = exact((a, b), (c, d)).and_then(|(a, b)| Number::exact(a, b))
        {
            return Ok(exact);
        }
        Near(near(self.near(), other.near())).checked()
    }

    fn checked(self) -> Result<Number> {
        match self {
            Near(x) if x.is_nan() => Err(Wrong::NoNumber),
            Near(x) if x.is_infinite() => Err(Wrong::TooLarge),
            _ => Ok(self),
        }
    }

    fn add(self, other: Number) -> Result<Number> {
        let exact = |(a, b): (i128, i128), (c, d): (i128, i128)| {
            let above = a.checked_mul(d)?.checked_add(c.checked_mul(b)?)?;
            Some((above, b.checked_mul(d)?))
        };
        self.with(other, exact, |a, b| a + b)
    }

    fn minus(self) -> Number {
        match self {
            // The numbers read are far from the smallest one, which has no opposite.
            Exact(above, below) => above
                .checked_neg()
                .map_or(Near(-self.near()), |a| Exact(a, below)),
            Near(x) => Near(-x),
        }
    }

    fn times(self, other: Number) -> Result<Number> {
        let exact = |(a, b): (i128, i128), (c, d): (i128, i128)| Some((a.checked_mul(c)?, b.checked_mul(d)?));
        self.with(other, exact, |a, b| a * b)
    }

    fn over(self, other: Number) -> Result<Number> {
        if other.near() == 0.0 {
            return Err(Wrong::ByZero);
        }
        let exact = |(a, b): (i128, i128), (c, d): (i128, i128)| Some((a.checked_mul(d)?, b.checked_mul(c)?));
        self.with(other, exact, |a, b| a / b)
    }

    fn power(self, other: Number) -> Result<Number> {
        if let (Exact(a, b), Exact(n, 1)) = (self, other)
            && let Ok(times) = u32::try_from(n.unsigned_abs())
        {
            if a == 0 && n < 0 {
                return Err(Wrong::ByZero);
            }
            let (a, b) = if n < 0 { (b, a) } else { (a, b) };
            let exact = a.checked_pow(times).zip(b.checked_pow(times));
            if let Some(exact) = exact.and_then(|(a, b)| Number::exact(a, b)) {
                return Ok(exact);
            }
        }
        Near(self.near().powf(other.near())).checked()
    }

    fn root(self) -> Result<Number> {
        if let Exact(above, below) = self
            && above >= 0
            && above.isqrt().pow(2) == above
            && below.isqrt().pow(2) == below
        {
            return Ok(Exact(above.isqrt(), below.isqrt()));
        }
        Near(self.near().sqrt()).checked()
    }

    /// As one writes it, and as [`result`] reads it again.
    fn words(self) -> String {
        if let Exact(whole, 1) = self
            && whole.unsigned_abs() < 10_u128.pow(18)
        {
            return whole.to_string();
        }
        // The last digits of a near number are not right.
        let x: f64 = format!("{:.14e}", self.near()).parse().unwrap_or(0.0);
        match x.abs() {
            0.0 => "0".into(),
            1e-7..1e18 => x.to_string(),
            _ => format!("{x:e}"),
        }
    }
}

/// What a calculation makes. What is open at the end closes by itself.
pub fn result(text: &str) -> Result<String> {
    if text.len() > LONGEST {
        return Err(Wrong::Unreadable);
    }
    let letters: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).map(sign).collect();
    let mut reader = Reader {
        letters,
        at: 0,
        depth: 0,
    };
    let made = reader.sum()?;
    match reader.peek() {
        None => Ok(made.words()),
        Some(_) => Err(Wrong::Unreadable),
    }
}

/// The signs of the calculator for those of the keyboard.
fn sign(letter: char) -> char {
    match letter {
        '*' => '×',
        '/' | ':' => '÷',
        '−' | '–' => '-',
        ',' => '.',
        _ => letter,
    }
}

struct Reader {
    letters: Vec<char>,
    at: usize,
    depth: usize,
}

impl Reader {
    fn peek(&self) -> Option<char> {
        self.letters.get(self.at).copied()
    }

    fn take(&mut self, letter: char) -> bool {
        let there = self.peek() == Some(letter);
        self.at += usize::from(there);
        there
    }

    fn sum(&mut self) -> Result<Number> {
        let mut made = self.product()?.0;
        loop {
            let less = match self.peek() {
                Some('+') => false,
                Some('-') => true,
                _ => return Ok(made),
            };
            self.at += 1;
            let (mut part, percent) = self.product()?;
            if percent {
                // 50 + 10% is 55.
                part = made.times(part)?;
            }
            made = made.add(if less { part.minus() } else { part })?;
        }
    }

    /// And whether it is only a percentage.
    fn product(&mut self) -> Result<(Number, bool)> {
        let (mut made, mut percent) = self.signed()?;
        loop {
            made = match self.peek() {
                Some('×') => {
                    self.at += 1;
                    made.times(self.signed()?.0)?
                }
                Some('÷') => {
                    self.at += 1;
                    made.over(self.signed()?.0)?
                }
                // 2(3 + 4)
                Some('(' | '√' | 'π') => made.times(self.signed()?.0)?,
                _ => return Ok((made, percent)),
            };
            percent = false;
        }
    }

    fn signed(&mut self) -> Result<(Number, bool)> {
        if self.depth == DEEPEST {
            return Err(Wrong::Unreadable);
        }
        self.depth += 1;
        let signed = self.signed_inside();
        self.depth -= 1;
        signed
    }

    fn signed_inside(&mut self) -> Result<(Number, bool)> {
        if self.take('-') {
            let (number, percent) = self.signed()?;
            return Ok((number.minus(), percent));
        }
        if self.take('+') {
            return self.signed();
        }
        let (number, percent) = self.marked()?;
        if self.take('^') {
            return Ok((number.power(self.signed()?.0)?, false));
        }
        Ok((number, percent))
    }

    fn marked(&mut self) -> Result<(Number, bool)> {
        let (mut number, mut percent) = (self.one()?, false);
        loop {
            if self.take('²') {
                number = number.times(number)?;
                percent = false;
            } else if self.take('%') {
                number = number.over(Exact(100, 1))?;
                percent = true;
            } else {
                return Ok((number, percent));
            }
        }
    }

    fn one(&mut self) -> Result<Number> {
        let Some(letter) = self.peek() else {
            return Err(Wrong::Unfinished);
        };
        match letter {
            '(' => {
                self.at += 1;
                let inside = self.sum()?;
                if self.peek().is_some() && !self.take(')') {
                    return Err(Wrong::Unreadable);
                }
                Ok(inside)
            }
            '√' => {
                self.at += 1;
                self.one()?.root()
            }
            'π' => {
                self.at += 1;
                Ok(Near(std::f64::consts::PI))
            }
            '0'..='9' | '.' => self.number(),
            _ => Err(Wrong::Unreadable),
        }
    }

    fn digits(&mut self) -> String {
        let from = self.at;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.at += 1;
        }
        self.letters[from..self.at].iter().collect()
    }

    fn number(&mut self) -> Result<Number> {
        let whole = self.digits();
        let part = if self.take('.') {
            self.digits()
        } else {
            String::new()
        };
        if whole.is_empty() && part.is_empty() {
            return Err(Wrong::Unfinished);
        }
        let mut tens = 0;
        if self.take('e') {
            let less = self.take('-');
            let _ = !less && self.take('+');
            let digits = self.digits();
            if digits.is_empty() {
                return Err(Wrong::Unfinished);
            }
            tens = digits.parse::<i32>().unwrap_or(i32::MAX).min(9999) * if less { -1 } else { 1 };
        }
        // The point moves to the right of the digits.
        let moved = tens - part.len() as i32;
        let power = 10_i128.checked_pow(moved.unsigned_abs());
        let exact = format!("{whole}{part}").parse::<i128>().ok().zip(power);
        let exact = exact.and_then(|(digits, power)| match moved {
            0.. => Number::exact(digits.checked_mul(power)?, 1),
            _ => Number::exact(digits, power),
        });
        match exact {
            Some(exact) => Ok(exact),
            None => Near(format!("{whole}.{part}e{tens}").parse().unwrap_or(f64::NAN)).checked(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates() {
        let all = [
            ("2+3×4", "14"),
            ("(2+3)×4", "20"),
            ("10-2-3", "5"),
            ("100÷10÷2", "5"),
            ("-3²", "-9"),
            ("(-3)²", "9"),
            ("2^3^2", "512"),
            ("2^-1", "0.5"),
            ("2×-3", "-6"),
            ("2(3+4)", "14"),
            ("(1+1)(2+2)", "8"),
            ("√16", "4"),
            ("2√9", "6"),
            ("√2", "1.4142135623731"),
            ("2π", "6.28318530717959"),
            ("1 000 + 1", "1001"),
            ("2*3/4,5", "1.33333333333333"),
            ("2−1", "1"),
            (".5+5.", "5.5"),
            ("1÷3", "0.333333333333333"),
            ("2^0.5×2^0.5", "2"),
            ("(2+3", "5"),
        ];
        for (text, made) in all {
            assert_eq!(result(text).as_deref(), Ok(made), "{text}");
        }
    }

    #[test]
    fn keeps_fractions_exact() {
        let all = [
            ("0.1+0.2-0.3", "0"),
            ("0.3-0.1×3", "0"),
            ("1÷3×3", "1"),
            ("4.35×100", "435"),
            ("999999999999999+1", "1000000000000000"),
        ];
        for (text, made) in all {
            assert_eq!(result(text).as_deref(), Ok(made), "{text}");
        }
    }

    #[test]
    fn percentages() {
        let all = [
            ("50+10%", "55"),
            ("50-10%", "45"),
            ("50×10%", "5"),
            ("10%", "0.1"),
            ("20+50×10%", "25"),
            ("200-25%+10", "160"),
        ];
        for (text, made) in all {
            assert_eq!(result(text).as_deref(), Ok(made), "{text}");
        }
    }

    #[test]
    fn large_and_small_numbers_are_read_again() {
        let all = [
            ("10^30", "1e30"),
            ("1e30×2", "2e30"),
            ("1÷10^9", "1e-9"),
            ("1e-9×2", "2e-9"),
            ("2^200", "1.60693804425899e60"),
        ];
        for (text, made) in all {
            assert_eq!(result(text).as_deref(), Ok(made), "{text}");
            assert_eq!(result(made).as_deref(), Ok(made));
        }
    }

    #[test]
    fn says_what_is_wrong() {
        let all = [
            ("", Wrong::Unfinished),
            ("2+", Wrong::Unfinished),
            ("(", Wrong::Unfinished),
            (".", Wrong::Unfinished),
            ("1e", Wrong::Unfinished),
            ("1÷0", Wrong::ByZero),
            ("1÷(2-2)", Wrong::ByZero),
            ("0^-1", Wrong::ByZero),
            ("√-1", Wrong::Unreadable),
            ("√(-1)", Wrong::NoNumber),
            ("10^999", Wrong::TooLarge),
            ("1e9999", Wrong::TooLarge),
            ("1.2.3", Wrong::Unreadable),
            ("2)", Wrong::Unreadable),
            ("hello", Wrong::Unreadable),
            ("2 apples", Wrong::Unreadable),
        ];
        for (text, wrong) in all {
            assert_eq!(result(text), Err(wrong), "{text}");
        }
        assert_eq!(result(&"(".repeat(LONGEST + 1)), Err(Wrong::Unreadable));
        assert_eq!(result(&"(".repeat(LONGEST)), Err(Wrong::Unreadable));
        assert_eq!(
            result(&format!("{}1", "(".repeat(DEEPEST - 1))).as_deref(),
            Ok("1")
        );
        assert!(result(&"√".repeat(LONGEST / 3)).is_err());
    }
}
