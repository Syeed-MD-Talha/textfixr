use serde::{Deserialize, Serialize};

use crate::settings::Sensitivity;

#[derive(Deserialize, Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Minor,
    Major,
    #[default]
    #[serde(other)]
    None,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct CheckResult {
    #[serde(default)]
    pub has_error: bool,
    #[serde(default)]
    pub severity: Severity,
    #[serde(default)]
    pub corrected: String,
    #[serde(default)]
    pub alternatives: Vec<String>,
}

fn strip_fences(s: &str) -> &str {
    let t = s.trim();
    let t = t
        .strip_prefix("```json")
        .or_else(|| t.strip_prefix("```JSON"))
        .or_else(|| t.strip_prefix("```"))
        .unwrap_or(t);
    t.strip_suffix("```").unwrap_or(t).trim()
}

/// Lenient parse: strip fences, try the whole string, then the `{ … }` span.
pub fn parse_content(content: &str) -> Option<CheckResult> {
    let t = strip_fences(content);
    if let Ok(r) = serde_json::from_str::<CheckResult>(t) {
        return Some(r);
    }
    let (a, b) = (t.find('{')?, t.rfind('}')?);
    if b <= a {
        return None;
    }
    serde_json::from_str::<CheckResult>(&t[a..=b]).ok()
}

/// Parse the built-in model's `Corrected:` / `Alternative N:` reply.
pub fn parse_lines(content: &str) -> Option<CheckResult> {
    let mut corrected: Option<String> = None;
    let mut alts = vec![];
    let mut in_corrected = false;
    for line in content.lines() {
        let l = line.trim();
        let low = l.to_lowercase();
        let value = |l: &str| l.split_once(':').map(|(_, v)| v.trim().trim_matches('"').to_string()).unwrap_or_default();
        if low.starts_with("corrected:") || low.starts_with("fixed:") {
            corrected = Some(value(l));
            in_corrected = true;
        } else if low.starts_with("alternative") || low.starts_with("alt ") || low.starts_with("alt:") {
            in_corrected = false;
            let v = value(l);
            if !v.is_empty() {
                alts.push(v);
            }
        } else if in_corrected && !l.is_empty() {
            // a multi-line corrected text continues until the first Alternative line
            if let Some(c) = corrected.as_mut() {
                c.push('\n');
                c.push_str(l);
            }
        }
    }
    Some(CheckResult { has_error: true, severity: Severity::Major, corrected: corrected?, alternatives: alts })
}

pub fn normalize(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Trim, de-duplicate and apply the sensitivity rules.
pub fn finalize(mut r: CheckResult, original: &str, n: u8, sens: Sensitivity) -> CheckResult {
    let n = n as usize;
    r.corrected = r.corrected.trim().to_string();
    if r.corrected.is_empty() {
        r.corrected = original.trim().to_string();
    }
    let orig_n = normalize(original);
    if normalize(&r.corrected) == orig_n {
        r.has_error = false;
    }
    let corrected_n = normalize(&r.corrected);
    let mut seen: Vec<String> = vec![];
    let mut alts = vec![];
    for a in r.alternatives.drain(..) {
        let a = a.trim().to_string();
        let k = normalize(&a);
        if k.is_empty() || k == corrected_n || k == orig_n || seen.contains(&k) {
            continue;
        }
        seen.push(k);
        alts.push(a);
    }
    alts.truncate(n);
    r.alternatives = alts;

    if sens == Sensitivity::MajorOnly && r.severity == Severity::Minor && r.has_error {
        r.has_error = false;
        let fixed = std::mem::replace(&mut r.corrected, original.trim().to_string());
        r.alternatives.insert(0, fixed);
        r.alternatives.truncate(n.max(1));
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIG: &str = "she dont like apples";

    #[test]
    fn parses_fenced_json() {
        let c = "```json\n{\"has_error\":true,\"severity\":\"major\",\"corrected\":\"She doesn't like apples\",\"alternatives\":[\"a\"]}\n```";
        let r = parse_content(c).unwrap();
        assert!(r.has_error);
        assert_eq!(r.severity, Severity::Major);
    }

    #[test]
    fn parses_json_with_leading_prose() {
        let c = "Sure! Here you go: {\"has_error\":false,\"corrected\":\"x\",\"alternatives\":[]} Hope it helps.";
        assert!(parse_content(c).is_some());
    }

    #[test]
    fn missing_alternatives_ok() {
        let r = parse_content("{\"has_error\":true,\"corrected\":\"x\"}").unwrap();
        assert!(r.alternatives.is_empty());
        assert_eq!(r.severity, Severity::None);
    }

    #[test]
    fn parses_lines_format() {
        let r = parse_lines("Corrected: She doesn't like apples\nAlternative 1: She dislikes apples\nAlternative 2: Apples aren't for her").unwrap();
        assert_eq!(r.corrected, "She doesn't like apples");
        assert_eq!(r.alternatives.len(), 2);
        let r = parse_lines("Corrected: hi team,\nthe build is failing.\nAlternative 1: x").unwrap();
        assert_eq!(r.corrected, "hi team,\nthe build is failing.");
        assert!(parse_lines("no format here").is_none());
    }

    #[test]
    fn garbage_fails() {
        assert!(parse_content("nope").is_none());
        assert!(parse_content("} {").is_none());
    }

    #[test]
    fn dedupes_alternatives() {
        let r = CheckResult {
            has_error: true,
            severity: Severity::Major,
            corrected: "She doesn't like apples".into(),
            alternatives: vec![
                "".into(),
                "She doesn't like apples".into(),
                "she dont like apples".into(),
                "She does not like apples".into(),
                "She does not  like apples".into(),
                "Apples are not her thing".into(),
                "extra".into(),
            ],
        };
        let r = finalize(r, ORIG, 2, Sensitivity::All);
        assert_eq!(r.alternatives, vec!["She does not like apples", "Apples are not her thing"]);
    }

    #[test]
    fn corrected_equal_to_original_means_no_error() {
        let r = CheckResult {
            has_error: true,
            severity: Severity::Major,
            corrected: "she  dont like apples ".into(),
            alternatives: vec![],
        };
        assert!(!finalize(r, ORIG, 3, Sensitivity::All).has_error);
    }

    #[test]
    fn empty_corrected_becomes_original() {
        let r = CheckResult { has_error: false, severity: Severity::None, corrected: " ".into(), alternatives: vec![] };
        assert_eq!(finalize(r, ORIG, 3, Sensitivity::All).corrected, ORIG);
    }

    #[test]
    fn minor_is_downgraded_in_major_only() {
        let mk = || CheckResult {
            has_error: true,
            severity: Severity::Minor,
            corrected: "I'll see you tomorrow.".into(),
            alternatives: vec!["See you tomorrow".into()],
        };
        let r = finalize(mk(), "I'll see you tomorrow", 3, Sensitivity::MajorOnly);
        assert!(!r.has_error);
        assert_eq!(r.corrected, "I'll see you tomorrow");
        assert_eq!(r.alternatives[0], "I'll see you tomorrow.");
        let r = finalize(mk(), "ill see you tomorrow", 3, Sensitivity::All);
        assert!(r.has_error);
    }
}
