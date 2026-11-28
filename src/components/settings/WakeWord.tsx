import React from "react";
import { useTranslation } from "react-i18next";
import { ToggleSwitch } from "../ui/ToggleSwitch";
import { useSettings } from "../../hooks/useSettings";

interface WakeWordProps {
  descriptionMode?: "inline" | "tooltip";
  grouped?: boolean;
}

/**
 * Toggle for wake-word listening, plus the word itself.
 *
 * The word only matters while listening is on, so its input is hidden when the
 * toggle is off rather than shown disabled — one fewer dead control.
 */
export const WakeWord: React.FC<WakeWordProps> = React.memo(
  ({ descriptionMode = "tooltip", grouped = false }) => {
    const { t } = useTranslation();
    const { getSetting, updateSetting, isUpdating } = useSettings();

    const enabled = getSetting("wake_word_enabled") || false;
    const word = getSetting("wake_word") || "jarvis";

    // Kept local so every keystroke isn't a settings write; committed on blur
    // or Enter.
    const [draft, setDraft] = React.useState(word);
    React.useEffect(() => setDraft(word), [word]);

    const commit = () => {
      const next = draft.trim();
      if (!next || next === word) {
        setDraft(word); // empty is rejected by the backend; snap back
        return;
      }
      updateSetting("wake_word", next);
    };

    return (
      <div className="flex flex-col gap-2">
        <ToggleSwitch
          checked={enabled}
          onChange={(on) => updateSetting("wake_word_enabled", on)}
          isUpdating={isUpdating("wake_word_enabled")}
          label={t("settings.assistant.wakeWord.label")}
          description={t("settings.assistant.wakeWord.description")}
          descriptionMode={descriptionMode}
          grouped={grouped}
        />
        {enabled && (
          <label className="flex items-center gap-2 pl-1 text-sm">
            <span className="text-text/70">
              {t("settings.assistant.wakeWord.wordLabel")}
            </span>
            <input
              type="text"
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onBlur={commit}
              onKeyDown={(e) => {
                if (e.key === "Enter") e.currentTarget.blur();
                if (e.key === "Escape") setDraft(word);
              }}
              spellCheck={false}
              className="w-40 rounded-md border border-mid-gray/30 bg-background px-2 py-1 outline-none focus:border-logo-primary"
            />
          </label>
        )}
      </div>
    );
  },
);
