//! Timers, as one types them: `timer 5`, `10 min timer`, `timer 1h 30m`.

/// Seconds, if this asks for a timer. A number alone counts minutes.
pub fn parse(text: &str) -> Option<u32> {
    let text = text.trim().to_lowercase();
    let rest = text.strip_prefix("timer").or_else(|| text.strip_suffix("timer"))?;
    let (mut all, mut number, mut unit) = (0u64, String::new(), String::new());
    let mut any = false;
    let mut add = |number: &mut String, unit: &mut String| -> Option<()> {
        if number.is_empty() {
            return unit.is_empty().then_some(());
        }
        let n: f64 = number.parse().ok()?;
        let each = match unit.as_str() {
            "" | "m" | "min" | "mins" | "minute" | "minutes" => 60.0,
            "s" | "sec" | "secs" | "second" | "seconds" => 1.0,
            "h" | "hr" | "hrs" | "hour" | "hours" => 3600.0,
            _ => return None,
        };
        all = all.saturating_add((n * each) as u64);
        any = true;
        number.clear();
        unit.clear();
        Some(())
    };
    for c in rest.chars() {
        match c {
            '0'..='9' | '.' => {
                if !unit.is_empty() {
                    add(&mut number, &mut unit)?;
                }
                number.push(c);
            }
            c if c.is_alphabetic() => unit.push(c),
            c if c.is_whitespace() => {}
            _ => return None,
        }
    }
    add(&mut number, &mut unit)?;
    (any && (1..=24 * 3600).contains(&all)).then_some(all as u32)
}

/// `4:05`, or `1:04:05` from an hour on.
pub fn show(seconds: u32) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn understands_what_people_type() {
        for (text, want) in [
            ("timer 5", 300),
            ("10 min timer", 600),
            ("Timer 1h 30m", 5400),
            ("timer 90s", 90),
            ("timer 1.5 hours", 5400),
        ] {
            assert_eq!(parse(text), Some(want), "{text}");
        }
        for text in ["timer", "time", "5", "timer x", "timer 0", "timer 3 apples", "timer 99h", "timer 1.2.3"]
        {
            assert_eq!(parse(text), None, "{text}");
        }
    }

    #[test]
    fn shows_minutes_and_hours() {
        assert_eq!((show(65), show(3661), show(0)), ("1:05".into(), "1:01:01".into(), "0:00".into()));
    }
}
