//! Deterministic offline math expression evaluator and unit converter for the Command Bar.

use serde::{Deserialize, Serialize};

/// Evaluated calculator or unit-conversion result returned to the Command Bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalcResult {
    pub input: String,
    pub formatted: String,
    pub kind: String,
}

/// Attempts to evaluate `raw` as a unit conversion (`"100 c to f"`, `"2.5 gb in mb"`)
/// or mathematical expression (`"sqrt(144) * 3"`, `"(2 + 3)^2"`).
#[must_use]
pub fn evaluate_command_calc(raw: &str) -> Option<CalcResult> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 160 {
        return None;
    }

    if let Some(formatted) = try_unit_conversion(trimmed) {
        return Some(CalcResult {
            input: trimmed.to_owned(),
            formatted,
            kind: "unit".into(),
        });
    }

    // Require at least one operator, parenthesis, or math function so plain app names/numbers
    // like "2024" don't hijack app search results.
    let has_math_syntax = trimmed.contains(['+', '-', '*', '/', '^', '%', '(', ')'])
        || trimmed.to_ascii_lowercase().starts_with("sqrt")
        || trimmed.to_ascii_lowercase().starts_with("sin")
        || trimmed.to_ascii_lowercase().starts_with("cos")
        || trimmed.to_ascii_lowercase().starts_with("tan")
        || trimmed.to_ascii_lowercase().starts_with("log")
        || trimmed.to_ascii_lowercase().starts_with("ln")
        || trimmed.to_ascii_lowercase().starts_with("abs");
    if !has_math_syntax {
        return None;
    }

    let val = eval_math_expr(trimmed)?;
    if !val.is_finite() {
        return None;
    }

    Some(CalcResult {
        input: trimmed.to_owned(),
        formatted: format_number(val),
        kind: "math".into(),
    })
}

fn try_unit_conversion(input: &str) -> Option<String> {
    let lower = input.to_ascii_lowercase();
    let (left, right) = lower
        .split_once(" to ")
        .or_else(|| lower.split_once(" in "))?;
    let to_unit = right.trim();
    if to_unit.is_empty() || to_unit.contains(' ') {
        return None;
    }

    // Split numeric prefix + unit suffix (supports both `"100c"` and `"100 c"`).
    let left_trimmed = left.trim();
    let num_end = left_trimmed
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+'))
        .unwrap_or(left_trimmed.len());
    let num_str = left_trimmed[..num_end].trim();
    let from_unit = left_trimmed[num_end..].trim();
    if num_str.is_empty() || from_unit.is_empty() {
        return None;
    }
    let val: f64 = num_str.parse().ok()?;
    if !val.is_finite() {
        return None;
    }

    // Temperature
    if let Some((res, label)) = convert_temperature(val, from_unit, to_unit) {
        return Some(format!("{} {label}", format_number(res)));
    }

    // Linear factor tables
    for table in [
        LENGTH_UNITS,
        MASS_UNITS,
        DATA_UNITS,
        TIME_UNITS,
        VOLUME_UNITS,
    ] {
        if let (Some((_, f_from)), Some((label_to, f_to))) =
            (lookup_unit(table, from_unit), lookup_unit(table, to_unit))
        {
            let res = val * f_from / f_to;
            return Some(format!("{} {label_to}", format_number(res)));
        }
    }
    None
}

fn convert_temperature(val: f64, from: &str, to: &str) -> Option<(f64, &'static str)> {
    let c = match from {
        "c" | "°c" | "celsius" => val,
        "f" | "°f" | "fahrenheit" => (val - 32.0) * 5.0 / 9.0,
        "k" | "kelvin" => val - 273.15,
        _ => return None,
    };
    match to {
        "c" | "°c" | "celsius" => Some((c, "°C")),
        "f" | "°f" | "fahrenheit" => Some((c * 9.0 / 5.0 + 32.0, "°F")),
        "k" | "kelvin" => Some((c + 273.15, "K")),
        _ => None,
    }
}

type UnitEntry = (&'static [&'static str], &'static str, f64);

const LENGTH_UNITS: &[UnitEntry] = &[
    (&["mm", "millimeter", "millimeters"], "mm", 0.001),
    (&["cm", "centimeter", "centimeters"], "cm", 0.01),
    (&["m", "meter", "meters"], "m", 1.0),
    (&["km", "kilometer", "kilometers"], "km", 1000.0),
    (&["in", "inch", "inches"], "in", 0.0254),
    (&["ft", "foot", "feet"], "ft", 0.3048),
    (&["yd", "yard", "yards"], "yd", 0.9144),
    (&["mi", "mile", "miles"], "mi", 1609.344),
];

const MASS_UNITS: &[UnitEntry] = &[
    (&["mg", "milligram", "milligrams"], "mg", 0.001),
    (&["g", "gram", "grams"], "g", 1.0),
    (&["kg", "kilogram", "kilograms"], "kg", 1000.0),
    (&["oz", "ounce", "ounces"], "oz", 28.349_523_125),
    (&["lb", "lbs", "pound", "pounds"], "lb", 453.592_37),
];

const DATA_UNITS: &[UnitEntry] = &[
    (&["b", "byte", "bytes"], "B", 1.0),
    (&["kb", "kib"], "KB", 1024.0),
    (&["mb", "mib"], "MB", 1_048_576.0),
    (&["gb", "gib"], "GB", 1_073_741_824.0),
    (&["tb", "tib"], "TB", 1_099_511_627_776.0),
];

const TIME_UNITS: &[UnitEntry] = &[
    (&["ms", "millisecond", "milliseconds"], "ms", 0.001),
    (&["s", "sec", "secs", "second", "seconds"], "s", 1.0),
    (&["min", "mins", "minute", "minutes"], "min", 60.0),
    (&["h", "hr", "hrs", "hour", "hours"], "hr", 3600.0),
    (&["d", "day", "days"], "days", 86_400.0),
];

const VOLUME_UNITS: &[UnitEntry] = &[
    (&["ml", "milliliter", "milliliters"], "mL", 0.001),
    (&["l", "liter", "liters"], "L", 1.0),
    (&["cup", "cups"], "cups", 0.236_588_236_5),
    (&["gal", "gallon", "gallons"], "gal", 3.785_411_784),
];

fn lookup_unit(table: &[UnitEntry], token: &str) -> Option<(&'static str, f64)> {
    for &(aliases, label, factor) in table {
        if aliases.contains(&token) {
            return Some((label, factor));
        }
    }
    None
}

fn format_number(val: f64) -> String {
    if (val - val.round()).abs() < 1e-9 && val.abs() < 1e15 {
        format!("{}", val.round() as i64)
    } else {
        let s = format!("{val:.6}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

// -----------------------------------------------------------------------------
// Recursive-descent math expression parser (zero dependencies, zero unsafe)
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Num(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
    Comma,
}

fn tokenize(input: &str) -> Option<Vec<Token>> {
    let mut tokens = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if ch.is_ascii_digit() || ch == '.' {
            let start = i;
            let mut dots = 0;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                if bytes[i] == b'.' {
                    dots += 1;
                    if dots > 1 {
                        return None;
                    }
                }
                i += 1;
            }
            let num: f64 = input[start..i].parse().ok()?;
            tokens.push(Token::Num(num));
            continue;
        }
        if ch.is_ascii_alphabetic() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_alphanumeric() {
                i += 1;
            }
            tokens.push(Token::Ident(input[start..i].to_ascii_lowercase()));
            continue;
        }
        let tok = match ch {
            '+' => Token::Plus,
            '-' => Token::Minus,
            '*' | 'x' | 'X' => Token::Star,
            '/' => Token::Slash,
            '%' => Token::Percent,
            '^' => Token::Caret,
            '(' => Token::LParen,
            ')' => Token::RParen,
            ',' => Token::Comma,
            _ => return None,
        };
        tokens.push(tok);
        i += 1;
    }
    Some(tokens)
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    const MAX_DEPTH: usize = 32;

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<&Token> {
        let tok = self.tokens.get(self.pos);
        if tok.is_some() {
            self.pos += 1;
        }
        tok
    }

    fn parse_expr(&mut self) -> Option<f64> {
        if self.depth > Self::MAX_DEPTH {
            return None;
        }
        self.depth += 1;
        let mut lhs = self.parse_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Plus => {
                    self.next();
                    lhs += self.parse_term()?;
                }
                Token::Minus => {
                    self.next();
                    lhs -= self.parse_term()?;
                }
                _ => break,
            }
        }
        self.depth -= 1;
        Some(lhs)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut lhs = self.parse_power()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Star => {
                    self.next();
                    lhs *= self.parse_power()?;
                }
                Token::Slash => {
                    self.next();
                    let rhs = self.parse_power()?;
                    if rhs.abs() < 1e-15 {
                        return None;
                    }
                    lhs /= rhs;
                }
                Token::Percent => {
                    self.next();
                    let rhs = self.parse_power()?;
                    if rhs.abs() < 1e-15 {
                        return None;
                    }
                    lhs %= rhs;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_power(&mut self) -> Option<f64> {
        let base = self.parse_unary()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.next();
            let exp = self.parse_power()?;
            return Some(base.powf(exp));
        }
        Some(base)
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(Token::Plus) => {
                self.next();
                self.parse_unary()
            }
            Some(Token::Minus) => {
                self.next();
                Some(-self.parse_unary()?)
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        match self.next()?.clone() {
            Token::Num(n) => Some(n),
            Token::LParen => {
                let inner = self.parse_expr()?;
                if !matches!(self.next(), Some(Token::RParen)) {
                    return None;
                }
                Some(inner)
            }
            Token::Ident(name) => match name.as_str() {
                "pi" => Some(std::f64::consts::PI),
                "e" => Some(std::f64::consts::E),
                _ => {
                    if !matches!(self.next(), Some(Token::LParen)) {
                        return None;
                    }
                    let mut args = Vec::new();
                    args.push(self.parse_expr()?);
                    while matches!(self.peek(), Some(Token::Comma)) {
                        self.next();
                        args.push(self.parse_expr()?);
                    }
                    if !matches!(self.next(), Some(Token::RParen)) {
                        return None;
                    }
                    apply_fn(&name, &args)
                }
            },
            _ => None,
        }
    }
}

fn apply_fn(name: &str, args: &[f64]) -> Option<f64> {
    match (name, args) {
        ("sqrt", [x]) => (*x >= 0.0).then(|| x.sqrt()),
        ("abs", [x]) => Some(x.abs()),
        ("sin", [x]) => Some(x.sin()),
        ("cos", [x]) => Some(x.cos()),
        ("tan", [x]) => Some(x.tan()),
        ("ln", [x]) => (*x > 0.0).then(|| x.ln()),
        ("log" | "log10", [x]) => (*x > 0.0).then(|| x.log10()),
        ("round", [x]) => Some(x.round()),
        ("floor", [x]) => Some(x.floor()),
        ("ceil", [x]) => Some(x.ceil()),
        ("min", [a, b]) => Some(a.min(*b)),
        ("max", [a, b]) => Some(a.max(*b)),
        _ => None,
    }
}

fn eval_math_expr(input: &str) -> Option<f64> {
    let tokens = tokenize(input)?;
    if tokens.is_empty() {
        return None;
    }
    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
        depth: 0,
    };
    let val = parser.parse_expr()?;
    if parser.pos != tokens.len() {
        return None;
    }
    Some(val)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_arithmetic_and_functions() {
        assert_eq!(
            evaluate_command_calc("sqrt(144) * 3").map(|r| r.formatted),
            Some("36".into())
        );
        assert_eq!(
            evaluate_command_calc("(2 + 3) * 4^2").map(|r| r.formatted),
            Some("80".into())
        );
        assert_eq!(
            evaluate_command_calc("-10 + 25 / 5").map(|r| r.formatted),
            Some("-5".into())
        );
        assert_eq!(evaluate_command_calc("notepad"), None);
        assert_eq!(evaluate_command_calc("1 / 0"), None);
    }

    #[test]
    fn evaluates_temperature_and_unit_conversions() {
        assert_eq!(
            evaluate_command_calc("100 c to f").map(|r| r.formatted),
            Some("212 °F".into())
        );
        assert_eq!(
            evaluate_command_calc("2.5 gb to mb").map(|r| r.formatted),
            Some("2560 MB".into())
        );
        assert_eq!(
            evaluate_command_calc("10 km in m").map(|r| r.formatted),
            Some("10000 m".into())
        );
    }
}
