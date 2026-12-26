//! Ranking what was typed against the names of apps and files.

/// How well `name` answers `query`; higher is better, None is no match.
/// `query` must already be lower case.
pub fn score(query: &str, name: &str) -> Option<i32> {
    if query.is_empty() {
        return None;
    }
    let lower = name.to_lowercase();
    let brevity = -(lower.chars().count().min(60) as i32);
    if lower == query {
        return Some(1000);
    }
    if lower.starts_with(query) {
        return Some(800 + brevity);
    }
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    // Every typed word starts some word of the name: "vis code" finds Visual Studio Code.
    let mut asked = query.split_whitespace().peekable();
    if asked.peek().is_some() && asked.all(|q| words.iter().any(|w| w.starts_with(q))) {
        return Some(600 + brevity);
    }
    let initials: String = words.iter().filter_map(|w| w.chars().next()).collect();
    if query.chars().count() > 1 && initials.starts_with(query) {
        return Some(500 + brevity);
    }
    if lower.contains(query) {
        return Some(300 + brevity);
    }
    // Letters in order, for typos such as "chrme". Too loose for very short queries.
    if query.chars().count() >= 3 && lower.starts_with(query.chars().next()?) {
        let mut rest = lower.chars();
        if query.chars().all(|q| rest.any(|c| c == q)) {
            return Some(100 + brevity);
        }
    }
    None
}

/// Indices of the best `limit` names. `boost` favours things opened often.
pub fn rank<'a>(
    query: &str,
    names: impl Iterator<Item = &'a str>,
    boost: impl Fn(usize) -> i32,
    limit: usize,
) -> Vec<(usize, i32)> {
    let query = query.trim().to_lowercase();
    let mut found: Vec<(usize, i32)> = names
        .enumerate()
        .filter_map(|(i, n)| score(&query, n).map(|s| (i, s + boost(i).clamp(0, 150))))
        .collect();
    found.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    found.truncate(limit);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const APPS: [&str; 6] =
        ["Google Chrome", "Visual Studio Code", "Notepad", "Character Map", "Calculator", "WezTerm"];

    fn best(q: &str) -> Option<&'static str> {
        rank(q, APPS.into_iter(), |_| 0, 5).first().map(|r| APPS[r.0])
    }

    #[test]
    fn finds_what_people_mean() {
        assert_eq!(best("note"), Some("Notepad"));
        assert_eq!(best("chr"), Some("Google Chrome"));
        assert_eq!(best("vsc"), Some("Visual Studio Code"));
        assert_eq!(best("vis code"), Some("Visual Studio Code"));
        assert_eq!(best("CALC"), Some("Calculator"));
        assert_eq!(best("ntpd"), Some("Notepad"));
        assert_eq!(best("zzz"), None);
        assert_eq!(best("   "), None);
    }

    #[test]
    fn use_breaks_ties_but_does_not_beat_a_much_better_match() {
        let names = ["Calendar", "Calculator"];
        let r = rank("cal", names.into_iter(), |i| if i == 1 { 100 } else { 0 }, 5);
        assert_eq!(r[0].0, 1);
        let r = rank("calendar", names.into_iter(), |i| if i == 1 { 9999 } else { 0 }, 5);
        assert_eq!(r[0].0, 0);
    }

    #[test]
    fn other_scripts_work() {
        assert!(score("ವಿಜ", "ವಿಜಯಪುರ.txt").is_some());
        assert!(score("गीता", "भगवद गीता.pdf").is_some());
    }
}
