pub mod client;
pub mod guard;
#[cfg(test)]
mod eval;
pub mod local;
pub mod quick;
pub mod parse;
pub mod prompt;

use std::num::NonZeroUsize;
use std::sync::{Mutex, OnceLock};

use lru::LruCache;

pub use client::EngineError;
pub use parse::CheckResult;

use crate::settings::{ModelProfile, Sensitivity};
use client::Msg;

type Cache = LruCache<String, CheckResult>;

fn cache() -> &'static Mutex<Cache> {
    static C: OnceLock<Mutex<Cache>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(LruCache::new(NonZeroUsize::new(100).unwrap())))
}

pub fn clear_cache() {
    cache().lock().unwrap().clear();
}

pub struct Outcome {
    pub result: CheckResult,
    /// The server rejected `response_format`; the caller should persist json_mode=false.
    pub json_mode_unsupported: bool,
}

/// Instant offline check (Harper). Runs on a blocking thread.
pub async fn check_quick(text: &str, sens: Sensitivity) -> CheckResult {
    let t = text.to_string();
    tokio::task::spawn_blocking(move || quick::check(&t, sens))
        .await
        .unwrap_or(CheckResult { has_error: false, severity: parse::Severity::None, corrected: text.to_string(), alternatives: vec![] })
}

/// Messages for the built-in model: system prompt, two demonstrations, then the text.
fn local_messages(text: &str, sens: Sensitivity) -> Vec<Msg> {
    let mut messages = vec![Msg { role: "system", content: prompt::local_system_prompt(sens) }];
    for (u, a) in prompt::LOCAL_SHOTS {
        messages.push(Msg { role: "user", content: (*u).to_string() });
        messages.push(Msg { role: "assistant", content: (*a).to_string() });
    }
    messages.push(Msg { role: "user", content: prompt::local_user_prompt(text) });
    messages
}

fn cache_key(p: &ModelProfile, sens: Sensitivity, n: u8, text: &str) -> String {
    format!("{}\u{1f}{}\u{1f}{:?}\u{1f}{}\u{1f}{}", p.id, p.model, sens, n, text)
}

/// Check `text` with the given profile. In-memory LRU cache only.
pub async fn check_text(
    profile: &ModelProfile,
    key: Option<&str>,
    text: &str,
    n: u8,
    sens: Sensitivity,
    use_cache: bool,
) -> Result<Outcome, EngineError> {
    // The small built-in model is slow: ask for at most two alternatives.
    let embedded = profile.kind == crate::settings::ProfileKind::Embedded;
    let n = if embedded { n.min(2) } else { n };
    let ck = cache_key(profile, sens, n, text);
    let mut unsupported = false;
    if use_cache {
        if let Some(hit) = cache().lock().unwrap().get(&ck).cloned() {
            return Ok(Outcome { result: hit, json_mode_unsupported: false });
        }
    }
    let raw = if embedded {
        let lines: Vec<&str> = text.split('\n').collect();
        if lines.len() > 1 && lines.len() <= 8 {
            // The 1.2B model handles one line far better than a multi-line block:
            // fix each line on its own and keep the original line structure.
            let mut out = Vec::with_capacity(lines.len());
            for line in &lines {
                if line.trim().is_empty() {
                    out.push(line.to_string());
                    continue;
                }
                let content = local::chat_lines(&local_messages(line, sens), profile.timeout_secs, false).await?;
                let fixed = parse::parse_lines(&content).map(|r| r.corrected).filter(|c| !c.trim().is_empty());
                out.push(fixed.unwrap_or_else(|| line.to_string()));
            }
            CheckResult { has_error: true, severity: parse::Severity::Major, corrected: out.join("\n"), alternatives: vec![] }
        } else {
            let content = local::chat_lines(&local_messages(text, sens), profile.timeout_secs, n > 0).await?;
            parse::parse_lines(&content)
                .or_else(|| parse::parse_content(&content))
                .unwrap_or(CheckResult {
                    has_error: true,
                    severity: parse::Severity::Major,
                    corrected: content.lines().next().unwrap_or(text).to_string(),
                    alternatives: vec![],
                })
        }
    } else {
        let mut messages = vec![
            Msg { role: "system", content: prompt::system_prompt(n, sens) },
            Msg { role: "user", content: prompt::user_prompt(text) },
        ];
        let (content, u1) = client::chat(profile, key, &messages).await?;
        unsupported |= u1;
        match parse::parse_content(&content) {
            Some(r) => r,
            None => {
                messages.push(Msg { role: "assistant", content });
                messages.push(Msg { role: "user", content: prompt::RETRY_NUDGE.into() });
                let (content2, u2) = client::chat(profile, key, &messages).await?;
                unsupported |= u2;
                parse::parse_content(&content2).ok_or(EngineError::BadResponse)?
            }
        }
    };
    // The small model's own has_error/severity are unreliable: decide them from the text.
    let raw = if embedded { guard::apply(raw, text) } else { guard::verdict(raw, text) };
    let result = parse::finalize(raw, text, n, sens);
    cache().lock().unwrap().put(ck, result.clone());
    Ok(Outcome { result, json_mode_unsupported: unsupported })
}

#[cfg(test)]
mod e2e {
    use super::*;
    use crate::settings::{ModelProfile, ProfileKind};

    /// The real app path for the built-in model. Needs TEXTFIXR_MODELS_ROOT (folder holding
    /// lfm2.5-1.2b-q4). `cargo test --release builtin_end_to_end -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn builtin_end_to_end() {
        local::set_models_dir(std::env::var("TEXTFIXR_MODELS_ROOT").unwrap().into());
        let p = ModelProfile {
            id: "builtin".into(), name: "b".into(), base_url: String::new(), model: "m".into(),
            kind: ProfileKind::Embedded, json_mode: false, temperature: 0.0, timeout_secs: 120, extra_headers: vec![],
        };
        for t in ["i eating rice and what abouts you guys, what are you doning now?", "lol ok i will call u later btw", "hi team,\nthe build are failing since yesterday.\nplease check"] {
            let o = check_text(&p, None, t, 2, Sensitivity::MajorOnly, false).await.expect("check");
            println!("{t:?}\n -> err={} {:?} {:?}", o.result.has_error, o.result.corrected, o.result.alternatives);
        }
    }
}
