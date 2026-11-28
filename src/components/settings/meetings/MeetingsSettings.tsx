import React, { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  Mic,
  Square,
  Sparkles,
  Trash2,
  Copy,
  Check,
  Pause,
  Play,
} from "lucide-react";
import { commands, events, type HistoryEntry } from "@/bindings";
import { SettingsGroup } from "../../ui/SettingsGroup";
import { Button } from "../../ui/Button";
import { IconButton } from "../../ui/IconButton";
import { notify } from "@/stores/noticeStore";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";

/** h:mm:ss, dropping the hours until there are any. */
function formatElapsed(total: number): string {
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const pad = (n: number) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${pad(m)}:${pad(s)}` : `${m}:${pad(s)}`;
}

/** How often the button re-checks whether a meeting is running. */
const RECORDING_POLL_MS = 1000;

/**
 * Meetings: recorded calls, their transcripts, and their AI summaries.
 *
 * Separate from History because the two are different things. History is a log
 * of dictations you already pasted somewhere; a meeting was never typed
 * anywhere, so this screen is the only place it exists.
 */
export const MeetingsSettings: React.FC = () => {
  const { t } = useTranslation();
  const [meetings, setMeetings] = useState<HistoryEntry[]>([]);
  const [status, setStatus] = useState({
    active: false,
    paused: false,
    elapsed_secs: 0,
  });
  const [loading, setLoading] = useState(true);

  const load = useCallback(async () => {
    // Meetings are rare next to dictations, so pull a wide page and filter
    // rather than adding a query for a list that will be short either way.
    const result = await commands.getHistoryEntries(null, 500);
    if (result.status === "ok") {
      setMeetings(result.data.entries.filter((e) => e.is_meeting));
    }
    setLoading(false);
  }, []);

  useEffect(() => {
    void load();
    // A meeting started by the hotkey has to show up here too.
    const unlisten = events.historyUpdatePayload.listen(() => void load());
    return () => {
      void unlisten.then((f) => f());
    };
  }, [load]);

  useEffect(() => {
    const check = async () => setStatus(await commands.meetingStatus());
    void check();
    const id = setInterval(check, RECORDING_POLL_MS);
    return () => clearInterval(id);
  }, []);

  return (
    <div className="max-w-3xl w-full mx-auto space-y-6">
      <SettingsGroup
        title={t("settings.meetings.title")}
        description={t("settings.meetings.description")}
      >
        <div className="flex items-center justify-between px-4 py-3 gap-3">
          <div className="flex items-center gap-2 min-w-0">
            {status.active && (
              <span
                className={`w-2 h-2 rounded-full shrink-0 ${
                  status.paused ? "bg-ink-3" : "bg-red-500 animate-pulse"
                }`}
              />
            )}
            <span className="text-sm text-ink-3 truncate">
              {!status.active
                ? t("settings.meetings.idle")
                : status.paused
                  ? t("settings.meetings.pausedNow")
                  : t("settings.meetings.recordingNow")}
            </span>
            {status.active && (
              <span className="text-sm font-mono tabular-nums">
                {formatElapsed(status.elapsed_secs)}
              </span>
            )}
          </div>
          <div className="flex items-center gap-2 shrink-0">
            {status.active && (
              <Button
                variant="secondary"
                size="md"
                onClick={() =>
                  void (status.paused
                    ? commands.resumeMeeting()
                    : commands.pauseMeeting())
                }
              >
                <span className="flex items-center gap-2">
                  {status.paused ? (
                    <Play width={14} height={14} />
                  ) : (
                    <Pause width={14} height={14} />
                  )}
                  {status.paused
                    ? t("settings.meetings.resume")
                    : t("settings.meetings.pause")}
                </span>
              </Button>
            )}
            <Button
              variant={status.active ? "secondary" : "primary"}
              size="md"
              onClick={() => void commands.toggleMeetingRecording()}
            >
              <span className="flex items-center gap-2">
                {status.active ? (
                  <Square width={14} height={14} />
                ) : (
                  <Mic width={14} height={14} />
                )}
                {status.active
                  ? t("settings.meetings.stop")
                  : t("settings.meetings.start")}
              </span>
            </Button>
          </div>
        </div>
      </SettingsGroup>

      <SettingsGroup title={t("settings.meetings.recorded")}>
        {loading ? (
          <p className="px-4 py-6 text-sm text-ink-3">
            {t("settings.meetings.loading")}
          </p>
        ) : meetings.length === 0 ? (
          <p className="px-4 py-6 text-sm text-ink-3">
            {t("settings.meetings.empty")}
          </p>
        ) : (
          <div className="divide-y divide-line">
            {meetings.map((m) => (
              <MeetingRow key={m.id} meeting={m} onChanged={load} />
            ))}
          </div>
        )}
      </SettingsGroup>
    </div>
  );
};

const MeetingRow: React.FC<{
  meeting: HistoryEntry;
  onChanged: () => void;
}> = ({ meeting, onChanged }) => {
  const { t, i18n } = useTranslation();
  const [summarizing, setSummarizing] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const [copied, setCopied] = useState(false);

  const when = new Date(meeting.timestamp * 1000).toLocaleString(i18n.language);
  const summary = meeting.post_processed_text;

  const summarize = async () => {
    setSummarizing(true);
    try {
      const result = await commands.summarizeHistoryEntry(meeting.id);
      if (result.status === "error") notify({ title: result.error });
      else onChanged();
    } finally {
      setSummarizing(false);
    }
  };

  const copy = async () => {
    // The summary is what someone wants to share; fall back to the raw
    // transcript when there isn't one yet.
    await writeText(summary ?? meeting.transcription_text);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  const remove = async () => {
    const result = await commands.deleteHistoryEntry(meeting.id);
    if (result.status === "error") notify({ title: result.error });
    else onChanged();
  };

  return (
    <div className="px-4 py-3 space-y-2">
      <div className="flex items-center justify-between gap-2">
        <div className="min-w-0">
          <p className="text-sm font-medium">{when}</p>
          <p className="text-xs text-ink-3">
            {t("settings.meetings.wordCount", {
              count: meeting.transcription_text.trim().split(/\s+/).length,
            })}
          </p>
        </div>
        <div className="flex items-center shrink-0">
          <IconButton
            onClick={copy}
            title={t("settings.meetings.copy")}
            disabled={!meeting.transcription_text.trim()}
          >
            {copied ? (
              <Check width={16} height={16} />
            ) : (
              <Copy width={16} height={16} />
            )}
          </IconButton>
          <IconButton
            onClick={summarize}
            active={!!summary}
            disabled={summarizing || !meeting.transcription_text.trim()}
            title={
              summarizing
                ? t("settings.history.summarizing")
                : t("settings.history.summarize")
            }
          >
            <Sparkles width={16} height={16} />
          </IconButton>
          <IconButton onClick={remove} title={t("settings.history.delete")}>
            <Trash2 width={16} height={16} />
          </IconButton>
        </div>
      </div>

      {summary && (
        <div className="rounded-md bg-mid-gray/10 p-3 text-sm whitespace-pre-wrap">
          {summary}
        </div>
      )}

      {meeting.transcription_text.trim() && (
        <>
          <p
            className={`text-sm text-ink-3 whitespace-pre-wrap ${
              expanded ? "" : "line-clamp-3"
            }`}
          >
            {meeting.transcription_text}
          </p>
          <button
            type="button"
            className="text-xs text-logo-primary hover:underline"
            onClick={() => setExpanded((v) => !v)}
          >
            {expanded
              ? t("settings.meetings.showLess")
              : t("settings.meetings.showMore")}
          </button>
        </>
      )}
    </div>
  );
};
