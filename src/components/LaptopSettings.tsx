import { useEffect, useState } from "react";
import { bridge } from "../lib/bridge";
import type { DesktopSettings } from "../types";

/** Where a reminder starts when it is first turned on: after school. */
export const DEFAULT_REMINDER = "18:00";

/**
 * How Ella behaves on this laptop while her window is closed: the tray,
 * starting with the laptop, the daily reminder and freeing memory. These are
 * the laptop's, not the learner's, so every learner sees and changes the same
 * ones. Nothing shows where there is no tray to talk about (the browser).
 */
export function LaptopSettings() {
  const [settings, setSettings] = useState<DesktopSettings | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!bridge.desktopSettings) return;
    let active = true;
    bridge
      .desktopSettings()
      .then((read) => active && setSettings(read))
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, []);

  if (!settings || !bridge.saveDesktopSettings) return null;

  // Shown at once, and put back if the backend refused it.
  async function save(next: DesktopSettings) {
    const before = settings;
    setSettings(next);
    setSaving(true);
    setError(null);
    try {
      setSettings(await bridge.saveDesktopSettings!(next));
    } catch (reason) {
      setSettings(before);
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setSaving(false);
    }
  }

  return (
    <section className="panel profile-settings" aria-labelledby="laptop-settings-title">
      <h3 className="profile-panel__title" id="laptop-settings-title">
        On this laptop
      </h3>
      <div className="settings">
        <Toggle
          label="Keep Ella running when I close the window"
          hint="She waits in the tray, ready to talk."
          checked={settings.keep_running}
          disabled={saving}
          onChange={(on) => void save({ ...settings, keep_running: on })}
        />
        <Toggle
          label="Start Ella when the laptop starts"
          hint="She gets ready in the tray before you open her."
          checked={settings.start_with_laptop}
          disabled={saving}
          onChange={(on) => void save({ ...settings, start_with_laptop: on })}
        />
        <Toggle
          label="Daily practice reminder"
          hint="On days nobody has talked with Ella yet."
          checked={settings.reminder !== null}
          disabled={saving}
          onChange={(on) => void save({ ...settings, reminder: on ? DEFAULT_REMINDER : null })}
        />
        {settings.reminder !== null && (
          <ReminderTime
            value={settings.reminder}
            disabled={saving}
            onChosen={(reminder) => void save({ ...settings, reminder })}
          />
        )}
        <Toggle
          label="Free memory when Ella is hidden"
          hint="After 30 minutes in the tray. Opening her then takes a moment."
          checked={settings.free_memory_when_hidden}
          disabled={saving}
          onChange={(on) => void save({ ...settings, free_memory_when_hidden: on })}
        />
      </div>
      {error && (
        <p className="settings__error" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}

/**
 * The reminder's time, kept only once it is chosen: when the field is left or
 * Enter is pressed. Typing a time passes through others on the way (06:00
 * before PM makes it 18:00), and each of those, kept, is a reminder that
 * could go off.
 */
function ReminderTime({
  value,
  disabled,
  onChosen,
}: {
  value: string;
  disabled: boolean;
  onChosen: (time: string) => void;
}) {
  const [draft, setDraft] = useState(value);
  // What the backend kept, after a save or a refusal, is what the field shows.
  useEffect(() => setDraft(value), [value]);

  const choose = () => {
    // Empty while a part of the time is being retyped: nothing is chosen.
    if (draft && draft !== value) onChosen(draft);
    else setDraft(value);
  };

  return (
    <label className="settings__row">
      Remind me at
      <input
        className="settings__time"
        type="time"
        value={draft}
        disabled={disabled}
        onChange={(event) => setDraft(event.target.value)}
        onBlur={choose}
        onKeyDown={(event) => {
          // Leaving the field is what keeps it, so Enter only leaves.
          if (event.key === "Enter") event.currentTarget.blur();
        }}
      />
    </label>
  );
}

function Toggle({
  label,
  hint,
  checked,
  disabled,
  onChange,
}: {
  label: string;
  hint: string;
  checked: boolean;
  disabled: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <label className="settings__row settings__toggle">
      <span className="settings__label">
        {label}
        <small className="settings__hint">{hint}</small>
      </span>
      <input
        type="checkbox"
        role="switch"
        className="switch"
        checked={checked}
        disabled={disabled}
        onChange={(event) => onChange(event.target.checked)}
      />
    </label>
  );
}
