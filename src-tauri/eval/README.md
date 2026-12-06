# Built-in model prompt benchmark

`src/engine/eval.rs` runs prompt candidates for the built-in LFM2.5 1.2B model against
`cases.json` (34 sentences) and `holdout.json` (17 sentences no prompt was tuned on) and scores
errors fixed, correct text left alone, protected text kept (names, @mentions, URLs, emojis),
alternatives and latency. It uses the app's real parsing and safeguards (`engine/guard.rs`).

```powershell
$env:TEXTFIXR_MODEL_DIR="<folder with model_q4.onnx, model_q4.onnx_data, tokenizer.json>"
$env:TEXTFIXR_EVAL_IN="spec.json"; $env:TEXTFIXR_EVAL_OUT="results.json"
cargo test --release eval_prompts -- --ignored --nocapture
```

`spec.json`: `{"candidates":[{"id","system","user_template":"...{text}...","format":"json"|"lines",
"few_shot":[{"user","assistant"}],"force_alts":bool}], "cases":[...], "alternatives":2}`.

Results that chose the shipped prompt (Dec 2026, 51 sentences, CPU):

| Prompt | Errors fixed | Correct text kept | Avg time |
|---|---|---|---|
| Previous JSON prompt | 30/38 | 13/13 (with guard) | ~10 s |
| Shipped: lines format + 2 examples + continued alternatives | 37/38 | 12/13 | ~14 s |
