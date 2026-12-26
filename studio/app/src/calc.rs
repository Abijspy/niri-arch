//! The calculator: + - * / ^ % ! ( ), a few functions, and "ans" for the last result.
use crate::Res;

struct Reader<'a> {
    left: std::iter::Peekable<std::str::Chars<'a>>,
    ans: f64,
    depth: u32,
}
/// A number, and whether it was written as a percentage
type Part = (f64, bool);

impl Reader<'_> {
    fn next(&mut self) -> Option<char> {
        while self.left.peek().is_some_and(|c| c.is_whitespace()) {
            self.left.next();
        }
        self.left.peek().copied()
    }
    fn take(&mut self, any: &str) -> Option<char> {
        let c = self.next().filter(|c| any.contains(*c))?;
        self.left.next();
        Some(c)
    }
    fn sum(&mut self) -> Res<f64> {
        self.depth += 1;
        if self.depth > 100 {
            return Err("Too many brackets".into());
        }
        let (mut a, _) = self.product()?;
        while let Some(sign) = self.take("+-") {
            let (b, percent) = self.product()?;
            // 200 + 10% means 10% of the 200, as on any pocket calculator
            let b = if percent { a * b } else { b };
            a = if sign == '+' { a + b } else { a - b };
        }
        self.depth -= 1;
        Ok(a)
    }
    fn product(&mut self) -> Res<Part> {
        let (mut a, mut percent) = self.signed()?;
        loop {
            let divide = match self.take("*/") {
                Some(c) => c == '/',
                // 2(3+4) and 2pi
                None if self.next().is_some_and(|c| c == '(' || c.is_alphabetic()) => false,
                None => return Ok((a, percent)),
            };
            let (b, _) = self.signed()?;
            if divide && b == 0.0 {
                return Err("Can't divide by zero".into());
            }
            a = if divide { a / b } else { a * b };
            percent = false;
        }
    }
    fn signed(&mut self) -> Res<Part> {
        self.depth += 1;
        if self.depth > 100 {
            return Err("Too many signs".into());
        }
        let out = match self.take("+-") {
            Some('-') => self.signed().map(|(n, p)| (-n, p)),
            Some(_) => self.signed(),
            None => self.power(),
        };
        self.depth -= 1;
        out
    }
    fn power(&mut self) -> Res<Part> {
        let (base, percent) = self.end()?;
        if self.take("^").is_some() {
            return Ok((base.powf(self.signed()?.0), false)); // 2^3^2 is 2^9, -2^2 is -4
        }
        Ok((base, percent))
    }
    fn end(&mut self) -> Res<Part> {
        let mut n = self.one()?;
        let mut percent = false;
        while let Some(c) = self.take("!%") {
            if c == '%' {
                n /= 100.0;
                percent = true;
            } else if n < 0.0 || n.fract() != 0.0 || n > 170.0 {
                return Err("! needs a whole number up to 170".into());
            } else {
                n = (1..=n as u32).map(f64::from).product();
            }
        }
        Ok((n, percent))
    }
    fn one(&mut self) -> Res<f64> {
        let Some(c) = self.next() else { return Err("Something is missing at the end".into()) };
        if self.take("(").is_some() {
            let n = self.sum()?;
            if self.next().is_some() && self.take(")").is_none() {
                return Err("A bracket isn't closed".into());
            }
            return Ok(n); // a missing last bracket is fine
        }
        let mut word = String::new();
        if c.is_ascii_digit() || c == '.' {
            // Commas only group digits: 1,00,000
            while let Some(c) = self.left.next_if(|c| c.is_ascii_digit() || ".,".contains(*c)) {
                if c != ',' {
                    word.push(c);
                }
            }
            return word.parse().map_err(|_| format!("“{word}” isn't a number"));
        }
        while let Some(c) = self.left.next_if(|c| c.is_alphabetic()) {
            word.extend(c.to_lowercase());
        }
        if word.is_empty() {
            return Err(format!("“{c}” doesn't belong here"));
        }
        match word.as_str() {
            "pi" | "π" => return Ok(std::f64::consts::PI),
            "e" => return Ok(std::f64::consts::E),
            "ans" => return Ok(self.ans),
            "sqrt" | "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "ln" | "log" | "abs" | "round" | "floor" | "ceil" => {}
            _ => return Err(format!("“{word}” isn't a function I know")),
        }
        self.depth += 1;
        if self.depth > 100 {
            return Err("Too many functions".into());
        }
        let x = self.end()?.0; // sqrt 9 and sqrt(9)
        self.depth -= 1;
        let exact = |n: f64| if n.abs() < 1e-15 { 0.0 } else { n };
        let n = match word.as_str() {
            "sqrt" => x.sqrt(),
            "sin" => exact(x.to_radians().sin()),
            "cos" => exact(x.to_radians().cos()),
            "tan" if (x.abs() % 180.0 - 90.0).abs() < 1e-12 => f64::NAN,
            "tan" => exact(x.to_radians().tan()),
            "asin" => x.asin().to_degrees(),
            "acos" => x.acos().to_degrees(),
            "atan" => x.atan().to_degrees(),
            "ln" => x.ln(),
            "log" => x.log10(),
            "abs" => x.abs(),
            "round" => x.round(),
            "floor" => x.floor(),
            _ => x.ceil(),
        };
        if n.is_finite() { Ok(n) } else { Err(format!("{word} has no result for {}", show(x))) }
    }
}

pub fn work_out(text: &str, ans: f64) -> Res<f64> {
    let plain: String = text.replace("**", "^").chars().map(|c| match c { '×' | '·' => '*', '÷' | ':' => '/', '−' | '–' => '-', '[' | '{' => '(', ']' | '}' => ')', c => c }).collect::<String>().replace('√', "sqrt ").replace('²', "^2").replace('³', "^3");
    let mut r = Reader { left: plain.trim().trim_end_matches('=').chars().peekable(), ans, depth: 0 };
    let n = r.sum()?;
    match r.next() {
        Some(')') => Err("There is one “)” too many".into()),
        Some(c) => Err(format!("“{c}” doesn't belong here")),
        None if !n.is_finite() => Err("The result is too large".into()),
        None => Ok(n),
    }
}
/// Without the small errors of binary numbers: 0.1 + 0.2 is 0.3
pub fn show(n: f64) -> String {
    if n == 0.0 {
        return "0".into();
    }
    let size = n.abs().log10().floor() as i32;
    if !(-7..15).contains(&size) {
        let text = format!("{n:.11e}");
        let (digits, power) = text.split_once('e').unwrap_or((&text, "0"));
        return format!("{}×10^{power}", digits.trim_end_matches('0').trim_end_matches('.'));
    }
    let text = format!("{n:.*}", (13 - size).clamp(0, 20) as usize);
    let text = if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.') } else { &text };
    if text == "-0" { "0".into() } else { text.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums() {
        for (text, want) in [
            ("2+3*4", "14"), ("(2+3)*4", "20"), ("2^3^2", "512"), ("-2^2", "-4"), ("2^-1", "0.5"), ("10/4", "2.5"), ("0.1+0.2", "0.3"), ("1/3", "0.33333333333333"),
            ("200+10%", "220"), ("200-10%", "180"), ("200*10%", "20"), ("50%", "0.5"), ("10%+10%", "0.11"), ("5!", "120"), ("1,00,000 × 2", "200000"), ("2(3+4)", "14"), ("2pi", "6.2831853071796"),
            ("sqrt 16 + 1", "5"), ("√(9)", "3"), ("sin 30", "0.5"), ("cos(90)", "0"), ("tan 45", "1"), ("log 1000", "3"), ("ans*2", "14"), ("(1+2", "3"), ("3 = ", "3"), ("--3", "3"), (".5+.5", "1"),
            ("1.5×10^20", "1.5×10^20"), ("10^20", "1×10^20"), ("1/10^9", "1×10^-9"), ("999999999*999", "998999999001"), ("5²", "25"), ("7−2", "5"), ("round(2.5)", "3"), ("2 sqrt 4", "4"),
        ] {
            assert_eq!(work_out(text, 7.0).map(show), Ok(want.to_owned()), "{text}");
        }
    }

    #[test]
    fn mistakes() {
        for text in ["", "1/0", "2+", "2 3", "1..2", "abc", "sqrt(-1)", "tan 90", "3)", "171!", "2.5!", "10^400", "@", "ln 0", "(", "()"] {
            assert!(work_out(text, 0.0).is_err(), "{text}");
        }
        for deep in ["(", "-", "sqrt ", "2^", "2^-("] {
            assert!(work_out(&deep.repeat(50_000), 0.0).is_err());
        }
    }
}
