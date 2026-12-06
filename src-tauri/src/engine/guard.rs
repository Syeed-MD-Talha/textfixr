//! Post-processing for the small built-in model: decide in code what a 1.2B model judges
//! badly (has_error, severity) and reject edits that are clearly not grammar fixes.

use super::parse::{CheckResult, Severity};

/// Chat abbreviations and informal forms that "Major only" treats as correct.
const EQUIV: &[(&str, &str)] = &[
    ("u", "you"), ("ur", "your"), ("r", "are"), ("ok", "okay"), ("k", "okay"), ("pls", "please"),
    ("plz", "please"), ("thx", "thanks"), ("thanx", "thanks"), ("tho", "though"), ("thru", "through"),
    ("cuz", "because"), ("coz", "because"), ("gonna", "going to"), ("wanna", "want to"), ("gotta", "got to"),
    ("btw", "by the way"), ("idk", "i do not know"), ("im", "i am"), ("ive", "i have"), ("ill", "i will"),
    ("id", "i would"), ("dont", "do not"), ("cant", "cannot"), ("wont", "will not"), ("isnt", "is not"),
    ("arent", "are not"), ("didnt", "did not"), ("doesnt", "does not"), ("thats", "that is"),
    ("whats", "what is"), ("lets", "let us"), ("ya", "you"), ("yeah", "yes"), ("yep", "yes"),
    ("thank you", "thanks"), ("cannot", "can not"),
];

/// Contractions spelled out so "I'll" and "I will" compare equal.
const CONTRACTIONS: &[(&str, &str)] = &[
    ("n't", " not"), ("'ll", " will"), ("'re", " are"), ("'ve", " have"), ("'m", " am"), ("'d", " would"),
    ("let's", "let us"), ("it's", "it is"), ("that's", "that is"), ("what's", "what is"), ("he's", "he is"),
    ("she's", "she is"), ("there's", "there is"), ("can't", "can not"), ("won't", "will not"),
];

fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|w| !w.is_empty())
        .map(|w| w.trim_matches('\'').to_string())
        .filter(|w| !w.is_empty())
        .collect()
}

/// Lowercase, contractions expanded, abbreviations expanded, punctuation dropped.
fn canonical(s: &str) -> String {
    let mut t = s.to_lowercase().replace(['\u{2019}', '\u{2018}'], "'");
    for (a, b) in CONTRACTIONS {
        t = t.replace(a, b);
    }
    let mut out: Vec<String> = Vec::new();
    for w in words(&t) {
        let w = w.replace('\'', "");
        let mapped = EQUIV.iter().find(|(a, _)| *a == w).map(|(_, b)| b.to_string()).unwrap_or(w);
        out.push(mapped);
    }
    let mut joined = out.join(" ");
    for (a, b) in EQUIV.iter().filter(|(a, _)| a.contains(' ')) {
        joined = joined.replace(a, b);
    }
    joined
}

/// Only capitalisation, punctuation, contractions or chat-abbreviation changes?
pub fn is_minor_edit(original: &str, corrected: &str) -> bool {
    canonical(original) == canonical(corrected)
}

/// Character-level similarity (1 - normalised edit distance), case-insensitive.
fn similarity(a: &str, b: &str) -> f32 {
    let a: Vec<char> = a.to_lowercase().chars().collect();
    let b: Vec<char> = b.to_lowercase().chars().collect();
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    1.0 - prev[b.len()] as f32 / a.len().max(b.len()) as f32
}

fn is_emoji(c: char) -> bool {
    matches!(c as u32, 0x1F300..=0x1FAFF | 0x2600..=0x27BF | 0x1F000..=0x1F2FF)
}

/// URLs, @mentions, #tags and emojis must survive the correction.
fn protected_kept(original: &str, corrected: &str) -> bool {
    for tok in original.split_whitespace() {
        let t = tok.trim_matches(|c: char| ",.!?;:()\"'".contains(c));
        let protected = t.starts_with("http://") || t.starts_with("https://") || t.starts_with("www.")
            || (t.len() > 1 && (t.starts_with('@') || t.starts_with('#')));
        if protected && !corrected.contains(t) {
            return false;
        }
    }
    original.chars().filter(|c| is_emoji(*c)).all(|e| corrected.contains(e))
}

fn is_placeholder(alt: &str) -> bool {
    let a = alt.trim().to_lowercase();
    a.is_empty()
        || a.contains('<') && a.contains('>')
        || ["rewrite", "alternative", "rephrase", "option", "adjust phrase", "...", "string"]
            .iter()
            .any(|p| a == *p || (a.starts_with(p) && a[p.len()..].trim().chars().all(|c| c.is_ascii_digit())))
}

/// Small models often merge multi-line text into one line. Put the line breaks back
/// before the word that started each original line, when it can be found in order.
pub fn restore_line_breaks(original: &str, corrected: &str) -> String {
    let orig_lines: Vec<&str> = original.trim().split('\n').collect();
    if orig_lines.len() < 2 || corrected.matches('\n').count() >= orig_lines.len() - 1 {
        return corrected.to_string();
    }
    let key = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    let flat = corrected.replace('\n', " ");
    let toks: Vec<&str> = flat.split(' ').collect();
    let mut breaks = vec![];
    let mut from = 1usize;
    for line in &orig_lines[1..] {
        let Some(first) = line.split_whitespace().next().map(key).filter(|k| !k.is_empty()) else { continue };
        match (from..toks.len()).find(|&i| key(toks[i]) == first) {
            Some(i) => {
                breaks.push(i);
                from = i + 1;
            }
            None => return corrected.to_string(),
        }
    }
    let mut out = String::new();
    for (i, t) in toks.iter().enumerate() {
        if i > 0 {
            out.push(if breaks.contains(&i) { '\n' } else { ' ' });
        }
        out.push_str(t);
    }
    out
}

/// Replace the model's own verdict with one computed from the text, and veto bad edits.
pub fn apply(mut r: CheckResult, original: &str) -> CheckResult {
    r.corrected = restore_line_breaks(original, r.corrected.trim());
    let corrected = r.corrected.trim();
    let unchanged = || CheckResult {
        has_error: false,
        severity: Severity::None,
        corrected: original.trim().to_string(),
        alternatives: Vec::new(),
    };
    if corrected.is_empty() {
        return unchanged();
    }
    // Rewrites and dropped protected tokens are not grammar fixes.
    if similarity(original, corrected) < 0.55 || !protected_kept(original, corrected) {
        let mut u = unchanged();
        u.alternatives = r.alternatives.into_iter().filter(|a| !is_placeholder(a)).collect();
        return u;
    }
    r.alternatives.retain(|a| !is_placeholder(a));
    verdict(r, original)
}

/// Set has_error and severity from what actually changed, for any model: a model's own
/// "minor" label must not hide a real fix such as "she dont" -> "she doesn't".
pub fn verdict(mut r: CheckResult, original: &str) -> CheckResult {
    let corrected = r.corrected.trim();
    let changed = !corrected.is_empty() && super::parse::normalize(corrected) != super::parse::normalize(original);
    r.has_error = changed;
    r.severity = if !changed {
        Severity::None
    } else if is_minor_edit(original, corrected) {
        Severity::Minor
    } else {
        Severity::Major
    };
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn res(c: &str) -> CheckResult {
        CheckResult { has_error: false, severity: Severity::None, corrected: c.into(), alternatives: vec!["rewrite 1".into(), "A real one".into()] }
    }

    #[test]
    fn line_breaks_restored() {
        let o = "hi team,
the build are failing since yesterday.
please check";
        assert_eq!(restore_line_breaks(o, "hi team, the build has been failing since yesterday. please check"),
            "hi team,
the build has been failing since yesterday.
please check");
        assert_eq!(restore_line_breaks("one line", "One line."), "One line.");
    }

    #[test]
    fn model_labels_do_not_hide_fixes() {
        let r = CheckResult { has_error: false, severity: Severity::Minor, corrected: "She doesn't like apples".into(), alternatives: vec![] };
        let r = verdict(r, "she dont like apples");
        assert!(r.has_error);
        assert_eq!(r.severity, Severity::Major);
    }

    #[test]
    fn minor_edits() {
        assert!(is_minor_edit("lol ok i will call u later btw", "lol okay, I'll call you later btw"));
        assert!(is_minor_edit("hey, are you free tonight", "Hey, are you free tonight?"));
        assert!(is_minor_edit("Thanks, I'll get back to you tomorrow.", "Thank you, I will get back to you tomorrow"));
        assert!(!is_minor_edit("she dont like apples", "she doesn't like apples"));
        assert!(!is_minor_edit("He have two cat", "He has two cats"));
    }

    #[test]
    fn verdict_is_computed() {
        let r = apply(res("She doesn't like apples"), "she dont like apples");
        assert!(r.has_error);
        assert_eq!(r.severity, Severity::Major);
        assert_eq!(r.alternatives, vec!["A real one"]);
        let r = apply(res("hey, are you free tonight?"), "hey, are you free tonight?");
        assert!(!r.has_error);
    }

    #[test]
    fn vetoes() {
        // lost URL / mention / emoji
        assert!(!apply(res("Check the docs, it explains everything"), "Check https://example.com/docs it explain everything").has_error);
        assert!(!apply(res("The meeting has been moved to 3pm on Friday"), "The meeting have been moved to 3pm on Friday @Sara").has_error);
        assert!(!apply(res("Let me know if you need anything else."), "Let me know if you need anything else 😊").has_error);
        // full rewrite
        assert!(!apply(res("Apples are not something she enjoys."), "she dont like apples").has_error);
        // fine edit with a URL kept
        assert!(apply(res("Check https://example.com/docs, it explains everything"), "Check https://example.com/docs it explain everything").has_error);
        // real fixes on short or heavily wrong sentences survive
        assert!(apply(res("He has two cats"), "He have two cat").has_error);
        assert!(apply(res("He and I go to the gym on Sundays"), "Me and him goes to gym on sundays").has_error);
        assert!(apply(res("They're going to the store tomorrow"), "Their going to the store tomorow").has_error);
        assert!(apply(res("I'm eating rice. What about you guys? What are you doing now?"), "i eating rice and what abouts you guys, what are you doning now?").has_error);
    }
}
