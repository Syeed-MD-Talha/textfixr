//! Built-in offline model: LiquidAI LFM2.5-1.2B-Instruct (ONNX, q4) run with ONNX Runtime.
//!
//! The model is not bundled with the installer. The user downloads it once from Hugging Face
//! (about 0.85 GB) and from then on text never leaves the machine.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use ort::session::Session;
use ort::value::{DynTensor, Tensor};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokenizers::Tokenizer;

use super::client::{EngineError, Msg};

const REPO: &str = "https://huggingface.co/LiquidAI/LFM2.5-1.2B-Instruct-ONNX/resolve/main";
/// (remote path, local file name, expected size in bytes)
const FILES: &[(&str, &str, u64)] = &[
    ("tokenizer.json", "tokenizer.json", 3_297_799),
    ("onnx/model_q4.onnx", "model_q4.onnx", 183_173),
    ("onnx/model_q4.onnx_data", "model_q4.onnx_data", 850_059_264),
];
const TOTAL_BYTES: u64 = 3_297_799 + 183_173 + 850_059_264;

const BOS: &str = "<|startoftext|>";
const EOS_ID: i64 = 7;
const MAX_NEW_TOKENS: usize = 400;
const IDLE_UNLOAD: Duration = Duration::from_secs(180);

static MODELS_DIR: OnceLock<PathBuf> = OnceLock::new();
static CANCEL_DOWNLOAD: AtomicBool = AtomicBool::new(false);
static DOWNLOADING: AtomicBool = AtomicBool::new(false);
static LAST_USED: AtomicU64 = AtomicU64::new(0);

pub fn set_models_dir(dir: PathBuf) {
    let _ = MODELS_DIR.set(dir);
}

fn model_dir() -> Option<PathBuf> {
    MODELS_DIR.get().map(|d| d.join("lfm2.5-1.2b-q4"))
}

pub fn is_installed() -> bool {
    let Some(dir) = model_dir() else { return false };
    FILES
        .iter()
        .all(|(_, name, size)| std::fs::metadata(dir.join(name)).is_ok_and(|m| m.len() == *size))
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    pub installed: bool,
    pub downloading: bool,
    pub size_mb: u64,
}

pub fn status() -> ModelStatus {
    ModelStatus {
        installed: is_installed(),
        downloading: DOWNLOADING.load(Ordering::SeqCst),
        size_mb: TOTAL_BYTES / 1_000_000,
    }
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct Progress {
    downloaded: u64,
    total: u64,
}

pub fn cancel_download() {
    CANCEL_DOWNLOAD.store(true, Ordering::SeqCst);
}

pub fn delete() -> Result<(), String> {
    unload();
    if let Some(dir) = model_dir() {
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(|e| format!("Could not delete the model: {e}"))?;
        }
    }
    Ok(())
}

/// Download the model files (resumable). Emits `model://progress`.
pub async fn download(app: AppHandle) -> Result<(), String> {
    if DOWNLOADING.swap(true, Ordering::SeqCst) {
        return Err("A download is already running.".into());
    }
    CANCEL_DOWNLOAD.store(false, Ordering::SeqCst);
    let res = download_inner(&app).await;
    DOWNLOADING.store(false, Ordering::SeqCst);
    res
}

async fn download_inner(app: &AppHandle) -> Result<(), String> {
    let dir = model_dir().ok_or("Model folder is not ready yet.")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;

    let mut done_before: u64 = 0;
    for (remote, name, size) in FILES {
        let target = dir.join(name);
        if std::fs::metadata(&target).is_ok_and(|m| m.len() == *size) {
            done_before += size;
            continue;
        }
        let part = dir.join(format!("{name}.part"));
        let mut have = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        if have >= *size {
            let _ = std::fs::remove_file(&part);
            have = 0;
        }
        let mut req = client.get(format!("{REPO}/{remote}"));
        if have > 0 {
            req = req.header("Range", format!("bytes={have}-"));
        }
        let resp = req.send().await.map_err(|_| "Can't reach huggingface.co. Check your internet connection.".to_string())?;
        let status = resp.status();
        if !(status.is_success()) {
            return Err(format!("Download failed (HTTP {}).", status.as_u16()));
        }
        // 200 means the server ignored Range: start over.
        if have > 0 && status.as_u16() != 206 {
            have = 0;
        }
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(have == 0)
            .append(have > 0)
            .open(&part)
            .map_err(|e| e.to_string())?;
        let mut got = have;
        let mut last_emit = Instant::now();
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            if CANCEL_DOWNLOAD.load(Ordering::SeqCst) {
                return Err("Download cancelled.".into());
            }
            let chunk = chunk.map_err(|_| "Connection lost. Press Download to resume.".to_string())?;
            file.write_all(&chunk).map_err(|e| format!("Could not write the model: {e}"))?;
            got += chunk.len() as u64;
            if last_emit.elapsed() >= Duration::from_millis(250) {
                last_emit = Instant::now();
                let _ = app.emit("model://progress", Progress { downloaded: done_before + got, total: TOTAL_BYTES });
            }
        }
        drop(file);
        if got != *size {
            let _ = std::fs::remove_file(&part);
            return Err("The download was incomplete. Please try again.".into());
        }
        std::fs::rename(&part, &target).map_err(|e| e.to_string())?;
        done_before += size;
    }
    let _ = app.emit("model://progress", Progress { downloaded: TOTAL_BYTES, total: TOTAL_BYTES });
    Ok(())
}

// ---------------------------------------------------------------- inference

pub(crate) struct Loaded {
    session: Session,
    tokenizer: Tokenizer,
}

fn slot() -> &'static Mutex<Option<Loaded>> {
    static S: OnceLock<Mutex<Option<Loaded>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(None))
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Load the model in the background so the first check does not pay the cold-start cost.
pub fn preload() {
    if !is_installed() {
        return;
    }
    let Some(dir) = model_dir() else { return };
    std::thread::spawn(move || {
        let mut guard = slot().lock().unwrap();
        if guard.is_none() {
            if let Ok(l) = load(&dir) {
                *guard = Some(l);
                LAST_USED.store(now_secs(), Ordering::SeqCst);
            }
        }
    });
}

pub fn unload() {
    *slot().lock().unwrap() = None;
}

/// ONNX Runtime allows exactly one environment per process (building a second one fails,
/// even after the first is dropped), so create it once and reuse it for every reload.
fn ort_environment() -> Result<ort::environment::Environment, String> {
    static ENV: Mutex<Option<ort::environment::Environment>> = Mutex::new(None);
    let mut guard = ENV.lock().unwrap();
    if let Some(env) = guard.as_ref() {
        return Ok(env.clone());
    }
    let env = ort::init().with_name("textfixr").build().map_err(|e| e.to_string())?;
    *guard = Some(env.clone());
    Ok(env)
}

pub(crate) fn load(dir: &Path) -> Result<Loaded, EngineError> {
    let other = |e: &dyn std::fmt::Display| EngineError::Other(format!("Built-in model failed to load: {e}"));
    let tokenizer = Tokenizer::from_file(dir.join("tokenizer.json")).map_err(|e| other(&e))?;
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 8);
    let env = ort_environment().map_err(|e| other(&e))?;
    let mut builder = Session::builder(&env)
        .map_err(|e| other(&e))?
        .with_intra_threads(threads)
        .map_err(|e| other(&e))?;
    let session = builder.commit_from_file(dir.join("model_q4.onnx")).map_err(|e| other(&e))?;
    Ok(Loaded { session, tokenizer })
}

pub(crate) fn chat_prompt(messages: &[Msg]) -> String {
    let mut s = String::from(BOS);
    for m in messages {
        s.push_str("<|im_start|>");
        s.push_str(m.role);
        s.push('\n');
        s.push_str(&m.content);
        s.push_str("<|im_end|>\n");
    }
    s.push_str("<|im_start|>assistant\n");
    s
}

fn argmax(row: &[f32]) -> i64 {
    let mut best = 0usize;
    let mut best_v = f32::NEG_INFINITY;
    for (i, v) in row.iter().enumerate() {
        if *v > best_v {
            best_v = *v;
            best = i;
        }
    }
    best as i64
}

pub(crate) fn generate(loaded: &mut Loaded, prompt: &str, deadline: Instant) -> Result<String, EngineError> {
    let err = |e: &dyn std::fmt::Display| EngineError::Other(format!("Built-in model error: {e}"));
    let enc = loaded.tokenizer.encode(prompt, false).map_err(|e| err(&e))?;
    let prompt_ids: Vec<i64> = enc.get_ids().iter().map(|&i| i as i64).collect();
    if prompt_ids.is_empty() {
        return Err(EngineError::BadResponse);
    }

    let names: Vec<String> = loaded.session.inputs().iter().map(|i| i.name().to_string()).collect();
    let use_pos = names.iter().any(|n| n == "position_ids");

    // Zero-initialised cache state (conv state and attention KV with sequence length 0).
    let mut cache: HashMap<String, (Vec<i64>, Vec<f32>)> = HashMap::new();
    for inp in loaded.session.inputs() {
        if matches!(inp.name(), "input_ids" | "attention_mask" | "position_ids") {
            continue;
        }
        let shape: Vec<i64> = inp
            .dtype()
            .tensor_shape()
            .map(|s| s.iter().enumerate().map(|(i, &d)| if d >= 0 { d } else if i == 0 { 1 } else { 0 }).collect())
            .unwrap_or_default();
        let n: i64 = shape.iter().product();
        cache.insert(inp.name().to_string(), (shape, vec![0f32; n.max(0) as usize]));
    }

    let mut generated: Vec<u32> = Vec::new();
    let mut total_len = prompt_ids.len();
    for step in 0..MAX_NEW_TOKENS {
        if Instant::now() >= deadline {
            return Err(EngineError::Timeout(0));
        }
        let (ids, pos): (Vec<i64>, Vec<i64>) = if step == 0 {
            (prompt_ids.clone(), (0..prompt_ids.len() as i64).collect())
        } else {
            (vec![*generated.last().unwrap() as i64], vec![total_len as i64 - 1])
        };
        let n = ids.len() as i64;
        let mut feed: HashMap<String, DynTensor> = HashMap::new();
        feed.insert("input_ids".into(), Tensor::from_array((vec![1i64, n], ids)).map_err(|e| err(&e))?.upcast());
        feed.insert(
            "attention_mask".into(),
            Tensor::from_array((vec![1i64, total_len as i64], vec![1i64; total_len])).map_err(|e| err(&e))?.upcast(),
        );
        if use_pos {
            feed.insert("position_ids".into(), Tensor::from_array((vec![1i64, n], pos)).map_err(|e| err(&e))?.upcast());
        }
        for (name, (shape, data)) in &cache {
            feed.insert(name.clone(), Tensor::from_array((shape.clone(), data.clone())).map_err(|e| err(&e))?.upcast());
        }

        let outputs = loaded.session.run(feed).map_err(|e| err(&e))?;
        let (lshape, logits) = outputs["logits"].try_extract_tensor::<f32>().map_err(|e| err(&e))?;
        let vocab = *lshape.last().unwrap_or(&1) as usize;
        let next = argmax(&logits[logits.len() - vocab..]);
        for (name, value) in outputs.iter() {
            let key = name.replace("present_conv", "past_conv").replace("present.", "past_key_values.");
            if let Some(slot) = cache.get_mut(&key) {
                let (shape, data) = value.try_extract_tensor::<f32>().map_err(|e| err(&e))?;
                *slot = (shape.to_vec(), data.to_vec());
            }
        }
        drop(outputs);

        if next == EOS_ID {
            break;
        }
        generated.push(next as u32);
        total_len += 1;
    }
    loaded.tokenizer.decode(&generated, true).map_err(|e| err(&e))
}

/// Run the chat completion locally. Blocking work happens on a worker thread.
pub async fn chat(messages: &[Msg], timeout_secs: u64) -> Result<String, EngineError> {
    chat_with(messages, timeout_secs, false).await
}

/// Like `chat`, but if the reply ends after the `Corrected:` line, continue the same answer
/// with "Alternative 1:" so the popup still gets rewrites (cheap: the fix is already written).
pub async fn chat_lines(messages: &[Msg], timeout_secs: u64, want_alts: bool) -> Result<String, EngineError> {
    chat_with(messages, timeout_secs, want_alts).await
}

async fn chat_with(messages: &[Msg], timeout_secs: u64, want_alts: bool) -> Result<String, EngineError> {
    if !is_installed() {
        return Err(EngineError::Other(
            "The built-in model is not downloaded yet. Open Settings → Models to download it.".into(),
        ));
    }
    let dir = model_dir().ok_or_else(|| EngineError::Other("Model folder is not ready yet.".into()))?;
    let prompt = chat_prompt(messages);
    let deadline = Instant::now() + Duration::from_secs(timeout_secs.max(5));
    let out = tokio::task::spawn_blocking(move || {
        let mut guard = slot().lock().unwrap();
        if guard.is_none() {
            *guard = Some(load(&dir)?);
        }
        let loaded = guard.as_mut().unwrap();
        let mut r = generate(loaded, &prompt, deadline);
        if want_alts {
            if let Ok(first) = &r {
                let low = first.to_lowercase();
                if low.contains("corrected:") && !low.contains("alternative") {
                    let prefix = format!("{prompt}{}\nAlternative 1:", first.trim_end());
                    if let Ok(more) = generate(loaded, &prefix, deadline) {
                        r = Ok(format!("{}\nAlternative 1:{more}", first.trim_end()));
                    }
                }
            }
        }
        LAST_USED.store(now_secs(), Ordering::SeqCst);
        r
    })
    .await
    .map_err(|e| EngineError::Other(format!("Built-in model crashed: {e}")))?;

    // Free ~1 GB of RAM when the model has been idle for a while.
    tokio::spawn(async {
        tokio::time::sleep(IDLE_UNLOAD + Duration::from_secs(2)).await;
        if now_secs().saturating_sub(LAST_USED.load(Ordering::SeqCst)) >= IDLE_UNLOAD.as_secs() {
            unload();
        }
    });
    out.map_err(|e| match e {
        EngineError::Timeout(_) => EngineError::Timeout(timeout_secs),
        other => other,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs the downloaded model: `cargo test local_model -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn local_model_fixes_a_sentence() {
        let dir = std::env::var("TEXTFIXR_MODEL_DIR").map(PathBuf::from).unwrap_or_else(|_| {
            PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("com.textfixr.app/models/lfm2.5-1.2b-q4")
        });
        let loaded = load(&dir).expect("load");
        let msgs = vec![
            Msg { role: "system", content: super::super::prompt::system_prompt(3, crate::settings::Sensitivity::MajorOnly) },
            Msg { role: "user", content: super::super::prompt::user_prompt("Hi my nume is Talha. I'm now 27 year olde.") },
        ];
        // Unloading and loading again (idle unload, preload) must keep working.
        drop(loaded);
        let mut loaded = load(&dir).expect("reload");
        drop(load(&dir).expect("load a second copy"));
        let t = Instant::now();
        let out = generate(&mut loaded, &chat_prompt(&msgs), Instant::now() + Duration::from_secs(300)).expect("generate");
        println!("{:?}\n{out}", t.elapsed());
        assert!(!out.is_empty());
    }
}
