//! Offline benchmark for built-in-model prompts. Not part of the app.
//!
//! cargo test --release eval_prompts -- --ignored --nocapture
//! with TEXTFIXR_EVAL_IN=<spec.json> and TEXTFIXR_EVAL_OUT=<results.json>.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::client::Msg;
use super::{local, parse};
use crate::settings::Sensitivity;

#[derive(Deserialize, Clone)]
struct Shot {
    user: String,
    assistant: String,
}

#[derive(Deserialize, Clone)]
struct Candidate {
    id: String,
    system: String,
    /// `{text}` is replaced by the input; `{n}` by the number of alternatives.
    user_template: String,
    /// "json" (the app's JSON object) or "lines" (`Corrected:` / `Alternative:` lines).
    format: String,
    #[serde(default)]
    few_shot: Vec<Shot>,
    #[serde(default)]
    retry_nudge: Option<String>,
    /// If the model stops before writing alternatives, continue its answer with "Alternative 1:".
    #[serde(default)]
    force_alts: bool,
}

#[derive(Deserialize, Clone)]
struct Case {
    id: String,
    text: String,
    #[serde(default)]
    clean: bool,
    /// Every inner list must have at least one member present in the fix.
    #[serde(default)]
    require: Vec<Vec<String>>,
    #[serde(default)]
    forbid: Vec<String>,
    /// Substrings that must survive unchanged (names, slang, URLs…).
    #[serde(default)]
    preserve: Vec<String>,
}

#[derive(Deserialize)]
struct Spec {
    candidates: Vec<Candidate>,
    cases: Vec<Case>,
    #[serde(default = "two")]
    alternatives: u8,
    #[serde(default)]
    only: Vec<String>,
}
fn two() -> u8 {
    2
}

#[derive(Serialize)]
struct CaseResult {
    case: String,
    raw: String,
    parsed: bool,
    retried: bool,
    corrected: String,
    alternatives: Vec<String>,
    pass: bool,
    preserved: bool,
    alts_ok: usize,
    ms: u128,
    why: Vec<String>,
}

#[derive(Serialize)]
struct Summary {
    candidate: String,
    error_cases: usize,
    error_pass: usize,
    clean_cases: usize,
    clean_pass: usize,
    preserve_pass: usize,
    preserve_cases: usize,
    parse_ok: usize,
    retries: usize,
    alts_ok_avg: f32,
    avg_ms: u128,
    score: f32,
    results: Vec<CaseResult>,
}

fn norm(s: &str) -> String {
    let s = s
        .replace(['\u{2019}', '\u{2018}'], "'")
        .replace(['\u{201c}', '\u{201d}'], "\"")
        .to_lowercase();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    s.trim_end_matches(['.', '!', '?', ' ']).to_string()
}

fn parse_lines(content: &str) -> Option<parse::CheckResult> {
    let mut corrected = None;
    let mut alts = vec![];
    let mut no_err = false;
    for line in content.lines() {
        let l = line.trim();
        let low = l.to_lowercase();
        let after = |p: &str| l[p.len()..].trim().trim_matches('"').to_string();
        if low.starts_with("corrected:") {
            corrected = Some(after("corrected:"));
        } else if low.starts_with("fixed:") {
            corrected = Some(after("fixed:"));
        } else if low.starts_with("alternative") || low.starts_with("alt") {
            if let Some(i) = l.find(':') {
                let a = l[i + 1..].trim().trim_matches('"').to_string();
                if !a.is_empty() {
                    alts.push(a);
                }
            }
        } else if low.starts_with("no errors") || low == "ok" || low.starts_with("no error") {
            no_err = true;
        }
    }
    let corrected = corrected?;
    Some(parse::CheckResult {
        has_error: !no_err,
        severity: parse::Severity::Major,
        corrected,
        alternatives: alts,
    })
}

fn run_case(loaded: &mut local::Loaded, c: &Candidate, case: &Case, n: u8) -> CaseResult {
    let mut msgs = vec![Msg { role: "system", content: c.system.replace("{n}", &n.to_string()) }];
    for s in &c.few_shot {
        msgs.push(Msg { role: "user", content: s.user.clone() });
        msgs.push(Msg { role: "assistant", content: s.assistant.clone() });
    }
    msgs.push(Msg { role: "user", content: c.user_template.replace("{text}", &case.text).replace("{n}", &n.to_string()) });
    let parse_any = |s: &str| if c.format == "lines" { parse_lines(s) } else { parse::parse_content(s) };
    let start = Instant::now();
    let deadline = Instant::now() + Duration::from_secs(120);
    let raw = local::generate(loaded, &local::chat_prompt(&msgs), deadline).unwrap_or_else(|e| format!("<error {e}>"));
    let mut parsed = parse_any(&raw);
    let mut retried = false;
    let mut raw_all = raw.clone();
    if parsed.is_none() {
        retried = true;
        msgs.push(Msg { role: "assistant", content: raw.clone() });
        msgs.push(Msg {
            role: "user",
            content: c.retry_nudge.clone().unwrap_or_else(|| super::prompt::RETRY_NUDGE.to_string()),
        });
        let raw2 = local::generate(loaded, &local::chat_prompt(&msgs), deadline).unwrap_or_default();
        parsed = parse_any(&raw2);
        raw_all = format!("{raw}\n---retry---\n{raw2}");
    }
    if c.force_alts && c.format == "lines" && n > 0 && parsed.as_ref().is_some_and(|p| p.alternatives.is_empty()) && !retried {
        let prefix = format!("{}{}
Alternative 1:", local::chat_prompt(&msgs), raw.trim_end());
        let cont = local::generate(loaded, &prefix, deadline).unwrap_or_default();
        let combined = format!("{}
Alternative 1:{}", raw.trim_end(), cont);
        parsed = parse_any(&combined);
        raw_all = combined;
    }
    let ms = start.elapsed().as_millis();
    let ok_parse = parsed.is_some();
    let r = parsed.unwrap_or(parse::CheckResult {
        has_error: false,
        severity: parse::Severity::None,
        corrected: case.text.clone(),
        alternatives: vec![],
    });
    // Same post-processing as the app.
    let r = super::guard::apply(r, &case.text);
    let r = parse::finalize(r, &case.text, n, Sensitivity::MajorOnly);
    let fixed = if r.has_error { r.corrected.clone() } else { case.text.clone() };
    let nf = norm(&fixed);
    let mut why = vec![];
    if !ok_parse {
        why.push("unparseable".into());
    }
    let pass = if case.clean {
        let same = nf == norm(&case.text);
        if !same {
            why.push(format!("changed clean text -> {fixed}"));
        }
        same
    } else {
        let mut ok = true;
        for group in &case.require {
            if !group.iter().any(|g| nf.contains(&norm(g))) {
                ok = false;
                why.push(format!("missing {group:?}"));
            }
        }
        for f in &case.forbid {
            if nf.contains(&norm(f)) {
                ok = false;
                why.push(format!("still has {f:?}"));
            }
        }
        ok
    };
    let preserved = case.preserve.iter().all(|p| fixed.contains(p.as_str()));
    if !preserved {
        why.push("lost preserved text".into());
    }
    let alts_ok = r
        .alternatives
        .iter()
        .filter(|a| {
            let na = norm(a);
            na != nf && na != norm(&case.text) && !case.forbid.iter().any(|f| na.contains(&norm(f)))
        })
        .count();
    CaseResult {
        case: case.id.clone(),
        raw: raw_all,
        parsed: ok_parse,
        retried,
        corrected: fixed,
        alternatives: r.alternatives,
        pass,
        preserved,
        alts_ok,
        ms,
        why,
    }
}

#[test]
#[ignore]
fn eval_prompts() {
    let input = std::env::var("TEXTFIXR_EVAL_IN").expect("TEXTFIXR_EVAL_IN");
    let output = std::env::var("TEXTFIXR_EVAL_OUT").expect("TEXTFIXR_EVAL_OUT");
    let spec: Spec = serde_json::from_str(&std::fs::read_to_string(&input).unwrap()).unwrap();
    let dir = std::path::PathBuf::from(std::env::var("TEXTFIXR_MODEL_DIR").expect("TEXTFIXR_MODEL_DIR"));
    let mut loaded = local::load(&dir).expect("load model");
    let mut summaries = vec![];
    for c in &spec.candidates {
        if !spec.only.is_empty() && !spec.only.contains(&c.id) {
            continue;
        }
        let mut results = vec![];
        for case in &spec.cases {
            let r = run_case(&mut loaded, c, case, spec.alternatives);
            println!("[{}] {} pass={} {}ms {:?}", c.id, case.id, r.pass, r.ms, r.why);
            results.push(r);
        }
        let errs: Vec<&CaseResult> = results.iter().zip(&spec.cases).filter(|(_, k)| !k.clean).map(|(r, _)| r).collect();
        let cleans: Vec<&CaseResult> = results.iter().zip(&spec.cases).filter(|(_, k)| k.clean).map(|(r, _)| r).collect();
        let pres: Vec<&CaseResult> = results.iter().zip(&spec.cases).filter(|(_, k)| !k.preserve.is_empty()).map(|(r, _)| r).collect();
        let error_pass = errs.iter().filter(|r| r.pass).count();
        let clean_pass = cleans.iter().filter(|r| r.pass).count();
        let preserve_pass = pres.iter().filter(|r| r.preserved).count();
        let parse_ok = results.iter().filter(|r| r.parsed).count();
        let alts_ok_avg = errs.iter().map(|r| r.alts_ok as f32).sum::<f32>() / errs.len().max(1) as f32;
        let avg_ms = results.iter().map(|r| r.ms).sum::<u128>() / results.len().max(1) as u128;
        // Weighted: fixing errors matters most, then not breaking clean text, then preservation.
        let score = 0.55 * error_pass as f32 / errs.len().max(1) as f32
            + 0.25 * clean_pass as f32 / cleans.len().max(1) as f32
            + 0.10 * preserve_pass as f32 / pres.len().max(1) as f32
            + 0.10 * (alts_ok_avg / spec.alternatives.max(1) as f32).min(1.0);
        println!(
            "== {}: errors {}/{} clean {}/{} preserve {}/{} parse {}/{} alts {:.2} avg {}ms score {:.3}",
            c.id, error_pass, errs.len(), clean_pass, cleans.len(), preserve_pass, pres.len(), parse_ok, results.len(), alts_ok_avg, avg_ms, score
        );
        summaries.push(Summary {
            candidate: c.id.clone(),
            error_cases: errs.len(),
            error_pass,
            clean_cases: cleans.len(),
            clean_pass,
            preserve_pass,
            preserve_cases: pres.len(),
            parse_ok,
            retries: results.iter().filter(|r| r.retried).count(),
            alts_ok_avg,
            avg_ms,
            score,
            results,
        });
        std::fs::write(&output, serde_json::to_string_pretty(&summaries).unwrap()).unwrap();
    }
}
