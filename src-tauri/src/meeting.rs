//! Pause and resume for meeting recordings.
//!
//! The recorder has no pause: it starts and it stops. Rather than teaching the
//! capture stack a third state — the most delicate code in the app, and the
//! same code ordinary dictation runs on — a pause here simply *ends the current
//! segment*, and a resume starts a new one. On stop the segments are joined and
//! transcribed as one recording.
//!
//! That is also the honest behaviour: audio during a pause is not captured,
//! which is exactly what pausing means. The join is seamless because the
//! transcriber sees one continuous buffer.

use log::{debug, info};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

use crate::audio_toolkit::VadPolicy;
use crate::managers::audio::AudioRecordingManager;

pub const MEETING_BINDING_ID: &str = "meeting";

/// Audio from segments already finished, plus how long the meeting has been
/// recording for (pauses excluded).
#[derive(Default)]
pub struct MeetingSession {
    segments: Mutex<Vec<Vec<f32>>>,
    /// Time of segments already closed.
    banked: Mutex<Duration>,
    /// When the segment currently recording began, if one is.
    segment_started: Mutex<Option<Instant>>,
    paused: AtomicBool,
}

impl MeetingSession {
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
    }

    /// Total recorded time, excluding pauses.
    pub fn elapsed(&self) -> Duration {
        let banked = *self.banked.lock().unwrap();
        match *self.segment_started.lock().unwrap() {
            Some(started) => banked + started.elapsed(),
            None => banked,
        }
    }

    /// A new meeting is starting: drop anything left from the last one.
    pub fn begin(&self) {
        self.segments.lock().unwrap().clear();
        *self.banked.lock().unwrap() = Duration::ZERO;
        *self.segment_started.lock().unwrap() = Some(Instant::now());
        self.paused.store(false, Ordering::Release);
    }

    fn close_segment(&self, samples: Vec<f32>) {
        if let Some(started) = self.segment_started.lock().unwrap().take() {
            *self.banked.lock().unwrap() += started.elapsed();
        }
        if !samples.is_empty() {
            self.segments.lock().unwrap().push(samples);
        }
    }

    /// Everything recorded so far, joined, leaving the session empty.
    pub fn take_audio(&self) -> Vec<f32> {
        let segments = std::mem::take(&mut *self.segments.lock().unwrap());
        *self.banked.lock().unwrap() = Duration::ZERO;
        *self.segment_started.lock().unwrap() = None;
        self.paused.store(false, Ordering::Release);
        segments.concat()
    }
}

/// Ends the current segment and holds its audio. The microphone is released,
/// so a dictation shortcut still works while a meeting is paused.
pub fn pause(app: &AppHandle) -> Result<(), String> {
    let session = app
        .try_state::<Arc<MeetingSession>>()
        .ok_or("Meeting session not initialised")?;
    let rm = app
        .try_state::<Arc<AudioRecordingManager>>()
        .ok_or("Recorder not initialised")?;

    if session.is_paused() {
        return Ok(()); // already paused; nothing to close
    }
    if rm.active_binding().as_deref() != Some(MEETING_BINDING_ID) {
        return Err("Koi meeting record nahi ho rahi.".to_string());
    }

    let generation = rm.cancel_generation();
    let samples = rm
        .stop_recording(MEETING_BINDING_ID, generation)
        .unwrap_or_default();
    let len = samples.len();
    session.close_segment(samples);
    session.paused.store(true, Ordering::Release);
    info!(
        "Meeting paused after {len} samples; {:?} so far",
        session.elapsed()
    );
    Ok(())
}

/// Starts a new segment. Its audio is appended to what came before.
pub fn resume(app: &AppHandle) -> Result<(), String> {
    let session = app
        .try_state::<Arc<MeetingSession>>()
        .ok_or("Meeting session not initialised")?;
    let rm = app
        .try_state::<Arc<AudioRecordingManager>>()
        .ok_or("Recorder not initialised")?;

    if !session.is_paused() {
        return Ok(());
    }

    rm.try_start_recording(MEETING_BINDING_ID, VadPolicy::Offline)
        .map_err(|e| format!("Meeting resume nahi hui: {e}"))?;
    *session.segment_started.lock().unwrap() = Some(Instant::now());
    session.paused.store(false, Ordering::Release);
    debug!("Meeting resumed");
    Ok(())
}

/// The audio to transcribe when a meeting stops: earlier segments followed by
/// the one that was still recording.
pub fn finish(app: &AppHandle, last_segment: Vec<f32>) -> Vec<f32> {
    let Some(session) = app.try_state::<Arc<MeetingSession>>() else {
        return last_segment;
    };
    session.close_segment(last_segment);
    let audio = session.take_audio();
    info!(
        "Meeting finished: {} samples ({:.1}s)",
        audio.len(),
        audio.len() as f32 / crate::audio_toolkit::constants::WHISPER_SAMPLE_RATE as f32
    );
    audio
}

#[cfg(test)]
mod tests {
    use super::MeetingSession;

    #[test]
    fn joins_segments_in_order() {
        let s = MeetingSession::default();
        s.begin();
        s.close_segment(vec![1.0, 2.0]);
        s.close_segment(vec![3.0]);
        assert_eq!(s.take_audio(), vec![1.0, 2.0, 3.0]);
    }

    #[test]
    fn taking_audio_leaves_the_session_empty() {
        let s = MeetingSession::default();
        s.begin();
        s.close_segment(vec![1.0]);
        assert_eq!(s.take_audio(), vec![1.0]);
        assert!(s.take_audio().is_empty());
    }

    #[test]
    fn begin_discards_a_previous_meeting() {
        let s = MeetingSession::default();
        s.begin();
        s.close_segment(vec![1.0]);
        s.begin();
        assert!(s.take_audio().is_empty());
    }

    #[test]
    fn empty_segments_are_not_recorded() {
        let s = MeetingSession::default();
        s.begin();
        s.close_segment(vec![]);
        s.close_segment(vec![1.0]);
        assert_eq!(s.take_audio(), vec![1.0]);
    }
}
