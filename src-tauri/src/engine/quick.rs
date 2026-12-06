//! "Quick fix": instant, fully offline checks with Harper (rule-based, no model, no network).

use std::sync::{Arc, Mutex, OnceLock};

use harper_core::linting::{Lint, LintGroup, LintKind, Linter, Suggestion};
use harper_core::spell::FstDictionary;
use harper_core::{Dialect, Document};

use super::parse::{CheckResult, Severity};
use crate::settings::Sensitivity;

pub const LABEL: &str = "Quick fix (offline)";

fn linter() -> &'static Mutex<LintGroup> {
    static L: OnceLock<Mutex<LintGroup>> = OnceLock::new();
    L.get_or_init(|| {
        let dict: Arc<FstDictionary> = FstDictionary::curated();
        Mutex::new(LintGroup::new_curated(dict, Dialect::American))
    })
}

/// Build the dictionary and rules ahead of the first check (takes a moment).
pub fn warm_up() {
    std::thread::spawn(|| {
        let _ = linter().lock().map(|mut l| l.lint(&Document::new_plain_english_curated("warm up")));
    });
}

fn is_minor(kind: &LintKind) -> bool {
    matches!(kind, LintKind::Capitalization | LintKind::Punctuation | LintKind::Formatting)
}

fn is_noise(kind: &LintKind) -> bool {
    matches!(kind, LintKind::Enhancement | LintKind::Readability | LintKind::Style)
}

/// Informal words Harper doesn't know; never "correct" them.
const CHAT_WORDS: &[&str] = &[
    "okay", "okey", "pls", "plz", "thx", "thanx", "lol", "lmao", "rofl", "btw", "imo", "imho", "idk", "tbh",
    "brb", "omg", "wtf", "gonna", "wanna", "gotta", "kinda", "sorta", "dunno", "yeah", "yep", "nope", "hmm",
    "haha", "hehe", "bro", "bruh", "dude", "cuz", "coz", "tho", "thru", "info", "asap", "fyi", "aka", "etc",
    "app", "apps", "email", "emails", "online", "offline", "login", "logout", "signup", "wifi", "inbox",
];

const PLURAL_ADDRESS: &[&str] = &["guys", "folks", "people", "girls", "boys", "ladies", "all", "both", "two"];

/// Spelling "errors" that are likely names, slang, acronyms or too short to guess safely.
fn is_probable_name(source: &[char], lint: &Lint) -> bool {
    let word = &source[lint.span.start..lint.span.end.min(source.len())];
    let lower: String = word.iter().collect::<String>().to_lowercase();
    if CHAT_WORDS.contains(&lower.as_str()) || lower == "ok" {
        return true; // e.g. don't expand "btw" or "fix" "ok"
    }
    // "you guys", "you all": the agreement rule mistakes these nouns for verbs.
    if matches!(lint.lint_kind, LintKind::Agreement) && PLURAL_ADDRESS.contains(&lower.as_str()) {
        return true;
    }
    if !matches!(lint.lint_kind, LintKind::Spelling) {
        return false;
    }
    if word.iter().any(|c| c.is_ascii_digit()) {
        return true;
    }
    // Very short words ("ok" -> "oak") and chat slang are guessed badly: leave them to the AI.
    if word.len() <= 3 {
        return true;
    }
    // ALL-CAPS words are usually acronyms.
    if word.len() > 1 && word.iter().all(|c| !c.is_lowercase()) {
        return true;
    }
    if !word.first().is_some_and(|c| c.is_uppercase()) {
        return false;
    }
    let prev = source[..lint.span.start].iter().rev().find(|c| !c.is_whitespace());
    !matches!(prev, None | Some('.') | Some('!') | Some('?'))
}

/// Harper orders spelling suggestions by edit distance only. When the typo is just a real
/// word plus stray trailing letters ("olde"), prefer that word ("old", not "ode").
fn best_suggestion(source: &[char], lint: &Lint) -> usize {
    if !matches!(lint.lint_kind, LintKind::Spelling) {
        return 0;
    }
    let word: String = source[lint.span.start..lint.span.end.min(source.len())].iter().collect::<String>().to_lowercase();
    if matches!(lint.suggestions.first(), Some(Suggestion::ReplaceWith(c)) if c.contains(&'\u{27}')) {
        return 0; // a contraction fix such as "dont" -> "don't"
    }
    // Typos most often have one extra keystroke: prefer a suggestion that is the typo with
    // a single letter removed ("doning" -> "doing", "abouts" -> "about", "olde" -> "old").
    let wc: Vec<char> = word.chars().collect();
    let cands: Vec<Option<Vec<char>>> = lint
        .suggestions
        .iter()
        .take(5)
        .map(|s| match s {
            Suggestion::ReplaceWith(c) => Some(c.iter().flat_map(|ch| ch.to_lowercase()).collect()),
            _ => None,
        })
        .collect();
    let drops_at = |c: &Vec<char>, i: usize| c.len() + 1 == wc.len() && wc[..i] == c[..i] && wc[i + 1..] == c[i..];
    // A stray last letter first ("abouts" -> "about", not "abuts"), then any single extra letter.
    let last = wc.len().saturating_sub(1);
    cands
        .iter()
        .position(|c| c.as_ref().is_some_and(|c| drops_at(c, last)))
        .or_else(|| cands.iter().position(|c| c.as_ref().is_some_and(|c| (0..wc.len()).any(|i| drops_at(c, i)))))
        .unwrap_or(0)
}

fn suggestion_text(s: &Suggestion) -> Option<(Vec<char>, bool)> {
    // (replacement, is_insert_after)
    match s {
        Suggestion::ReplaceWith(c) => Some((c.clone(), false)),
        Suggestion::InsertAfter(c) => Some((c.clone(), true)),
        Suggestion::Remove => Some((Vec::new(), false)),
    }
}

/// Apply the best suggestion of each lint, right to left.
fn apply(source: &[char], lints: &[&Lint]) -> String {
    let mut chars: Vec<char> = source.to_vec();
    let mut order: Vec<(usize, &&Lint)> = lints.iter().enumerate().collect();
    // Right to left; on the same span prefer a spelling fix over a word split.
    order.sort_by_key(|(_, l)| (std::cmp::Reverse(l.span.start), !matches!(l.lint_kind, LintKind::Spelling)));
    let mut last_start = usize::MAX;
    for (_, lint) in order {
        if lint.span.end > last_start || lint.suggestions.is_empty() {
            continue; // overlapping or nothing to apply
        }
        let idx = best_suggestion(source, lint);
        let Some((rep, insert)) = suggestion_text(&lint.suggestions[idx]) else { continue };
        if insert {
            chars.splice(lint.span.end..lint.span.end, rep);
        } else {
            chars.splice(lint.span.start..lint.span.end, rep);
        }
        last_start = lint.span.start;
    }
    chars.into_iter().collect()
}

pub fn check(text: &str, sens: Sensitivity) -> CheckResult {
    let doc = Document::new_plain_english_curated(text);
    let lints: Vec<Lint> = match linter().lock() {
        Ok(mut l) => l.lint(&doc),
        Err(_) => Vec::new(),
    };
    let keep: Vec<&Lint> = lints
        .iter()
        .filter(|l| !l.suggestions.is_empty() && !is_noise(&l.lint_kind))
        .filter(|l| sens == Sensitivity::All || !is_minor(&l.lint_kind))
        .filter(|l| !is_probable_name(doc.get_source(), l))
        .collect();
    let source = doc.get_source();
    let corrected = apply(source, &keep);
    let has_error = !keep.is_empty() && corrected.trim() != text.trim();
    if !has_error {
        return CheckResult { has_error: false, severity: Severity::None, corrected: text.to_string(), alternatives: vec![] };
    }

    let severity = if keep.iter().any(|l| !is_minor(&l.lint_kind)) { Severity::Major } else { Severity::Minor };
    CheckResult { has_error: true, severity, corrected, alternatives: vec![] }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fix(t: &str) -> String {
        check(t, Sensitivity::MajorOnly).corrected
    }

    #[test]
    fn clean_text_is_untouched() {
        let r = check("She does not like apples.", Sensitivity::MajorOnly);
        assert!(!r.has_error);
        assert_eq!(r.corrected, "She does not like apples.");
    }

    #[test]
    fn fixes_spelling_and_articles() {
        println!("{:?}", check("Hi my nume is Talha. I'm now 27 year olde.", Sensitivity::MajorOnly));
        assert!(fix("This is an test.").contains("a test"));
        let r = check("I recieve teh letter yesterday", Sensitivity::MajorOnly);
        println!("{r:?}");
        assert!(r.has_error);
    }

    #[test]
    fn samples() {
        for t in [
            "she dont like apples",
            "I goes to office every day.",
            "Their going to the store tomorow",
            "He have two cat",
            "Hi my nume is Talha. I'm now 27 year olde.",
            "ok installed, drag and close both work now",
            "lol btw the API is gonna be ok",
            "i eating rice and what abouts you guys, what are you doning now?",
        ] {
            let r = check(t, Sensitivity::MajorOnly);
            println!("{t:?} -> {:?} {:?}", r.corrected, r.alternatives);
        }
    }

    #[test]
    fn regressions_from_real_use() {
        assert_eq!(fix("ok installed, drag and close both work now"), "ok installed, drag and close both work now");
        assert_eq!(fix("lol btw the API is gonna be ok"), "lol btw the API is gonna be ok");
        assert_eq!(
            fix("i eating rice and what abouts you guys, what are you doning now?"),
            "i eating rice and what about you guys, what are you doing now?"
        );
        assert_eq!(fix("Hi my nume is Talha. I'm now 27 year olde."), "Hi my name is Talha. I'm now 27 year old.");
    }
}
