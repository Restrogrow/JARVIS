use crate::managers::{
    history::{HistoryEntry, HistoryManager, PaginatedHistory},
    transcription_jobs::TranscriptionJobManager,
};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, State};

#[tauri::command]
#[specta::specta]
pub async fn get_history_entries(
    _app: AppHandle,
    history_manager: State<'_, Arc<HistoryManager>>,
    cursor: Option<i64>,
    limit: Option<usize>,
) -> Result<PaginatedHistory, String> {
    history_manager
        .get_history_entries(cursor, limit)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub async fn toggle_history_entry_saved(
    _app: AppHandle,
    history_manager: State<'_, Arc<HistoryManager>>,
    id: i64,
) -> Result<(), String> {
    history_manager
        .toggle_saved_status(id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub async fn get_audio_file_path(
    _app: AppHandle,
    history_manager: State<'_, Arc<HistoryManager>>,
    file_name: String,
) -> Result<String, String> {
    let path = history_manager.get_audio_file_path(&file_name);
    path.to_str()
        .ok_or_else(|| "Invalid file path".to_string())
        .map(|s| s.to_string())
}

#[tauri::command]
#[specta::specta]
pub async fn delete_history_entry(
    _app: AppHandle,
    history_manager: State<'_, Arc<HistoryManager>>,
    jobs: State<'_, Arc<TranscriptionJobManager>>,
    id: i64,
) -> Result<(), String> {
    jobs.cancel(id);
    history_manager
        .delete_entry(id)
        .await
        .map_err(|e| e.to_string())
}

/// Queues the entry to be transcribed again with the current model. Its
/// progress and outcome arrive as `TranscriptionJob` events.
#[tauri::command]
#[specta::specta]
pub fn retry_history_entry_transcription(jobs: State<'_, Arc<TranscriptionJobManager>>, id: i64) {
    jobs.retry(id);
}

/// Stops the entry's background transcription: a queued one is dropped, a
/// running one stops after the chunk it is on. The entry keeps the text it
/// had before.
#[tauri::command]
#[specta::specta]
pub fn cancel_history_entry_transcription(jobs: State<'_, Arc<TranscriptionJobManager>>, id: i64) {
    jobs.cancel(id);
}

/// Adds an audio or video file to History and queues its transcription.
/// Fails without adding anything if the file has no audio Handy can read.
#[tauri::command]
#[specta::specta]
pub async fn transcribe_file(
    jobs: State<'_, Arc<TranscriptionJobManager>>,
    path: String,
) -> Result<HistoryEntry, String> {
    let jobs = Arc::clone(&jobs);
    tauri::async_runtime::spawn_blocking(move || jobs.transcribe_file(PathBuf::from(path)))
        .await
        .map_err(|e| format!("Failed to read the file: {}", e))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub async fn update_history_limit(
    app: AppHandle,
    history_manager: State<'_, Arc<HistoryManager>>,
    limit: usize,
) -> Result<(), String> {
    let mut settings = crate::settings::get_settings(&app);
    settings.history_limit = limit;
    crate::settings::write_settings(&app, settings);

    history_manager
        .cleanup_old_entries()
        .map_err(|e| e.to_string())?;

    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn update_recording_retention_period(
    app: AppHandle,
    history_manager: State<'_, Arc<HistoryManager>>,
    period: String,
) -> Result<(), String> {
    use crate::settings::RecordingRetentionPeriod;

    let retention_period = match period.as_str() {
        "never" => RecordingRetentionPeriod::Never,
        "preserve_limit" => RecordingRetentionPeriod::PreserveLimit,
        "days3" => RecordingRetentionPeriod::Days3,
        "weeks2" => RecordingRetentionPeriod::Weeks2,
        "months3" => RecordingRetentionPeriod::Months3,
        _ => return Err(format!("Invalid retention period: {}", period)),
    };

    let mut settings = crate::settings::get_settings(&app);
    settings.recording_retention_period = retention_period;
    crate::settings::write_settings(&app, settings);

    history_manager
        .cleanup_old_entries()
        .map_err(|e| e.to_string())?;

    Ok(())
}

/// Prompt for summarising a recorded meeting.
///
/// Written for a transcript with no speaker labels — the ASR gives one
/// continuous stream of text — so it asks for what was decided rather than who
/// said what, which the model cannot know and would otherwise invent.
const MEETING_SUMMARY_PROMPT: &str = "\
You are summarising the transcript of a meeting or call.

The transcript comes from speech recognition: it has no speaker labels, it may
have mistranscribed names and numbers, and it may switch between languages.
Work with what is there — never invent a detail to fill a gap, and never
attribute something to a named person unless the transcript names them.

Write, in this order, skipping any section the transcript has nothing for:

**Summary** — 2-4 sentences on what the meeting was about and where it landed.

**Decisions** — what was actually agreed, one bullet each.

**Action items** — who does what by when, one bullet each. Write the owner as
the transcript names them, or \"unassigned\" when it does not.

**Open questions** — anything raised and left unresolved.

Reply in the language the transcript is mostly in. Plain markdown, no preamble.";

/// Summarises a recorded transcript with the configured AI provider and stores
/// the result on the entry.
///
/// This is the only step of meeting mode that needs the network, and it runs
/// long after the call — so losing connection during a meeting costs nothing.
/// The summary is saved in `post_processed_text`, the same field the history UI
/// already shows for post-processed dictations.
#[tauri::command]
#[specta::specta]
pub async fn summarize_history_entry(
    app: AppHandle,
    history_manager: State<'_, Arc<HistoryManager>>,
    id: i64,
) -> Result<HistoryEntry, String> {
    let entry = history_manager
        .get_entry_by_id(id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("History entry {id} not found"))?;

    let transcript = entry.transcription_text.trim();
    if transcript.is_empty() {
        return Err("Is recording me transcribe karne layak kuch nahi hai.".to_string());
    }

    let settings = crate::settings::get_settings(&app);
    let provider = settings
        .active_post_process_provider()
        .cloned()
        .ok_or("No AI provider selected. Settings -> AI post-processing me ek chuno.")?;
    let model = settings
        .post_process_models
        .get(&provider.id)
        .cloned()
        .unwrap_or_default();
    if model.trim().is_empty() {
        return Err(format!("Provider '{}' ka model set nahi hai.", provider.id));
    }
    let api_key = settings
        .post_process_api_keys
        .get(&provider.id)
        .cloned()
        .unwrap_or_default();

    let summary = crate::llm_client::send_chat_completion_with_schema(
        &provider,
        api_key,
        &model,
        transcript.to_string(),
        Some(MEETING_SUMMARY_PROMPT.to_string()),
        None,
        matches!(provider.id.as_str(), "custom" | "openrouter"),
    )
    .await?
    .unwrap_or_default();

    let summary = summary.trim();
    if summary.is_empty() {
        return Err("Model ne khali summary di.".to_string());
    }

    history_manager
        .update_transcription(
            id,
            entry.transcription_text.clone(),
            Some(summary.to_string()),
            Some("Meeting summary".to_string()),
            None,
        )
        .map_err(|e| e.to_string())
}

/// Starts or stops a meeting recording from the UI.
///
/// Goes through the same coordinator the hotkey uses, so the button and the
/// shortcut can't disagree about whether a meeting is running — there is one
/// state machine, not two.
#[tauri::command]
#[specta::specta]
pub fn toggle_meeting_recording(app: AppHandle) {
    crate::signal_handle::send_transcription_input(&app, "meeting", "meetings screen");
}

/// Whether a meeting is recording right now, for the button's label.
#[tauri::command]
#[specta::specta]
pub fn is_meeting_recording(
    recording_manager: State<'_, Arc<crate::managers::audio::AudioRecordingManager>>,
) -> bool {
    recording_manager.active_binding().as_deref() == Some("meeting")
}

/// How a meeting recording is doing right now, for the overlay and the
/// Meetings screen.
#[derive(serde::Serialize, specta::Type)]
pub struct MeetingStatus {
    /// A meeting is running — paused counts as running.
    pub active: bool,
    pub paused: bool,
    /// Recorded seconds, pauses excluded.
    pub elapsed_secs: u64,
}

#[tauri::command]
#[specta::specta]
pub fn meeting_status(
    recording_manager: State<'_, Arc<crate::managers::audio::AudioRecordingManager>>,
    session: State<'_, Arc<crate::meeting::MeetingSession>>,
) -> MeetingStatus {
    let paused = session.is_paused();
    MeetingStatus {
        // While paused the recorder is idle by design (the microphone is
        // released), so "is it recording" alone would read as finished.
        active: paused
            || recording_manager.active_binding().as_deref()
                == Some(crate::meeting::MEETING_BINDING_ID),
        paused,
        elapsed_secs: session.elapsed().as_secs(),
    }
}

#[tauri::command]
#[specta::specta]
pub fn pause_meeting(app: AppHandle) -> Result<(), String> {
    crate::meeting::pause(&app)
}

#[tauri::command]
#[specta::specta]
pub fn resume_meeting(app: AppHandle) -> Result<(), String> {
    crate::meeting::resume(&app)
}
