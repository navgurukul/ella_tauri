import type { GuessEnding, GuessShown } from "../types";
import { SpeakingWave } from "./EllaMascot";

/**
 * Guess it on the talk screen, as on Ella Mobile (`guess_area.dart`), its
 * parts by where the game stands:
 *
 * - Ella sets the scene (`write`): her line, and under it the learner's thing
 *   written down where only they can see it; "I've got one" in the mic's place.
 * - Ella asks, or answers the learner's question (`ask`): whose thing it is
 *   and the twelve questions as dots, her line, and the mic.
 * - Ella guesses (`guess`): Yes and No in the mic's place.
 * - The game is over (`end`): the thing on its card, with her line, a note on
 *   whether it fits the scene, and the score, shown only now; the next game
 *   and Done in the mic's place.
 */

/** What the learner's Yes and No send (`guess::YES`, `guess::NO`). */
export const GUESS_YES = "Yes, that's it!";
export const GUESS_NO = "No, it isn't.";
/** What is sent once Ella gives up should nothing be written (`guess::FORGOT`). */
export const GUESS_FORGOT = "I forgot";
/** The longest thing that may be written: a word or two. */
export const GUESS_LONGEST = 40;

/** Whether the game, as it stands, is moved on by buttons, not the mic. */
export function guessButtons(shown: GuessShown | null | undefined): boolean {
  return !!shown && shown.phase !== "ask";
}

/** The question on screen, from 1: Ella's latest in her game, the learner's next in theirs. */
export function questionOn(shown: GuessShown): number {
  const at = shown.game === "ella" ? Math.max(shown.asked, 1) : shown.asked + 1;
  return Math.min(Math.max(at, 1), Math.max(shown.max, 1));
}

/** The questions already answered, before the one on screen. */
export function answeredOf(shown: GuessShown): number {
  return shown.phase === "reveal" || shown.phase === "end"
    ? Math.min(Math.max(shown.asked, 0), shown.max)
    : questionOn(shown) - 1;
}

/** What the end card's pill says of a game ended `result` after `asked` questions. */
export function endPill(result: GuessEnding | null, asked: number): string {
  switch (result) {
    case "got":
      return `Ella got it in ${asked}`;
    case "stumped":
      return "You stumped Ella!";
    case "nofit":
      return "Ella couldn't guess";
    case "found":
      return `You got it in ${asked}!`;
    case "told":
      return "Out of questions";
    default:
      return "Game over";
  }
}

/** Home's Guess it card, beside Today's word, once Sri Lanka is crossed. */
export function DailyGuessCard({ disabled, onStart }: { disabled: boolean; onStart: () => void }) {
  return (
    <button
      type="button"
      className="daily-guess"
      data-card="guess"
      disabled={disabled}
      aria-label="Guess it, 3 min: a guessing game with Ella"
      onClick={onStart}
    >
      <span className="daily-guess__text" aria-hidden="true">
        <span className="guess-label">Guess it · 3 min</span>
        <span className="display daily-guess__title">Twelve questions</span>
      </span>
      <span className="guess-mark daily-guess__mark" aria-hidden="true">
        ?
      </span>
    </button>
  );
}

/** Whose turn the header's pill names: Ella guessing in hers, answering in theirs. */
export function GuessRole({ shown }: { shown: GuessShown }) {
  return <span className="talk-head__tag guess-role">{shown.game === "ella" ? "Guessing" : "Answering"}</span>;
}

/** Ella with her eyes shut, as she cannot see the learner's thing. */
function EyesShut() {
  return (
    <svg viewBox="0 0 24 24" width="14" height="14" aria-hidden="true" className="guess-eyes">
      <path d="M3 10.5c2.5 3.3 5.5 5 9 5s6.5-1.7 9-5" />
      <path d="M6.6 14.2l-1.6 2.1M12 15.6v2.6M17.4 14.2l1.6 2.1" />
    </svg>
  );
}

/** Where the learner writes their thing as Ella sets the scene: a line to
 * write on, under her line. What is written stays in the window till she
 * gives up. Enter is "I've got one" once something is written. */
export function GuessWrite({
  value,
  disabled,
  onChange,
  onReady,
}: {
  value: string;
  disabled: boolean;
  onChange: (value: string) => void;
  onReady: () => void;
}) {
  return (
    <div className="guess-write">
      <label className="sr-only" htmlFor="guess-write-input">
        Your thing
      </label>
      <input
        id="guess-write-input"
        className="guess-write__input"
        autoFocus
        autoComplete="off"
        spellCheck={false}
        value={value}
        maxLength={GUESS_LONGEST}
        disabled={disabled}
        placeholder="Write it here"
        onChange={(event) => onChange(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter" && value.trim()) onReady();
        }}
      />
    </div>
  );
}

/** Whose thing it is, and how far the game has come: "Question 5 of 12" and
 * twelve dots, those answered filled, the one on screen a ring. */
export function GuessProgress({ shown, written }: { shown: GuessShown; written: string }) {
  const ellas = shown.game === "ella";
  const question = questionOn(shown);
  const answered = answeredOf(shown);
  return (
    <section className="guess-card" data-testid="guess-progress">
      <div className="guess-card__head">
        <span className="guess-label">{ellas ? "Your thing" : "Ella's thing"}</span>
        {ellas ? (
          <span className="guess-unseen">
            <EyesShut />
            Ella can't see it
          </span>
        ) : (
          <span className="guess-mark" aria-hidden="true">
            ?
          </span>
        )}
      </div>
      <p className="display guess-card__thing">{ellas ? written.trim() || "?" : "Ask to find out"}</p>
      <hr className="guess-card__rule" />
      <p className="guess-card__count">
        Question {question} of {shown.max}
      </p>
      <ol className="guess-dots" aria-hidden="true">
        {Array.from({ length: shown.max }, (_, i) => (
          <li
            key={i}
            className={`guess-dot ${
              i < answered ? "is-done" : i === answered && shown.phase !== "reveal" ? "is-now" : "is-later"
            }`}
          />
        ))}
      </ol>
    </section>
  );
}

/** A game's end: the thing on its card, Ella's last line, a note on whether
 * the written thing fits the scene, and the score, shown only now. */
export function GuessEnd({ shown, line }: { shown: GuessShown; line: string }) {
  const note = shown.note.trim();
  const noted = note !== "" && (shown.result === "stumped" || shown.result === "nofit");
  // Judged, the note says whether the thing fits; not judged, it claims neither.
  const judged = shown.fit === true ? "is-fit" : shown.fit === false ? "is-nofit" : "is-unjudged";
  return (
    <section className="guess-end" data-testid="guess-end">
      <span className="guess-end__pill">{endPill(shown.result, shown.asked)}</span>
      <span className="guess-label">{shown.game === "ella" ? "Your thing" : "Ella's thing"}</span>
      {shown.word && <p className="display guess-end__word">{shown.word}</p>}
      {line && <p className="guess-end__line">{line}</p>}
      {noted && (
        <p className={`guess-note ${judged}`}>
          {judged !== "is-unjudged" && (
            <span className="guess-note__mark" aria-hidden="true">
              {judged === "is-fit" ? "✓" : "!"}
            </span>
          )}
          {note}
        </p>
      )}
      <hr className="guess-card__rule" />
      <div className="guess-score" aria-label={`Score: you ${shown.score.you}, Ella ${shown.score.ella}`}>
        <span className="guess-score__side">
          <span className="guess-score__who">You</span>
          <span className="display guess-score__points">{shown.score.you}</span>
        </span>
        <span className="guess-score__side is-ella">
          <span className="guess-score__who">Ella</span>
          <span className="display guess-score__points">{shown.score.ella}</span>
        </span>
      </div>
    </section>
  );
}

/** The buttons in the mic's place, as the game stands: "I've got one" once
 * something is written; Yes and No on Ella's guess; "Show my thing" should
 * the written thing not get through; the next game and Done at its end. */
export function GuessControls({
  shown,
  written,
  busy,
  showAgain,
  onReady,
  onAnswer,
  onShow,
  onNext,
  onDone,
}: {
  shown: GuessShown;
  written: string;
  busy: boolean;
  showAgain: boolean;
  onReady: () => void;
  onAnswer: (yes: boolean) => void;
  onShow: () => void;
  onNext: () => void;
  onDone: () => void;
}) {
  switch (shown.phase) {
    case "write":
      return (
        <div className="guess-controls">
          <button type="button" className="guess-button" disabled={busy || !written.trim()} onClick={onReady}>
            I've got one
          </button>
          <span className="guess-caption">Ella can't see what you write</span>
        </div>
      );
    case "guess":
      return (
        <div className="guess-controls guess-controls--row">
          <button type="button" className="guess-button guess-button--yes" disabled={busy} onClick={() => onAnswer(true)}>
            {GUESS_YES}
          </button>
          <button type="button" className="guess-button guess-button--no" disabled={busy} onClick={() => onAnswer(false)}>
            No
          </button>
        </div>
      );
    case "reveal":
      return showAgain ? (
        <div className="guess-controls">
          <button type="button" className="guess-button" disabled={busy} onClick={onShow}>
            Show my thing
          </button>
        </div>
      ) : null;
    case "end": {
      const learnerNext = (shown.next ?? (shown.game === "ella" ? "you" : "ella")) === "you";
      return (
        <div className="guess-controls">
          <button type="button" className="guess-button" disabled={busy} onClick={onNext}>
            {learnerNext ? "Now you guess" : "Play again"}
          </button>
          <button type="button" className="link-button" disabled={busy} onClick={onDone}>
            Done
          </button>
        </div>
      );
    }
    default:
      return null;
  }
}

/**
 * The words a beginner may start with while someone asks (Mobile's hint
 * chips): each is a tap from Ella saying it, so it can be said after her.
 */
export function GuessStarters({
  starters,
  saying,
  disabled,
  onHear,
}: {
  starters: string[];
  /** The place of the one she is saying, if any. */
  saying: number | null;
  disabled: boolean;
  onHear: (index: number) => void;
}) {
  return (
    <div className="guess-starters" role="group" aria-label="You could start with">
      {starters.map((line, index) => (
        <button
          key={line}
          type="button"
          className={`guess-starter${saying === index ? " is-saying" : ""}`}
          disabled={disabled}
          aria-label={`Hear “${line}”`}
          onClick={() => onHear(index)}
        >
          <span className="guess-starter__disc" aria-hidden="true">
            {saying === index ? (
              <SpeakingWave />
            ) : (
              <svg viewBox="0 0 24 24" width="15" height="15">
                <path className="guess-starter__cone" d="M4 9.5h3.2L12 5.5v13l-4.8-4H4z" />
                <path d="M15.5 9a4 4 0 010 6M18 6.5a7.5 7.5 0 010 11" />
              </svg>
            )}
          </span>
          <span className="display guess-starter__line">{line}</span>
        </button>
      ))}
    </div>
  );
}
