//! Sums typed into search: `12*(3+4)`, `2^10`, `15% * 2400`, `1,200/3`.

/// The answer, or None when the text is not a sum. A lone number is not a sum.
pub fn eval(text: &str) -> Option<f64> {
    if text.len() > 200 || !text.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut p = Parser { s: text.as_bytes(), i: 0, ops: 0, depth: 0 };
    let v = p.sum()?;
    p.space();
    (p.i == p.s.len() && p.ops > 0 && v.is_finite()).then_some(v)
}

/// The answer as people write it: no trailing zeros, no floating point dust.
pub fn show(v: f64) -> String {
    if v != 0.0 && (v.abs() >= 1e15 || v.abs() < 1e-9) {
        return format!("{v:e}");
    }
    let s = format!("{v:.10}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    ops: u32,
    depth: u32,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self.s.get(self.i) == Some(&b' ') {
            self.i += 1;
        }
    }
    fn take(&mut self, c: u8) -> bool {
        self.space();
        let yes = self.s.get(self.i) == Some(&c);
        self.i += yes as usize;
        yes
    }
    fn op(&mut self, c: u8) -> bool {
        let yes = self.take(c);
        self.ops += yes as u32;
        yes
    }
    fn sum(&mut self) -> Option<f64> {
        let mut v = self.product()?;
        loop {
            if self.op(b'+') {
                v += self.product()?;
            } else if self.op(b'-') {
                v -= self.product()?;
            } else {
                return Some(v);
            }
        }
    }
    fn product(&mut self) -> Option<f64> {
        let mut v = self.sign()?;
        loop {
            if self.op(b'*') || self.op(b'x') {
                v *= self.sign()?;
            } else if self.op(b'/') {
                v /= self.sign()?;
            } else {
                return Some(v);
            }
        }
    }
    fn sign(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > 100 {
            return None;
        }
        let v = if self.take(b'-') { self.sign().map(|v| -v) } else { self.power() };
        self.depth -= 1;
        v
    }
    fn power(&mut self) -> Option<f64> {
        let mut base = self.atom()?;
        while self.op(b'%') {
            base /= 100.0;
        }
        if self.op(b'^') {
            Some(base.powf(self.sign()?))
        } else {
            Some(base)
        }
    }
    fn atom(&mut self) -> Option<f64> {
        if self.take(b'(') {
            let v = self.sum()?;
            return self.take(b')').then_some(v);
        }
        let start = self.i;
        while matches!(self.s.get(self.i), Some(b'0'..=b'9' | b'.' | b',')) {
            self.i += 1;
        }
        let digits: String =
            self.s[start..self.i].iter().filter(|&&b| b != b',').map(|&b| b as char).collect();
        digits.parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(t: &str) -> Option<String> {
        eval(t).map(show)
    }

    #[test]
    fn sums() {
        assert_eq!(s("2+3*4").as_deref(), Some("14"));
        assert_eq!(s("12*(3+4)").as_deref(), Some("84"));
        assert_eq!(s("2^3^2").as_deref(), Some("512"));
        assert_eq!(s("-2^2").as_deref(), Some("-4"));
        assert_eq!(s("0.1+0.2").as_deref(), Some("0.3"));
        assert_eq!(s("15% * 2400").as_deref(), Some("360"));
        assert_eq!(s("1,20,000 / 12").as_deref(), Some("10000"));
    }

    #[test]
    fn things_that_are_not_sums() {
        for t in ["", "42", "chrome", "7zip", "2+", "(1+2", "1/0", "c++", "3 4", "1..2+1", "2+é"] {
            assert_eq!(s(t), None, "{t}");
        }
    }

    #[test]
    fn hostile_nesting_does_not_overflow_the_stack() {
        assert_eq!(s(&("(".repeat(190) + "1+1")), None);
        assert_eq!(s(&("-".repeat(190) + "1")), None);
    }
}
