// Streak goals (`streak_goals.rs`), as Ella Mobile shows them (#432): the
// sheet that asks for one after a talk's recap (`widgets/streak_goal.dart`),
// the goals to pick from, one a row (`StreakGoalOptions`), and the goal on
// Home's streak card (`_GoalCard`, `_StreakPill`). Every line is Mobile's.
//
// What differs from Mobile: Home has no streak sheet, so its streak card
// carries the goal, and "Pick a goal" there opens this same sheet; and a
// goal is kept on the laptop, so it is never kept aside to send later.
import { useId, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useSheet } from "./Badges";
import { EllaMascot } from "./EllaMascot";
import { FlameGlyph } from "./Sidebar";
import type { StreakGoal, StreakGoalStanding } from "../types";

/** What each goal is called beside its days (`StreakGoalOptions.sizeOf`). */
const GOAL_SIZE: Record<number, string> = {
  7: "Good",
  14: "Great",
  30: "Amazing",
  50: "Brilliant",
  100: "Legend",
  365: "Champion",
};

export function goalSize(days: number): string | null {
  return GOAL_SIZE[days] ?? null;
}

/** "1 more day", "3 more days". */
export function daysLeft(count: number): string {
  return count === 1 ? "1 more day" : `${count} more days`;
}

/** The goal that runs, not yet reached; none otherwise. */
export function runningGoal(standing: StreakGoalStanding | null | undefined): StreakGoal | null {
  const goal = standing?.goal;
  return goal && !goal.reached ? goal : null;
}

/** The goals to pick from, one a row: a flame, lit on the one picked, its
 * days and what it is called. */
export function GoalOptions({
  choices,
  picked,
  onPick,
  disabled = false,
}: {
  choices: number[];
  picked: number;
  onPick: (days: number) => void;
  disabled?: boolean;
}) {
  return (
    <div className="goal-options" role="radiogroup" aria-label="Streak goals">
      {choices.map((days) => {
        const size = goalSize(days);
        const on = days === picked;
        return (
          <button
            key={days}
            type="button"
            role="radio"
            aria-checked={on}
            aria-label={size ? `${days} days in a row, ${size}` : `${days} days in a row`}
            className={`goal-option${on ? " is-picked" : ""}`}
            disabled={disabled}
            onClick={() => onPick(days)}
          >
            <FlameGlyph className={`flame--goal${on ? "" : " is-unlit"}`} />
            <span className="display goal-option__days">{days} days</span>
            {size && <span className="goal-option__size">{size}</span>}
          </button>
        );
      })}
    </div>
  );
}

/**
 * The sheet that asks for a streak goal: "Pick a goal", or once one is
 * reached "Pick your next goal". "Set my goal" keeps the goal picked and
 * closes; a goal that could not be kept says so and stays. Asked after a
 * recap (`asked`), closing it any other way is "Not now" (`onNotNow`).
 */
export function StreakGoalSheet({
  standing,
  asked,
  onSet,
  onNotNow,
  onClose,
}: {
  standing: StreakGoalStanding;
  /** It is asking, after a recap: closing it is "Not now". */
  asked: boolean;
  /** Keeps the goal; rejects when it could not be kept. */
  onSet: (days: number) => Promise<unknown>;
  onNotNow: () => void;
  onClose: () => void;
}) {
  const choices = standing.choices ?? [];
  const reached = Boolean(standing.goal?.reached);
  const [picked, setPicked] = useState(choices[0] ?? 0);
  const [saving, setSaving] = useState(false);
  const [failed, setFailed] = useState(false);
  const done = useRef(false);
  const title = useId();
  const card = useRef<HTMLDivElement>(null);
  const close = useRef<HTMLButtonElement>(null);
  const leave = () => {
    if (done.current) return;
    done.current = true;
    if (asked) onNotNow();
    onClose();
  };
  const closeNow = useRef(leave);
  closeNow.current = leave;
  useSheet(card, close, closeNow);

  const set = async () => {
    if (saving || done.current) return;
    setSaving(true);
    setFailed(false);
    try {
      await onSet(picked);
      done.current = true;
      onClose();
    } catch {
      setFailed(true);
      setSaving(false);
    }
  };

  return createPortal(
    <div className="badge-sheet goal-sheet" data-testid="streak-goal-sheet">
      <div className="badge-sheet__scrim" onClick={leave} aria-hidden="true" />
      <div ref={card} className="badge-sheet__card goal-sheet__card" role="dialog" aria-modal="true" aria-labelledby={title}>
        <button ref={close} className="badge-sheet__close" onClick={leave} aria-label="Close">
          <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true">
            <path d="M6 6l12 12M18 6L6 18" />
          </svg>
        </button>
        <div className="goal-sheet__stage" aria-hidden="true">
          <EllaMascot variant="mentor" scale={0.5} decorative />
        </div>
        <div className="goal-sheet__body">
          <p className="goal-sheet__kicker">{reached ? "Goal reached" : "Streak goal"}</p>
          <h2 id={title} className="display goal-sheet__title">
            {reached ? "Pick your next goal" : "Pick a goal"}
          </h2>
          <p className="goal-sheet__line">
            {reached ? "Well done! Keep talking with Ella every day." : "Talk with Ella every day to reach it."}
          </p>
          <GoalOptions choices={choices} picked={picked} onPick={setPicked} disabled={saving} />
          {failed && (
            <p className="goal-sheet__failed" role="alert">
              Couldn't save that. Try again.
            </p>
          )}
          <button className="btn btn--violet goal-sheet__set" onClick={() => void set()} disabled={saving}>
            {saving ? "Saving…" : "Set my goal"}
          </button>
          <button className="btn btn--quiet goal-sheet__later" onClick={leave} disabled={saving}>
            Not now
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
}

/** The goal on Home's streak card: while one runs, "Day 4 of 7", the days
 * left and a bar; with none running and goals to choose, "Pick a goal",
 * which opens the sheet. Nothing otherwise. */
export function GoalOnStreak({
  standing,
  days,
  onPick,
}: {
  standing: StreakGoalStanding | null | undefined;
  /** The streak as Home shows it. */
  days: number;
  onPick?: () => void;
}) {
  const goal = runningGoal(standing);
  if (goal) {
    const share = Math.min(1, Math.max(0, days / goal.days));
    return (
      <div className="streak-goal" data-testid="streak-goal">
        <p className="streak-goal__label">Your goal</p>
        <div className="streak-goal__head">
          <span className="display streak-goal__day">
            Day {days} of {goal.days}
          </span>
          <span className="streak-goal__left">{daysLeft(Math.max(0, goal.days - days))}</span>
        </div>
        <div className="streak-goal__bar" aria-hidden="true">
          <i style={{ width: `${share * 100}%` }} />
        </div>
      </div>
    );
  }
  if (!onPick || !standing?.choices?.length) return null;
  return (
    <button type="button" className="streak-goal streak-goal--pick" onClick={onPick} data-testid="streak-goal-pick">
      <span className="streak-goal__label">Your goal</span>
      <span className="display streak-goal__day">Pick a goal</span>
    </button>
  );
}
