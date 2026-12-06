<div align="center">

<img src="src-tauri/icons/128x128.png" width="96" alt="TextFixr logo" />

# TextFixr

**Fix English grammar in any Windows app with one shortcut, even offline.**

Select text in WhatsApp, Chrome, Gmail, Word, Slack or anywhere else, press <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>G</kbd>,
and pick a corrected version. TextFixr pastes it right back where you typed.

![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6?logo=windows)
![Tauri 2](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri)
![Rust](https://img.shields.io/badge/Rust-backend-B7410E?logo=rust)
![React](https://img.shields.io/badge/React-TypeScript-61DAFB?logo=react)
![Offline AI](https://img.shields.io/badge/AI-runs%20offline-0EA5E9)

### [⬇️ Download TextFixr for Windows](https://github.com/Syeed-MD-Talha/textfixr/releases/latest/download/TextFixr_0.1.0_x64-setup.exe)

<sub>Windows 10/11 · 64-bit · ~14 MB · [all releases](https://github.com/Syeed-MD-Talha/textfixr/releases)</sub>

<img src="docs/demo.gif" width="820" alt="TextFixr fixing a sentence in a chat app" />

</div>

## Features

- **Works in every app.** It uses the clipboard and simulated keys, so it needs no plugins or browser extensions.
- **One shortcut or one click.** Press <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>G</kbd> (changeable), or click the floating button that appears next to selected text. You can drag the button anywhere.
- **A fix plus alternatives.** The popup shows the correction with changes highlighted, plus natural rewrites. Press <kbd>1</kbd>–<kbd>9</kbd> or click to apply.
- **Three ways to check:**
  - **Quick Fix:** instant, rule-based, fully offline ([Harper](https://github.com/Automattic/harper)).
  - **Built-in AI:** [LFM2.5-1.2B](https://huggingface.co/LiquidAI/LFM2.5-1.2B-Instruct-ONNX) running locally with ONNX Runtime. No API key needed, and your text never leaves your PC.
  - **Your own model:** any OpenAI-compatible API, such as OpenAI, OpenRouter, Groq, Ollama, LM Studio or a llama.cpp server.
  - **Quick Fix + AI (default):** instant fixes appear first, then the AI upgrades them.
- **Auto mode (opt-in).** Checks what you type after you pause. It skips password fields and apps you exclude.
- **Keeps your voice.** Slang, names, emojis, @mentions, URLs and line breaks are left as you wrote them. "Major mistakes only" ignores casual capitalisation.
- **Private by design.** There are no accounts and no TextFixr servers. API keys are kept in Windows Credential Manager, and nothing you type is logged.
- **Native feel.** It lives in the system tray, its windows never steal focus, and it supports light and dark mode.

## Screenshots

| Suggestion popup | Settings | Models |
|---|---|---|
| <img src="docs/screenshots/popup.png" width="300" /> | <img src="docs/screenshots/settings-general.png" width="300" /> | <img src="docs/screenshots/settings-models.png" width="300" /> |

## Install

**[Download the installer](https://github.com/Syeed-MD-Talha/textfixr/releases/latest/download/TextFixr_0.1.0_x64-setup.exe)** (or pick a version from [Releases](https://github.com/Syeed-MD-Talha/textfixr/releases)) and run it. It installs per-user, so
it needs no admin rights. On first launch Settings opens: accept the privacy notice, then choose a checker:

- **No setup:** Quick Fix works right away.
- **Offline AI:** Models → **Download & use** (one-time ~853 MB download from Hugging Face).
- **Cloud or local server:** Models → pick a preset → enter your API key → **Test**.

> The installer is not code-signed yet, so Windows SmartScreen may warn on first run. Some antivirus tools also flag
> apps that use global keyboard and mouse hooks.

## How to use

| Action | How |
|---|---|
| Fix selected text | Select it, then press <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>G</kbd>, or click the floating button |
| Apply a suggestion | <kbd>1</kbd>–<kbd>9</kbd>, click, or <kbd>Enter</kbd> (use <kbd>↑</kbd>/<kbd>↓</kbd> to move) |
| Copy instead of paste | **Copy** button, or <kbd>Ctrl</kbd>+<kbd>C</kbd> in the popup |
| Close the popup | <kbd>Esc</kbd>, ×, or click anywhere else |
| Move or hide the floating button | Drag it; hover and click × to turn it off (turn it back on from the tray) |
| Pause, change mode, quit | Right-click the tray icon |

## Build from source

Prerequisites: Node 20+, Rust stable (MSVC), Visual Studio Build Tools (C++), WebView2 (preinstalled on Windows 11).

```powershell
git clone https://github.com/Syeed-MD-Talha/textfixr.git
cd textfixr
npm install
npm run tauri dev      # run in development
npm run tauri build    # installer in src-tauri/target/release/bundle/nsis
```

Tests and lint:

```powershell
cd src-tauri
cargo test
cargo clippy --tests -- -D warnings
```

## How it works

1. **Capture.** On the hotkey, TextFixr waits for you to release the keys, sends <kbd>Ctrl</kbd>+<kbd>C</kbd> to the
   focused app, reads the selection and restores your clipboard.
2. **Check.** The text goes to the chosen checker: Harper, the built-in model, or your API.
3. **Safeguards.** The app decides in code whether anything really changed. It rejects "fixes" that rewrite the whole
   sentence, drop a URL, @mention or emoji, or only swap chat slang.
4. **Apply.** It focuses the original window again and pastes your choice.

The built-in model's prompt was chosen by benchmark: 51 English sentences, including 17 held out from tuning. It fixes
37 of 38 errors and leaves correct casual text alone. See [`src-tauri/eval`](src-tauri/eval).

<details>
<summary>Project layout</summary>

```
src/                      React UI: settings, popup, floating button, toast
src-tauri/src/
  capture.rs              copy selection / paste replacement
  flow.rs                 hotkey → capture → popup → engine → apply
  engine/                 API client, built-in model (ONNX), Quick Fix (Harper), prompts, parsing, safeguards
  platform/               clipboard, keys, focus, cursor, low-level hooks, UI Automation
  selection_watch.rs      floating button
  auto_mode.rs            check-as-you-type
  tray.rs  hotkey.rs  commands.rs  windows_ui.rs
src-tauri/eval/           prompt benchmark for the built-in model
```

</details>

## Known limitations

- **English only, Windows only.**
- **Administrator apps:** apps running as administrator ignore simulated keys, so TextFixr copies the fix for you to paste.
- **Clipboard:** only text on the clipboard is preserved. Images and files are left untouched.
- **Built-in AI speed:** on CPU a check takes about 10–15 s. Cloud models are faster and more accurate.

## Credits

- [Tauri](https://tauri.app), [React](https://react.dev), [ONNX Runtime](https://onnxruntime.ai) via [`ort`](https://github.com/pykeio/ort)
- [Harper](https://github.com/Automattic/harper) (Apache-2.0) for Quick Fix
- [LFM2.5-1.2B-Instruct](https://huggingface.co/LiquidAI/LFM2.5-1.2B-Instruct-ONNX) by Liquid AI (LFM 1.0 License). It is downloaded on demand and not bundled.

## License

No license has been chosen yet. Add a `LICENSE` file (for example MIT) before publishing so others know how they may use the code.
