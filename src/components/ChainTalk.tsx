import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import type { ChainLink, ChainShown } from "../types";

/**
 * Word chain on the talk screen, as on Ella Mobile (`chain_area.dart`), its
 * parts by where the game stands:
 *
 * - The learner's turn (`turn`): Ella's word spelt out on tiles, its last
 *   letter lit, the letter their word starts with, and their words so far as
 *   dots ([ChainTurnCard]); a word heard that is no word, spelt out under it;
 *   her line; the mic, with the turn's time running down round it
 *   ([ChainRing]).
 * - The game is over (`end`): the chain, every word in a row, Ella's a click
 *   from what they mean ([ChainEndCard]), and her line; Try again, or Play
 *   again after a win, and Done in the mic's place ([ChainControls]).
 *
 * Answers are spoken only: Type instead is not offered.
 */

/** What the end card says under the chain. Mobile's "Tap" is a click here. */
export const CHAIN_CLICK_NOTE = "Click Ella's words to see what they mean.";

/** How many words of the learner's are in the chain. */
export function chainYours(shown: ChainShown): number {
  return shown.links.filter((link) => link.by === "you").length;
}

/** Ella's word on the learner's turn: the chain's last. */
export function ellasWord(shown: ChainShown): string {
  for (let i = shown.links.length - 1; i >= 0; i--) {
    if (shown.links[i].by === "ella") return shown.links[i].word;
  }
  return "";
}

// ------------------------------------------------------------- the clock

/** A turn's clock (Mobile's `ChainClock`): its time, how much of it is used,
 * and since when it has been running, if it is. Times in ms, on `Date.now`. */
export interface ChainClock {
  span: number;
  /** Used before `since`. */
  used: number;
  /** When it started running; null while it waits. */
  since: number | null;
}

/** How much of the time is left at `at`, from 1 down to 0. */
export function leftAt(clock: ChainClock, at: number): number {
  const used = clock.since === null ? clock.used : clock.used + (at - clock.since);
  if (clock.span <= 0) return 0;
  return Math.min(1, Math.max(0, 1 - used / clock.span));
}

interface ClockState {
  /** The step of the turn being timed; null outside a turn. */
  turn: number | null;
  used: number;
  since: number | null;
  timeUp: boolean;
}

/**
 * The turn's clock, as Mobile's `ChainTalk` keeps it: the whole of the
 * turn's time for each new turn, running only while `running` (the mic is
 * the learner's: not while Ella speaks or thinks, nor while the window is
 * hidden), so the learner always has all of it to speak in. A word that was
 * no word leaves the same turn, with the time it has left. `timeUp` is for
 * the turn on screen only.
 */
export function useChainClock(
  shown: ChainShown | null | undefined,
  running: boolean,
): { clock: ChainClock | null; timeUp: boolean } {
  const turn = shown?.phase === "turn" ? shown.step : null;
  const span = (shown?.seconds ?? 15) * 1000;
  const [state, setState] = useState<ClockState>({ turn: null, used: 0, since: null, timeUp: false });

  useEffect(() => {
    setState((previous) => {
      // A new turn, or none: the whole of the time, waiting.
      let next = previous.turn === turn ? previous : { turn, used: 0, since: null, timeUp: false };
      const runs = turn !== null && running && !next.timeUp;
      if (runs && next.since === null) next = { ...next, since: Date.now() };
      else if (!runs && next.since !== null) next = { ...next, used: next.used + (Date.now() - next.since), since: null };
      return next;
    });
  }, [turn, running]);

  useEffect(() => {
    const since = state.since;
    if (since === null || state.timeUp || state.turn === null) return;
    const left = Math.max(0, span - state.used - (Date.now() - since));
    const id = window.setTimeout(() => {
      setState((previous) =>
        previous.turn === state.turn && previous.since !== null
          ? { ...previous, used: span, since: null, timeUp: true }
          : previous,
      );
    }, left);
    return () => window.clearTimeout(id);
  }, [state.since, state.used, state.timeUp, state.turn, span]);

  if (turn === null || state.turn !== turn) return { clock: null, timeUp: false };
  return {
    clock: { span, used: state.timeUp ? span : state.used, since: state.timeUp ? null : state.since },
    timeUp: state.timeUp,
  };
}

/** The ring's radius and width, round the mic's 92px. */
const RING_RADIUS = 57;
const RING_STROKE = 7;
const RING_SIZE = 2 * RING_RADIUS + RING_STROKE + 2;
const RING_LENGTH = 2 * Math.PI * RING_RADIUS;

/**
 * The turn's time round the mic, as on Mobile: full as the turn begins,
 * running down clockwise to nothing, in Word chain's pale magenta over a
 * white track. It stands still while the clock waits. Never a number.
 */
export function ChainRing({ clock }: { clock: ChainClock }) {
  const [left, setLeft] = useState(() => leftAt(clock, Date.now()));
  useEffect(() => {
    setLeft(leftAt(clock, Date.now()));
    if (clock.since === null) return;
    let frame = 0;
    const tick = () => {
      const now = leftAt(clock, Date.now());
      setLeft(now);
      if (now > 0) frame = window.requestAnimationFrame(tick);
    };
    frame = window.requestAnimationFrame(tick);
    return () => window.cancelAnimationFrame(frame);
  }, [clock.span, clock.used, clock.since]);
  const centre = RING_SIZE / 2;
  return (
    <svg
      className="chain-ring"
      data-testid="chain-ring"
      data-left={left.toFixed(2)}
      width={RING_SIZE}
      height={RING_SIZE}
      viewBox={`0 0 ${RING_SIZE} ${RING_SIZE}`}
      aria-hidden="true"
    >
      <circle className="chain-ring__track" cx={centre} cy={centre} r={RING_RADIUS} strokeWidth={RING_STROKE} />
      {left > 0 && (
        <circle
          className="chain-ring__time"
          cx={centre}
          cy={centre}
          r={RING_RADIUS}
          strokeWidth={RING_STROKE}
          strokeDasharray={RING_LENGTH}
          strokeDashoffset={RING_LENGTH * (1 - left)}
          transform={`rotate(-90 ${centre} ${centre})`}
        />
      )}
    </svg>
  );
}

// ------------------------------------------------------------- the turn

/** A word spelt out on tiles; `lit` lights its last letter. */
export function ChainTiles({
  word,
  lit = false,
  tone = "plain",
  small = false,
}: {
  word: string;
  lit?: boolean;
  tone?: "plain" | "heard";
  small?: boolean;
}) {
  const letters = [...word].filter((letter) => letter.trim() !== "");
  return (
    <span className={`chain-tiles${small ? " is-small" : ""}`} aria-label={word} role="img">
      {letters.map((letter, index) => (
        <span
          key={index}
          className={`chain-tile is-${lit && index === letters.length - 1 ? "lit" : tone}`}
          aria-hidden="true"
        >
          {letter.toUpperCase()}
        </span>
      ))}
    </span>
  );
}

/**
 * The learner's turn, on a white card: "ELLA'S WORD" and a dot for each word
 * of theirs the game wants, filled for those said; her word on tiles, its
 * last letter lit; under a rule, "Your word starts with" and that letter,
 * lit; and a word heard that is no word, spelt out on grey tiles.
 */
export function ChainTurnCard({ shown }: { shown: ChainShown }) {
  const word = ellasWord(shown);
  const letter = shown.letter ?? [...word].pop() ?? "";
  const yours = chainYours(shown);
  return (
    <section className="chain-card" data-testid="chain-card">
      <div className="chain-card__head">
        <span className="chain-label">Ella's word</span>
        <span className="chain-dots" role="img" aria-label={`${yours} of ${shown.rounds}`}>
          {Array.from({ length: shown.rounds }, (_, i) => (
            <span key={i} className={`chain-dot${i < yours ? " is-said" : ""}`} aria-hidden="true" />
          ))}
        </span>
      </div>
      <ChainTiles word={word} lit />
      <hr className="chain-card__rule" />
      <div className="chain-card__starts">
        <span>Your word starts with</span>
        <span className="chain-tile is-lit" role="img" aria-label={letter.toUpperCase()}>
          {letter.toUpperCase()}
        </span>
      </div>
      {shown.heard && (
        <div className="chain-card__heard">
          <span>Ella heard</span>
          <ChainTiles word={shown.heard} tone="heard" small />
        </div>
      )}
    </section>
  );
}

// -------------------------------------------------------------- the end

/**
 * A game's end, on a white card: "YOUR CHAIN" and its words in a row, the
 * word of the learner's that ended it crossed out at its end, and under them
 * that Ella's words show what they mean. On the laptop, what one means opens
 * in a bubble under the word, over the chain, in place of Mobile's sheet: the
 * stage never moves for it, so nothing under the card is pushed onto Ella.
 * A click on the word again, or anywhere else, or Esc, closes it.
 */
export function ChainEndCard({ shown }: { shown: ChainShown }) {
  return (
    <section className="chain-card chain-end" data-testid="chain-end">
      <span className="chain-label">Your chain</span>
      <ChainWords links={shown.links} missed={shown.missed} />
      <p className="chain-end__note">{CHAIN_CLICK_NOTE}</p>
    </section>
  );
}

/** The chain's words in a row (Mobile's `ChainRow`), Ella's a click from
 * what they mean, in a bubble under the word kept inside the panel the row
 * is on; and the learner's word that ended the game, crossed out, at its
 * end. On the game's end card and in the recap's Word chain tile. */
export function ChainWords({ links, missed = null }: { links: ChainLink[]; missed?: string | null }) {
  const [open, setOpen] = useState<number | null>(null);
  const row = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (open === null) return;
    const onDown = (event: MouseEvent) => {
      const target = event.target instanceof Node ? event.target : null;
      if (target && row.current?.querySelector(`[data-link="${open}"]`)?.contains(target)) return;
      setOpen(null);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(null);
    };
    window.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, [open]);
  return (
    <div className="chain-row" ref={row}>
      {links.map((link, index) => (
        <ChainChip
          key={index}
          index={index}
          link={link}
          open={open === index}
          onOpen={() => setOpen((current) => (current === index ? null : index))}
        />
      ))}
      {missed && <span className="chain-chip is-missed">{missed}</span>}
    </div>
  );
}

/** A word in the chain: Ella's white with a magenta edge, a click from what
 * it means, in a bubble under it; the learner's on her magenta's wash. */
function ChainChip({
  index,
  link,
  open,
  onOpen,
}: {
  index: number;
  link: ChainLink;
  open: boolean;
  onOpen: () => void;
}) {
  if (link.by === "ella" && link.meaning) {
    const bubble = `chain-meaning-${index}`;
    return (
      <span className="chain-chip-wrap" data-link={index}>
        <button
          type="button"
          className={`chain-chip is-ella${open ? " is-open" : ""}`}
          aria-expanded={open}
          aria-controls={open ? bubble : undefined}
          aria-label={`${link.word}: what it means`}
          onClick={onOpen}
        >
          {link.word}
        </button>
        {open && <ChainMeaning id={bubble} link={link} />}
      </span>
    );
  }
  return <span className={`chain-chip is-${link.by}`}>{link.word}</span>;
}

/** How far the bubble under a word slides off the word's centre so that it
 * stays `margin` inside the card's edges: 0 when, centred, it already does.
 * A bubble wider than the room left starts at the card's left. */
export function bubbleShift(
  chipCentre: number,
  bubbleWidth: number,
  cardLeft: number,
  cardRight: number,
  margin = 8,
): number {
  const left = chipCentre - bubbleWidth / 2;
  const least = cardLeft + margin;
  const most = cardRight - margin - bubbleWidth;
  const placed = Math.max(least, Math.min(left, most));
  return placed - left;
}

/** The bubble with what one of Ella's words means, kept inside the card: it
 * slides as far as it must, and its pointer stays under the word. */
function ChainMeaning({ id, link }: { id: string; link: ChainLink }) {
  const bubble = useRef<HTMLSpanElement>(null);
  const [shift, setShift] = useState(0);
  useLayoutEffect(() => {
    const place = () => {
      const el = bubble.current;
      const wrap = el?.parentElement;
      const card = el?.closest(".chain-card, .recap-chain__panel");
      if (!el || !wrap || !card) return;
      const chip = wrap.getBoundingClientRect();
      const edges = card.getBoundingClientRect();
      if (edges.width <= 0 || el.offsetWidth <= 0) return;
      setShift(bubbleShift(chip.left + chip.width / 2, el.offsetWidth, edges.left, edges.right));
    };
    place();
    window.addEventListener("resize", place);
    return () => window.removeEventListener("resize", place);
  }, []);
  return (
    <span
      className="chain-meaning"
      id={id}
      role="status"
      ref={bubble}
      style={{ "--shift": `${shift}px` } as CSSProperties}
    >
      <span className="display chain-meaning__word">{link.word}</span>
      {link.meaning}
    </span>
  );
}

// ------------------------------------------------------------ controls

/** A game's end: Try again, or Play again after a win, and Done, which ends
 * the talk on its recap. As Guess it's game's end. */
export function ChainControls({
  shown,
  busy,
  onNext,
  onDone,
}: {
  shown: ChainShown;
  busy: boolean;
  onNext: () => void;
  onDone: () => void;
}) {
  return (
    <div className="guess-controls">
      <button type="button" className="guess-button" disabled={busy} onClick={onNext}>
        {shown.result === "won" ? "Play again" : "Try again"}
      </button>
      <button type="button" className="link-button" disabled={busy} onClick={onDone}>
        Done
      </button>
    </div>
  );
}

/** Home's Word chain card, beside Today's word, once the Maldives is crossed. */
export function DailyChainCard({ disabled, onStart }: { disabled: boolean; onStart: () => void }) {
  return (
    <button
      type="button"
      className="daily-chain"
      data-card="chain"
      disabled={disabled}
      aria-label="Word chain, 2 min: a word game with Ella"
      onClick={onStart}
    >
      <span className="daily-guess__text" aria-hidden="true">
        <span className="chain-label">Word chain · 2 min</span>
        <span className="display daily-guess__title">Link the words</span>
      </span>
      <span className="daily-chain__mark" aria-hidden="true">
        <span className="chain-tile is-plain">C</span>
        <span className="chain-tile is-lit">T</span>
      </span>
    </button>
  );
}
