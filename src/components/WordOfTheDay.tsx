import { SpeakingWave } from "./EllaMascot";
import type { TodayWord, WordBuilder, WordProgress, WordShown } from "../types";

/**
 * Word builder, once Word of the day, as on Ella Mobile ("Ella Modes
 * Options": Home's daily row, 2a, saying what is inside its talk, 4c; and the
 * word's card in its talk, with the row of today's words while it revises).
 * The meaning is never shown before the talk: Ella opens it by asking whether
 * the learner knows it.
 */

/** Home's daily card under Today's talk: "WORD BUILDER · 2 MIN" over the
 * word, the words it revises after it ("Revise: busy, quiet"), and how far
 * the learner is through their level's words, with Ella Mobile's wordbook
 * peeking from the corner. It leaves Home once the word has been played
 * today. */
export function DailyWordCard({
  word,
  builder,
  disabled,
  onStart,
}: {
  word: WordShown;
  builder?: WordBuilder | null;
  disabled: boolean;
  onStart: () => void;
}) {
  const revise = (word.today ?? []).filter((today) => !today.new).map((today) => today.text);
  const label = [
    `Word builder: ${word.text}, 2 min`,
    revise.length > 0 ? `Revise: ${revise.join(", ")}` : null,
    builder ? progressLine(builder) : null,
  ]
    .filter(Boolean)
    .join(". ");
  return (
    <button
      type="button"
      className="daily-word"
      data-card="word"
      disabled={disabled}
      aria-label={label}
      onClick={onStart}
    >
      <span className="daily-word__text" aria-hidden="true">
        <span className="word-label">Word builder · 2 min</span>
        <span className="display daily-word__word">{word.text}</span>
        {revise.length > 0 && <span className="daily-word__revise">Revise: {revise.join(", ")}</span>}
        {builder && (
          <span className="daily-word__progress">
            <WordProgressBar progress={builder} />
            <span className="daily-word__count">{progressLine(builder)}</span>
          </span>
        )}
      </span>
      <span className="daily-word__art" aria-hidden="true">
        <WordbookArt />
      </span>
    </button>
  );
}

/** "12 learned · 80 to go", or before any is learned, "96 to go", which
 * moves as the learner meets each day's word, as My words' ring does. */
export function progressLine(progress: WordProgress): string {
  return progress.learned > 0
    ? `${progress.learned} learned · ${progress.to_go} to go`
    : `${progress.to_go} to go`;
}

/** How far the learner is through their level's words: learned in Ella's
 * purple, met but not learned yet in a lighter one. */
export function WordProgressBar({ progress }: { progress: WordProgress }) {
  const of = Math.max(1, progress.of);
  const learned = (100 * progress.learned) / of;
  const learning = Math.min(100 - learned, (100 * progress.learning) / of);
  return (
    <span className="word-bar" aria-hidden="true">
      <span className="word-bar__learned" style={{ width: `${learned}%` }} />
      <span className="word-bar__learning" style={{ width: `${learning}%` }} />
    </span>
  );
}

/** The word's card in its talk: the word on white, and a pink disc that has
 * Ella say it. While she does, the disc shows her wave. */
export function WordCard({
  word,
  saying,
  disabled,
  onSay,
}: {
  word: WordShown;
  saying: boolean;
  disabled: boolean;
  onSay: () => void;
}) {
  const revising = word.revising;
  const label = revising ? `Revise · ${revising.at} of ${revising.of}` : "Today’s word";
  const today = word.today ?? [];
  return (
    <section className="word-card-wrap">
      <section className="word-card" aria-label={`${label}: ${word.text}`}>
        <span className="word-card__text" aria-hidden="true">
          <span className="word-label">{label}</span>
          <span className="display word-card__word">{word.text}</span>
        </span>
        <button
          type="button"
          className={`word-card__say${saying ? " is-saying" : ""}`}
          disabled={disabled}
          aria-label={`Hear “${word.text}”`}
          onClick={onSay}
        >
          {saying ? (
            <SpeakingWave />
          ) : (
            <svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true">
              <path className="word-card__cone" d="M4 9.5h3.2L12 5.5v13l-4.8-4H4z" />
              <path className="word-card__waves" d="M15.5 9a4 4 0 010 6M18 6.5a7.5 7.5 0 010 11" />
            </svg>
          )}
        </button>
      </section>
      {today.length > 0 && (
        <ol className="today-words" aria-label="Today’s words">
          {today.map((item) => (
            <li
              key={item.text}
              className={`today-words__item is-${item.state}${item.new ? " is-new" : ""}`}
              aria-label={`${item.text}: ${TODAY_STATE[item.state]}`}
            >
              {item.text}
            </li>
          ))}
        </ol>
      )}
    </section>
  );
}

/** What each state of a word on the row of today's words reads as. */
const TODAY_STATE: Record<TodayWord["state"], string> = {
  now: "now",
  next: "next",
  done: "done",
  knew: "you knew it",
  again: "back tomorrow",
};

/** A word of Ella's line as `comparable` has it: lowercase, without
 * apostrophes or the stops around it. */
function bareWord(token: string): string {
  return token
    .toLowerCase()
    .replace(/['‘’]/g, "")
    .replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, "");
}

/** Which of `tokens`, the words of Ella's line as it is drawn, are the
 * card's word in one of its forms, or another of today's words: "Brave",
 * "bravely," and "bravery!" are; "business" is never busy. A phrase ("how
 * many", "thank you") is each of its words in a row. */
export function wordFormsAt(tokens: string[], word: WordShown): Set<number> {
  const bare = tokens.map(bareWord);
  const phrases = [...word.forms, ...(word.today ?? []).map((today) => today.text)]
    .map((form) => form.toLowerCase().split(/\s+/).map(bareWord).filter(Boolean))
    .filter((parts) => parts.length > 0);
  const marked = new Set<number>();
  for (let at = 0; at < bare.length; at += 1) {
    for (const parts of phrases) {
      if (parts.every((part, offset) => bare[at + offset] === part)) {
        parts.forEach((_, offset) => marked.add(at + offset));
      }
    }
  }
  return marked;
}

/** Ella Mobile's wordbook (`word_art.dart`): an open book with a pink "a" on
 * its left page, three lines on its right and an orange ribbon by the fold,
 * in a 128×96 box whose lower right the card crops. */
export function WordbookArt() {
  return (
    <svg className="wordbook" viewBox="0 0 128 96" aria-hidden="true">
      <g transform="translate(18 30)">
        <path
          fill="#c8a5eb"
          d="M7 2Q31 -3 64 9Q96 -3 121 2Q128 3 128 10L128 77Q98 72 64 86Q30 72 0 77L0 10Q0 3 7 2Z"
        />
        <path fill="#ffffff" d="M6 9Q30 5 63 18L63 77Q33 65 6 69Q5 69 5 66L5 13Q5 10 6 9Z" />
        <path fill="#ffffff" d="M65 18Q97 5 121 9Q123 10 123 13L123 66Q123 70 120 69Q94 65 65 77Z" />
        <text className="wordbook__letter" x="20.5" y="52.6">
          a
        </text>
        <rect fill="#c8a5eb" x="78" y="39" width="30" height="3.5" rx="1.75" />
        <rect fill="#c8a5eb" x="78" y="48" width="24" height="3.5" rx="1.75" />
        <rect fill="#c8a5eb" x="78" y="57" width="28" height="3.5" rx="1.75" />
        <path fill="#ff7a00" d="M70 16L78 13.5L78 30L74 26.5L70 30Z" />
      </g>
    </svg>
  );
}
