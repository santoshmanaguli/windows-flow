//! Reading GitHub's answer about the newest release.

/// What is needed to fetch and check a new version.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub url: String,
    /// SHA-256 of the program, lower case hex.
    pub sha256: String,
}

/// The release in `json` that has a file called `file` with a checksum.
pub fn read(json: &str, file: &str) -> Option<Release> {
    let mut p = Parser { s: json.as_bytes(), i: 0, depth: 0 };
    let Value::Object(all) = p.value()? else { return None };
    if get(&all, "draft") == Some(&Value::Bool(true)) || get(&all, "prerelease") == Some(&Value::Bool(true)) {
        return None;
    }
    let version = text(&all, "tag_name")?.trim_start_matches('v').to_string();
    numbers(&version)?;
    let Some(Value::Array(assets)) = get(&all, "assets") else { return None };
    let asset = assets.iter().find_map(|a| match a {
        Value::Object(o) if text(o, "name") == Some(file) => Some(o),
        _ => None,
    })?;
    let sha256 = text(asset, "digest")?.strip_prefix("sha256:")?.to_lowercase();
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(Release { version, url: text(asset, "browser_download_url")?.to_string(), sha256 })
}

/// Is version `a` newer than `b`? Anything that is not a version is not newer.
pub fn newer(a: &str, b: &str) -> bool {
    matches!((numbers(a), numbers(b)), (Some(a), Some(b)) if a > b)
}

fn numbers(v: &str) -> Option<[u32; 3]> {
    let mut parts = v.split('.');
    let mut next = || parts.next()?.parse().ok();
    let all = [next()?, next()?, next()?];
    parts.next().is_none().then_some(all)
}

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Null,
    Bool(bool),
    Number,
    Text(String),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}

fn get<'a>(o: &'a [(String, Value)], key: &str) -> Option<&'a Value> {
    o.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn text<'a>(o: &'a [(String, Value)], key: &str) -> Option<&'a str> {
    match get(o, key) {
        Some(Value::Text(t)) => Some(t),
        _ => None,
    }
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    depth: u32,
}

impl Parser<'_> {
    fn space(&mut self) {
        while matches!(self.s.get(self.i), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.i += 1;
        }
    }
    fn take(&mut self, c: u8) -> bool {
        self.space();
        let yes = self.s.get(self.i) == Some(&c);
        self.i += yes as usize;
        yes
    }
    fn word(&mut self, w: &str, v: Value) -> Option<Value> {
        self.s[self.i..].starts_with(w.as_bytes()).then(|| {
            self.i += w.len();
            v
        })
    }
    fn value(&mut self) -> Option<Value> {
        self.space();
        self.depth += 1;
        if self.depth > 64 {
            return None;
        }
        let v = match self.s.get(self.i)? {
            b'{' => {
                self.i += 1;
                let mut all = Vec::new();
                if !self.take(b'}') {
                    loop {
                        self.space();
                        let key = self.string()?;
                        if !self.take(b':') {
                            return None;
                        }
                        all.push((key, self.value()?));
                        if self.take(b'}') {
                            break;
                        }
                        if !self.take(b',') {
                            return None;
                        }
                    }
                }
                Value::Object(all)
            }
            b'[' => {
                self.i += 1;
                let mut all = Vec::new();
                if !self.take(b']') {
                    loop {
                        all.push(self.value()?);
                        if self.take(b']') {
                            break;
                        }
                        if !self.take(b',') {
                            return None;
                        }
                    }
                }
                Value::Array(all)
            }
            b'"' => Value::Text(self.string()?),
            b't' => self.word("true", Value::Bool(true))?,
            b'f' => self.word("false", Value::Bool(false))?,
            b'n' => self.word("null", Value::Null)?,
            b'-' | b'0'..=b'9' => {
                while matches!(self.s.get(self.i), Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')) {
                    self.i += 1;
                }
                Value::Number
            }
            _ => return None,
        };
        self.depth -= 1;
        Some(v)
    }
    fn string(&mut self) -> Option<String> {
        if self.s.get(self.i) != Some(&b'"') {
            return None;
        }
        self.i += 1;
        let mut out = Vec::new();
        loop {
            let c = *self.s.get(self.i)?;
            self.i += 1;
            match c {
                b'"' => return String::from_utf8(out).ok(),
                b'\\' => {
                    let e = *self.s.get(self.i)?;
                    self.i += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'r' => out.push(b'\r'),
                        b'b' | b'f' => out.push(b' '),
                        b'u' => {
                            let hex = std::str::from_utf8(self.s.get(self.i..self.i + 4)?).ok()?;
                            self.i += 4;
                            let c = char::from_u32(u32::from_str_radix(hex, 16).ok()?).unwrap_or('\u{fffd}');
                            out.extend(c.to_string().bytes());
                        }
                        other => out.push(other),
                    }
                }
                other => out.push(other),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUM: &str = "9F86D081884C7D659A2FEAA0C55AD015A3BF4F1B2B0B822CD15D6C15B0F00A08";

    fn answer(extra: &str, digest: &str) -> String {
        format!(
            r#"{{"id": 12, "tag_name": "v0.5.17", "draft": false, "author": {{"login": "x", "n": [1, -2.5e3, null]}},{extra}
            "body": "Say \"tag_name\": \"v9.9.9\" \u0041 }}] \\",
            "assets": [{{"name": "notes.txt", "digest": null}},
              {{"name": "windows-flow.exe", "digest": "{digest}", "browser_download_url": "https://github.com/a/b/windows-flow.exe"}}]}}"#
        )
    }

    #[test]
    fn finds_the_program_and_is_not_fooled_by_the_notes() {
        let r = read(&answer("", &format!("sha256:{SUM}")), "windows-flow.exe").unwrap();
        assert_eq!(r.version, "0.5.17");
        assert_eq!(r.sha256, SUM.to_lowercase());
        assert!(r.url.ends_with("windows-flow.exe"));
    }

    #[test]
    fn refuses_what_it_cannot_check() {
        assert_eq!(read(&answer("", "md5:abc"), "windows-flow.exe"), None);
        assert_eq!(read(&answer("", "sha256:123"), "windows-flow.exe"), None);
        assert_eq!(
            read(&answer(r#""prerelease": true,"#, &format!("sha256:{SUM}")), "windows-flow.exe"),
            None
        );
        assert_eq!(read(&answer("", &format!("sha256:{SUM}")), "other.exe"), None);
        for t in ["", "{", "[]", "null", r#"{"message": "Not Found"}"#, &"[".repeat(9999), r#"{"a": "\u12"#] {
            assert_eq!(read(t, "windows-flow.exe"), None);
        }
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(newer("0.5.10", "0.5.9") && newer("1.0.0", "0.99.99"));
        for (a, b) in [
            ("0.5.9", "0.5.9"),
            ("0.5.8", "0.5.9"),
            ("latest", "0.1.0"),
            ("1.2", "0.1.0"),
            ("1.2.3.4", "0.1.0"),
        ] {
            assert!(!newer(a, b), "{a} {b}");
        }
    }
}
