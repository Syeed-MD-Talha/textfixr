use std::time::Duration;

use serde_json::{json, Value};
use thiserror::Error;

use crate::settings::ModelProfile;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("No model configured. Open Settings to add one.")]
    NoProfile,
    #[error("Can't reach {0}. Is the server running?")]
    Unreachable(String),
    #[error("API key rejected. Check it in Settings → Models.")]
    Auth,
    #[error("Model '{0}' not found on this server.")]
    ModelNotFound(String),
    #[error("Rate limited by provider. Try again shortly.")]
    RateLimited,
    #[error("The model took too long ({0}s).")]
    Timeout(u64),
    #[error("Provider error ({0}).")]
    Server(u16),
    #[error("The model returned an unreadable answer. Try another model.")]
    BadResponse,
    #[error("{0}")]
    Other(String),
    /// Internal: the server rejected `response_format`.
    #[error("response_format not supported")]
    ResponseFormatUnsupported,
}

#[derive(Clone, Debug)]
pub struct Msg {
    pub role: &'static str,
    pub content: String,
}

pub fn build_body(profile: &ModelProfile, messages: &[Msg], json_mode: bool) -> Value {
    let msgs: Vec<Value> = messages
        .iter()
        .map(|m| json!({"role": m.role, "content": m.content}))
        .collect();
    let mut body = json!({
        "model": profile.model,
        "temperature": profile.temperature,
        "messages": msgs,
    });
    if json_mode {
        body["response_format"] = json!({"type": "json_object"});
    }
    body
}

pub fn endpoint(profile: &ModelProfile, path: &str) -> String {
    format!("{}{}", profile.base_url.trim().trim_end_matches('/'), path)
}

pub fn http_client(timeout_secs: u64) -> Result<reqwest::Client, EngineError> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs.max(1)))
        .build()
        .map_err(|e| EngineError::Other(e.to_string()))
}

fn map_send_error(e: reqwest::Error, profile: &ModelProfile) -> EngineError {
    if e.is_timeout() {
        EngineError::Timeout(profile.timeout_secs)
    } else if e.is_connect() || e.is_request() {
        EngineError::Unreachable(profile.base_url.clone())
    } else {
        EngineError::Other("Network error while contacting the model.".into())
    }
}

async fn post_once(
    client: &reqwest::Client,
    profile: &ModelProfile,
    key: Option<&str>,
    messages: &[Msg],
    json_mode: bool,
) -> Result<String, EngineError> {
    let mut req = client
        .post(endpoint(profile, "/chat/completions"))
        .header("Content-Type", "application/json")
        .json(&build_body(profile, messages, json_mode));
    if let Some(k) = key.filter(|k| !k.is_empty()) {
        req = req.bearer_auth(k);
    }
    for (k, v) in &profile.extra_headers {
        req = req.header(k.as_str(), v.as_str());
    }
    let resp = req.send().await.map_err(|e| map_send_error(e, profile))?;
    let status = resp.status();
    if !status.is_success() {
        let code = status.as_u16();
        return Err(match code {
            401 | 403 => EngineError::Auth,
            404 => EngineError::ModelNotFound(profile.model.clone()),
            429 => EngineError::RateLimited,
            400 => {
                let body = resp.text().await.unwrap_or_default();
                if json_mode && body.contains("response_format") {
                    EngineError::ResponseFormatUnsupported
                } else {
                    EngineError::Other("The server rejected the request (400).".into())
                }
            }
            500..=599 => EngineError::Server(code),
            _ => EngineError::Other(format!("Unexpected response ({code}).")),
        });
    }
    let v: Value = resp.json().await.map_err(|e| map_send_error(e, profile))?;
    v["choices"][0]["message"]["content"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or(EngineError::BadResponse)
}

/// Returns (assistant content, json_mode_was_unsupported).
pub async fn chat(
    profile: &ModelProfile,
    key: Option<&str>,
    messages: &[Msg],
) -> Result<(String, bool), EngineError> {
    if profile.kind == crate::settings::ProfileKind::Embedded {
        return super::local::chat(messages, profile.timeout_secs).await.map(|s| (s, false));
    }
    let client = http_client(profile.timeout_secs)?;
    match post_once(&client, profile, key, messages, profile.json_mode).await {
        Err(EngineError::ResponseFormatUnsupported) => {
            let out = post_once(&client, profile, key, messages, false).await?;
            Ok((out, true))
        }
        other => other.map(|s| (s, false)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::ProfileKind;
    use wiremock::matchers::{body_string_contains, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn profile(url: &str, json_mode: bool, timeout: u64) -> ModelProfile {
        ModelProfile {
            id: "p".into(),
            name: "t".into(),
            base_url: format!("{url}/"),
            model: "m".into(),
            kind: ProfileKind::Local,
            json_mode,
            temperature: 0.2,
            timeout_secs: timeout,
            extra_headers: vec![],
        }
    }

    fn msgs() -> Vec<Msg> {
        vec![Msg { role: "user", content: "hi".into() }]
    }

    fn ok_body(content: &str) -> serde_json::Value {
        json!({"choices":[{"message":{"content":content}}]})
    }

    async fn run(status: u16, json_mode: bool) -> Result<(String, bool), EngineError> {
        let srv = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(status).set_body_json(ok_body("hello")))
            .mount(&srv)
            .await;
        chat(&profile(&srv.uri(), json_mode, 5), Some("k"), &msgs()).await
    }

    #[tokio::test]
    async fn ok_200() {
        assert_eq!(run(200, true).await.unwrap(), ("hello".to_string(), false));
    }

    #[tokio::test]
    async fn status_mapping() {
        assert!(matches!(run(401, true).await, Err(EngineError::Auth)));
        assert!(matches!(run(403, true).await, Err(EngineError::Auth)));
        assert!(matches!(run(404, true).await, Err(EngineError::ModelNotFound(_))));
        assert!(matches!(run(429, true).await, Err(EngineError::RateLimited)));
        assert!(matches!(run(500, true).await, Err(EngineError::Server(500))));
    }

    #[tokio::test]
    async fn timeout_is_reported() {
        let srv = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(3)).set_body_json(ok_body("x")))
            .mount(&srv)
            .await;
        let r = chat(&profile(&srv.uri(), false, 1), None, &msgs()).await;
        assert!(matches!(r, Err(EngineError::Timeout(1))));
    }

    #[tokio::test]
    async fn unreachable_is_reported() {
        let r = chat(&profile("http://127.0.0.1:1", false, 10), None, &msgs()).await;
        assert!(matches!(r, Err(EngineError::Unreachable(_))));
    }

    #[tokio::test]
    async fn response_format_400_falls_back() {
        let srv = MockServer::start().await;
        Mock::given(method("POST"))
            .and(body_string_contains("response_format"))
            .respond_with(ResponseTemplate::new(400).set_body_string("unsupported parameter: response_format"))
            .up_to_n_times(1)
            .mount(&srv)
            .await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_json(ok_body("fallback")))
            .mount(&srv)
            .await;
        let (text, fell_back) = chat(&profile(&srv.uri(), true, 5), None, &msgs()).await.unwrap();
        assert_eq!(text, "fallback");
        assert!(fell_back);
    }
}
