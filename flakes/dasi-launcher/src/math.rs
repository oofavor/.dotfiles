/// Tight heuristic matching Launcher.qml: avoids hijacking "3d printer" or "2026 notes".
pub fn looks_like_math(arg: &str) -> bool {
    let s = arg.trim();
    if s.len() < 2 {
        return false;
    }
    let bytes = s.as_bytes();
    let first = bytes[0] as char;
    let starts_expr = first.is_ascii_digit() || matches!(first, '-' | '(' | '.');

    if starts_expr && s[1..].chars().any(|c| matches!(c, '+' | '*' | '/' | '^' | '%' | '=')) {
        return true;
    }
    if starts_expr && has_digit_minus_digit(s) {
        return true;
    }
    if looks_like_unit_conversion(s) {
        return true;
    }
    let lower = s.to_lowercase();
    for prefix in [
        "sqrt", "sin", "cos", "tan", "log", "ln", "abs", "ceil", "floor", "round", "0x", "0b",
    ] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if prefix.starts_with("0") {
                if !rest.is_empty() && rest.chars().any(|c| c.is_whitespace() || "+-*/^%()".contains(c)) {
                    return true;
                }
                if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_hexdigit()) {
                    return true;
                }
            } else if rest.starts_with('(') || rest.starts_with(' ') {
                return true;
            }
        }
    }
    false
}

fn has_digit_minus_digit(s: &str) -> bool {
    let chars: Vec<char> = s.chars().collect();
    for i in 1..chars.len().saturating_sub(1) {
        if chars[i] == '-' {
            let left = chars[..i].iter().rev().find(|c| !c.is_whitespace());
            let right = chars[i + 1..].iter().find(|c| !c.is_whitespace());
            if matches!(left, Some(c) if c.is_ascii_digit() || *c == ')')
                && matches!(right, Some(c) if c.is_ascii_digit() || *c == '(' || *c == '.')
            {
                return true;
            }
        }
    }
    false
}

fn looks_like_unit_conversion(s: &str) -> bool {
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() == 4 {
        let num_ok = parts[0].parse::<f64>().is_ok();
        let unit1_ok = parts[1].chars().all(|c| c.is_alphabetic() || "%€$£¥".contains(c));
        let prep_ok = parts[2].eq_ignore_ascii_case("to") || parts[2].eq_ignore_ascii_case("in");
        let unit2_ok = parts[3].chars().all(|c| c.is_alphabetic() || "%€$£¥".contains(c));
        return num_ok && unit1_ok && prep_ok && unit2_ok;
    }
    if parts.len() == 3 {
        let split_at = parts[0]
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(0);
        if split_at > 0 && split_at < parts[0].len() {
            let num_ok = parts[0][..split_at].parse::<f64>().is_ok();
            let unit1_ok = parts[0][split_at..]
                .chars()
                .all(|c| c.is_alphabetic() || "%€$£¥".contains(c));
            let prep_ok =
                parts[1].eq_ignore_ascii_case("to") || parts[1].eq_ignore_ascii_case("in");
            let unit2_ok = parts[2].chars().all(|c| c.is_alphabetic() || "%€$£¥".contains(c));
            return num_ok && unit1_ok && prep_ok && unit2_ok;
        }
    }
    false
}

/// Instant (<0.02 ms) native math evaluator for standard arithmetic, hex/bin, and math functions.
/// Returns `None` for unit/currency conversions so `qalc` handles them asynchronously.
pub fn eval_fast(expr: &str) -> Option<String> {
    let s = expr.trim();
    if s.is_empty() {
        return None;
    }
    let mut p = Parser::new(s);
    let val = p.parse_expr()?;
    p.skip_ws();
    if p.pos != p.src.len() || !val.is_finite() {
        return None;
    }
    Some(format_number(val))
}

fn format_number(v: f64) -> String {
    if v != 0.0 && v.abs() < 1e-9 { return v.to_string(); }
    if (v - v.round()).abs() < 1e-11 && v.abs() < 1e15 {
        return format!("{}", v.round() as i64);
    }
    let formatted = format!("{:.10}", v);
    let trimmed = formatted.trim_end_matches('0').trim_end_matches('.');
    if trimmed == "-0" {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn eval_qalc(qalc_bin: &str, expr: &str) -> Option<String> {
    let out = crate::system::output(qalc_bin, &["-t", expr]).ok()?;
    let res = String::from_utf8_lossy(&out).trim().to_string();
    if res.is_empty() || res.to_lowercase().starts_with("error:") {
        return None;
    }
    Some(res)
}

struct Parser<'a> {
    src: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            src: s.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.src.len() && self.src[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.src.get(self.pos).copied()
    }

    fn parse_expr(&mut self) -> Option<f64> {
        let mut lhs = self.parse_term()?;
        while let Some(op) = self.peek() {
            match op {
                b'+' => {
                    self.pos += 1;
                    lhs += self.parse_term()?;
                }
                b'-' => {
                    self.pos += 1;
                    lhs -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut lhs = self.parse_unary()?;
        while let Some(op) = self.peek() {
            match op {
                b'*' => {
                    self.pos += 1;
                    lhs *= self.parse_unary()?;
                }
                b'/' => {
                    self.pos += 1;
                    let rhs = self.parse_unary()?;
                    if rhs == 0.0 {
                        return None;
                    }
                    lhs /= rhs;
                }
                b'%' => {
                    self.pos += 1;
                    let rhs = self.parse_unary()?;
                    if rhs == 0.0 {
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
        let base = self.parse_primary()?;
        if self.peek() == Some(b'^') {
            self.pos += 1;
            let exp = self.parse_unary()?;
            return Some(base.powf(exp));
        }
        Some(base)
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek()? {
            b'-' => {
                self.pos += 1;
                Some(-self.parse_unary()?)
            }
            b'+' => {
                self.pos += 1;
                self.parse_unary()
            }
            _ => self.parse_power(),
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        let ch = self.peek()?;
        if ch == b'(' {
            self.pos += 1;
            let v = self.parse_expr()?;
            if self.peek() != Some(b')') {
                return None;
            }
            self.pos += 1;
            return Some(v);
        }
        if ch.is_ascii_digit() || ch == b'.' {
            return self.parse_number();
        }
        if ch.is_ascii_alphabetic() {
            let start = self.pos;
            while self.pos < self.src.len() && self.src[self.pos].is_ascii_alphanumeric() {
                self.pos += 1;
            }
            let ident = std::str::from_utf8(&self.src[start..self.pos])
                .ok()?
                .to_lowercase();
            if self.peek() == Some(b'(') {
                self.pos += 1;
                let arg = self.parse_expr()?;
                if self.peek() != Some(b')') {
                    return None;
                }
                self.pos += 1;
                return match ident.as_str() {
                    "sqrt" => Some(arg.sqrt()),
                    "sin" => Some(arg.sin()),
                    "cos" => Some(arg.cos()),
                    "tan" => Some(arg.tan()),
                    "log" | "log10" => Some(arg.log10()),
                    "ln" => Some(arg.ln()),
                    "abs" => Some(arg.abs()),
                    "ceil" => Some(arg.ceil()),
                    "floor" => Some(arg.floor()),
                    "round" => Some(arg.round()),
                    _ => None,
                };
            }
            return match ident.as_str() {
                "pi" => Some(std::f64::consts::PI),
                "e" => Some(std::f64::consts::E),
                _ => None,
            };
        }
        None
    }

    fn parse_number(&mut self) -> Option<f64> {
        let start = self.pos;
        if self.src.get(self.pos..self.pos + 2) == Some(b"0x")
            || self.src.get(self.pos..self.pos + 2) == Some(b"0X")
        {
            self.pos += 2;
            let hex_start = self.pos;
            while self.pos < self.src.len() && self.src[self.pos].is_ascii_hexdigit() {
                self.pos += 1;
            }
            let s = std::str::from_utf8(&self.src[hex_start..self.pos]).ok()?;
            return u64::from_str_radix(s, 16).ok().map(|n| n as f64);
        }
        if self.src.get(self.pos..self.pos + 2) == Some(b"0b")
            || self.src.get(self.pos..self.pos + 2) == Some(b"0B")
        {
            self.pos += 2;
            let bin_start = self.pos;
            while self.pos < self.src.len() && matches!(self.src[self.pos], b'0' | b'1') {
                self.pos += 1;
            }
            let s = std::str::from_utf8(&self.src[bin_start..self.pos]).ok()?;
            return u64::from_str_radix(s, 2).ok().map(|n| n as f64);
        }
        while self.pos < self.src.len()
            && (self.src[self.pos].is_ascii_digit() || self.src[self.pos] == b'.')
        {
            self.pos += 1;
        }
        let s = std::str::from_utf8(&self.src[start..self.pos]).ok()?;
        s.parse::<f64>().ok()
    }
}

#[test]
fn signed_powers_and_small_results() {
    for (expr, expected) in [("-2^2", "-4"), ("(-2)^2", "4"), ("2^-2", "0.25"),
        ("2^3^2", "512"), ("1/1000000000000", "0.000000000001")] {
        assert_eq!(eval_fast(expr).as_deref(), Some(expected), "{expr}");
    }
}
