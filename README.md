# Jarvis

**A voice assistant for your desktop. Speak to type, speak to rewrite, speak to get things done — entirely offline for transcription.**

Jarvis started as a fork of [Handy](https://github.com/cjpais/Handy) by [cjpais](https://github.com/cjpais) (MIT), which is an excellent offline speech-to-text tool. Jarvis keeps all of that and adds an assistant layer on top: instead of only turning speech into text, it can act on what you say.

---

## What it does

### 1. Dictation — speak, and the text appears

Hold a shortcut, talk, release. The text lands wherever your cursor is, in any app. Transcription runs locally on your machine; audio is never uploaded.

### 2. Assistant mode — speak an instruction instead of text

One shortcut, two behaviours, chosen by whether you have text selected:

| You | Jarvis |
|---|---|
| Select some text, then speak *"make this formal"* | Rewrites the selection in place |
| Select some text, then speak *"Hindi me likho"* | Translates it in place |
| Select nothing, speak *"open chrome"* | Opens Chrome |
| Select nothing, speak *"what is 18% of 45000"* | Pastes the answer at your cursor |

The rewrite works without any special replace logic: the new text is pasted while your selection is still highlighted, so it simply replaces it.

### 3. Wake word — skip the shortcut entirely

Say **"Jarvis, open chrome"** and it happens. No key to press.

The whole sentence is captured in one go, so there is no two-step "wake, wait for beep, then command" dance — the wake word is stripped and the rest becomes the instruction.

> **What this costs, stated plainly:** there is no separate wake-word engine. Jarvis reuses the transcription pipeline, which means every nearby utterance is transcribed *on your machine* to find out whether it was addressed to it. Nothing leaves your computer, but it does use power. This is why the feature is **off by default** — turn it on in Settings → Debug → Wake word.

---

## Shortcuts

Defaults; all of them are changeable in Settings.

| Action | Shortcut |
|---|---|
| Dictate | `Right Shift + ;` |
| Dictate with AI cleanup | `Ctrl + Shift + Space` |
| Assistant mode | `Right Shift + '` |
| Cancel current recording | `Escape` |

**Two things worth knowing about shortcut choice**, both learned the hard way:

- **Pick a chord you can comfortably *hold*.** With the default `hold or toggle` activation, a chord you *tap* (under `hold_threshold_ms`, default 300ms) locks into toggle mode and keeps recording until you press it again. Three-key chords get tapped, because the modifiers are already down and only the last key moves.
- **Avoid side-specific modifiers unless you mean them.** `ctrl_right` matches *only* the right-hand Ctrl. It registers successfully and then silently never fires if you press the left one.

---

## Setting up the AI features

Assistant mode and wake word need a language model. Transcription stays local; only the assistant step calls out.

Settings → **AI post-processing**: pick a provider, enter an API key, choose a model. Groq's free tier is fast and works well (`openai/gpt-oss-120b`).

Without this, dictation still works, but assistant mode will log `No AI provider selected` and do nothing.

---

## Choosing a transcription model

Settings → Model. The trade-off that matters:

| Model | English | Hindi | Speed (GPU) | Size |
|---|---|---|---|---|
| Parakeet 0.6B | best (3.99 WER) | not supported | 25x | 0.6B |
| Whisper Large v3 Turbo | 4.38 | 18.85 | 3.1x | 809M |
| Whisper Large v3 | 4.03 | 17.06 | 2.0x | 1.5B |

*(WER = word error rate, lower is better. Speed is multiples of real time.)*

Parakeet is faster and slightly better at English, but it is English-only — it will mangle Hindi words rather than fail loudly (`"kholo"` becomes `"hollow"`). If you speak more than English, use a Whisper model.

Speed matters more than usual when the wake word is on, since it transcribes continuously.

---

## Building from source

Jarvis is a [Tauri](https://tauri.app) app: a Rust backend with a React frontend.

### Prerequisites (Windows)

- [Rust](https://rustup.rs/) (stable)
- [Bun](https://bun.sh/)
- Microsoft C++ Build Tools (Visual Studio 2019/2022 with the C++ workload)
- [CMake](https://cmake.org/download/) on `PATH`
- [Vulkan SDK](https://vulkan.lunarg.com/sdk/home) — needed for the GPU backend. **Its installer requires administrator rights**, so run it yourself:
  ```powershell
  winget install KhronosGroup.VulkanSDK -e
  ```

For macOS and Linux prerequisites, see [BUILD.md](BUILD.md).

### Run it

```bash
bun install
bun run tauri dev
```

The first build compiles whisper.cpp and the Vulkan shaders from C++ and takes 30–60 minutes. Later builds are incremental and take seconds.

### If disk space is tight

Build artifacts run to roughly 15–20 GB. To put them on another drive:

```powershell
$env:CARGO_TARGET_DIR = "D:\rust\target"
```

⚠️ **Then create a junction for the app's resources**, or it will panic at startup while loading the tray icon — Tauri resolves resources relative to the binary, which is now somewhere else:

```powershell
cmd /c mklink /J "D:\rust\target\debug\resources" "C:\path\to\Jarvis\src-tauri\resources"
```

`run-dev.cmd` in the repo root sets all of this up for a Windows checkout.

---

## Credits and licence

Jarvis is MIT-licensed, and so is the upstream project it builds on.

The entire transcription stack — audio capture, VAD, the model catalog, the paste pipeline, the settings UI, and much more — is the work of **[cjpais](https://github.com/cjpais)** and the [Handy](https://github.com/cjpais/Handy) contributors. If you want offline speech-to-text without the assistant layer, use Handy directly: it is well built, actively maintained, and does that job beautifully.

Upstream's documentation is still the best reference for platform-specific issues (Bluetooth microphones on macOS, Linux renderer flags, administrator apps on Windows, manual model installation). See the [Handy README](https://github.com/cjpais/Handy#readme).

To pull fixes from upstream:

```bash
git remote add upstream https://github.com/cjpais/Handy.git   # once
git pull upstream main
```
