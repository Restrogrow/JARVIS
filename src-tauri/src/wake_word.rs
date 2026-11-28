//! Wake-word listening: say "Jarvis ..." instead of pressing the hotkey.
//!
//! There is no separate wake-word engine here. The capture sink already runs
//! VAD and only forwards speech, so the listener reuses the ordinary recording
//! path in a loop:
//!
//!   take the mic -> wait for an utterance -> transcribe it -> does it start
//!   with the wake word? -> if so, run the rest as an assistant instruction
//!
//! Because the whole utterance is captured in one go, "Jarvis chrome kholo"
//! needs no second listening phase: the wake word is stripped and the
//! remainder is the instruction.
//!
//! The cost of this design is honest and worth stating: every nearby utterance
//! is transcribed (locally) to find out whether it was addressed to us. That is
//! why the feature is off by default.
//!
//! The listener is a guest on the microphone. A real binding always wins:
//! `try_start_recording` asks it to yield and it drops its capture mid-utterance.

use log::{debug, error, info, warn};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

use crate::audio_toolkit::VadPolicy;
use crate::managers::audio::{AudioRecordingManager, WAKE_BINDING_ID};
use crate::managers::transcription::TranscriptionManager;
use crate::settings::get_settings;
use crate::tray::{set_tray_state, TrayIconState};

/// Silence that ends an utterance. Long enough to survive the pause between
/// "Jarvis" and the command, short enough to stay responsive.
const UTTERANCE_GAP: Duration = Duration::from_millis(900);

/// Hard cap on one capture, so a noisy room can't hold the mic indefinitely.
const MAX_UTTERANCE: Duration = Duration::from_secs(15);

/// Below this there is nothing worth transcribing (16 kHz mono).
const MIN_SAMPLES: usize = 16_000 / 2; // 0.5s

/// Pause between attempts when the mic is busy or something failed.
const BACKOFF: Duration = Duration::from_millis(400);

static RUNNING: AtomicBool = AtomicBool::new(false);

/// Takes the overlay down on every exit path, including an early return or a
/// panic inside the assistant.
struct OverlayGuard(AppHandle);

impl Drop for OverlayGuard {
    fn drop(&mut self) {
        crate::utils::hide_recording_overlay(&self.0);
        set_tray_state(&self.0, TrayIconState::Idle);
    }
}

/// Starts or stops the listener to match the current settings. Safe to call
/// repeatedly; only one listener thread ever exists.
pub fn sync_with_settings(app: &AppHandle) {
    let enabled = get_settings(app).wake_word_enabled;
    if enabled {
        start(app);
    } else {
        stop();
    }
}

pub fn stop() {
    if RUNNING.swap(false, Ordering::SeqCst) {
        info!("Wake word: listening off");
    }
}

fn start(app: &AppHandle) {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return; // already listening
    }
    info!("Wake word: listening on");

    let app = app.clone();
    std::thread::Builder::new()
        .name("wake-word".into())
        .spawn(move || {
            listen_loop(&app);
            RUNNING.store(false, Ordering::SeqCst);
            info!("Wake word: listener stopped");
        })
        .map_err(|e| {
            RUNNING.store(false, Ordering::SeqCst);
            error!("Wake word: could not spawn listener: {e}");
        })
        .ok();
}

fn listen_loop(app: &AppHandle) {
    while RUNNING.load(Ordering::SeqCst) {
        match capture_utterance(app) {
            Some(samples) => handle_utterance(app, samples),
            None => std::thread::sleep(BACKOFF),
        }
    }
    // Leaving the loop while holding the mic would wedge every later recording.
    if let Some(rm) = app.try_state::<Arc<AudioRecordingManager>>() {
        let gen = rm.cancel_generation();
        rm.stop_recording(WAKE_BINDING_ID, gen);
    }
}

/// Records until the speaker stops. `None` means nothing usable was captured —
/// the mic was busy, the user's hotkey took over, or it was all silence.
fn capture_utterance(app: &AppHandle) -> Option<Vec<f32>> {
    let rm = app.try_state::<Arc<AudioRecordingManager>>()?;

    // Capturing with no model loaded would be pointless work. The model also
    // unloads on its own after `model_unload_timeout` of no dictation, so the
    // listener has to ask for it back — otherwise wake-word listening works
    // until that timer fires and then silently never triggers again.
    let tm = app.try_state::<Arc<TranscriptionManager>>()?;
    if !tm.is_model_loaded() {
        // `false`: a load failure here is background work the user never asked
        // for, so it must not raise a notice at them.
        tm.initiate_model_load(false);
        return None; // ready on a later pass
    }

    rm.reset_speech_clock();
    if rm
        .try_start_recording(WAKE_BINDING_ID, VadPolicy::Offline)
        .is_err()
    {
        // Normal: the user is dictating. Try again shortly.
        return None;
    }

    let started = Instant::now();
    let mut heard_speech = false;

    loop {
        std::thread::sleep(Duration::from_millis(50));

        if !RUNNING.load(Ordering::SeqCst) || rm.wake_yield_requested() {
            debug!("Wake word: releasing the mic");
            let gen = rm.cancel_generation();
            rm.stop_recording(WAKE_BINDING_ID, gen);
            return None;
        }

        let quiet_for = rm.ms_since_speech();
        if quiet_for != u64::MAX {
            heard_speech = true;
            if quiet_for >= UTTERANCE_GAP.as_millis() as u64 {
                break; // speaker finished
            }
        }

        if started.elapsed() >= MAX_UTTERANCE {
            debug!("Wake word: utterance hit the length cap");
            break;
        }

        // Nothing but silence for a while: stop and retake the mic, so a
        // hotkey press isn't waiting on us for longer than necessary.
        if !heard_speech && started.elapsed() >= Duration::from_secs(5) {
            let gen = rm.cancel_generation();
            rm.stop_recording(WAKE_BINDING_ID, gen);
            return None;
        }
    }

    let gen = rm.cancel_generation();
    let samples = rm.stop_recording(WAKE_BINDING_ID, gen)?;
    (samples.len() >= MIN_SAMPLES).then_some(samples)
}

fn handle_utterance(app: &AppHandle, samples: Vec<f32>) {
    let Some(tm) = app.try_state::<Arc<TranscriptionManager>>() else {
        return;
    };

    let text = match tm.transcribe_recording(samples) {
        Ok(t) => t.text,
        Err(e) => {
            debug!("Wake word: transcription failed: {e}");
            return;
        }
    };

    let settings = get_settings(app);
    let Some(instruction) = strip_wake_word(&text, &settings.wake_word) else {
        debug!("Wake word: not addressed to us");
        return;
    };

    if instruction.is_empty() {
        // Just the wake word with nothing after it.
        debug!("Wake word: heard the name but no instruction");
        return;
    }

    info!("Wake word: triggered");

    // Only now, once we know this was addressed to us. Showing anything while
    // idly listening would leave the overlay on screen permanently.
    crate::utils::show_processing_overlay(app);
    set_tray_state(app, TrayIconState::Transcribing);

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Whatever happens below, the overlay must come down.
        let _overlay = OverlayGuard(app.clone());
        let settings = get_settings(&app);
        match crate::assistant::run(&app, &settings, &instruction).await {
            Ok(crate::assistant::AssistantOutcome::Paste(text)) => {
                let app_for_paste = app.clone();
                // paste() sleeps between steps, so it must not run on the main thread.
                std::thread::Builder::new()
                    .name("wake-paste".into())
                    .spawn(move || {
                        if let Err(e) = crate::clipboard::paste(text, app_for_paste) {
                            error!("Wake word: paste failed: {e}");
                        }
                    })
                    .ok();
            }
            Ok(crate::assistant::AssistantOutcome::Done) => {}
            Err(e) => warn!("Wake word: assistant failed: {e}"),
        }
    });
}

/// Returns what was said after the wake word, or `None` if the utterance did
/// not start with it.
///
/// Whisper punctuates and capitalises freely ("Jarvis, open Chrome."), so the
/// comparison ignores case and leading punctuation.
fn strip_wake_word(text: &str, wake_word: &str) -> Option<String> {
    let wake_word = wake_word.trim();
    if wake_word.is_empty() {
        return None;
    }

    let trimmed = text.trim_start_matches(|c: char| !c.is_alphanumeric());
    let lower = trimmed.to_lowercase();
    let wake_lower = wake_word.to_lowercase();
    if !lower.starts_with(&wake_lower) {
        return None;
    }

    // The next character must be a boundary, so "jarvisd" doesn't match "jarvis".
    let rest = &trimmed[wake_lower.len()..];
    if rest.chars().next().is_some_and(|c| c.is_alphanumeric()) {
        return None;
    }

    Some(
        rest.trim_start_matches(|c: char| !c.is_alphanumeric())
            .trim()
            .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::strip_wake_word;

    #[test]
    fn strips_the_wake_word_and_punctuation() {
        assert_eq!(
            strip_wake_word("Jarvis, open Chrome.", "jarvis").as_deref(),
            Some("open Chrome.")
        );
    }

    #[test]
    fn is_case_insensitive_and_ignores_leading_punctuation() {
        assert_eq!(
            strip_wake_word("  ...JARVIS chrome kholo", "Jarvis").as_deref(),
            Some("chrome kholo")
        );
    }

    #[test]
    fn ignores_utterances_that_do_not_start_with_it() {
        assert!(strip_wake_word("open Chrome", "jarvis").is_none());
        assert!(strip_wake_word("ask jarvis about it", "jarvis").is_none());
    }

    #[test]
    fn requires_a_word_boundary() {
        assert!(strip_wake_word("jarvisd open chrome", "jarvis").is_none());
    }

    #[test]
    fn wake_word_alone_yields_an_empty_instruction() {
        assert_eq!(strip_wake_word("Jarvis.", "jarvis").as_deref(), Some(""));
    }

    #[test]
    fn an_empty_wake_word_never_matches() {
        assert!(strip_wake_word("anything", "  ").is_none());
    }
}
