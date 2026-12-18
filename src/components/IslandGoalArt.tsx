// The pictures the island's goals are drawn with, as Mobile's goals sheet
// draws them (`island_goal_art.dart`): each goal in its own colour, with the
// picture the app already has for it, and a green tick once it is met.
import type { CSSProperties } from "react";
import { WordbookArt } from "./WordOfTheDay";

const INK = "38, 38, 38";

/** Any locked card's grey (`ModeLook.lockedWash`). */
const LOCKED_WASH = "#E6E8E0";

/** A goal's own colours (`islandGoalColours`): the wash its picture sits
 * on, and the colour its bar fills with. */
export function goalColours(kind: string): { wash: string; strong: string } {
  switch (kind) {
    case "word":
      return { wash: "#FFE3EE", strong: "#FF3181" };
    case "news":
      return { wash: "#E7F4D6", strong: "#539105" };
    case "guess":
      return { wash: "#E8E7FD", strong: "#5146D9" };
    default:
      return { wash: "#F4EEFC", strong: "#9347DD" };
  }
}

/** A goal's picture in its 128x96 box (`IslandGoalPicture`). */
export function GoalPicture({ kind }: { kind: string }) {
  if (kind === "word") {
    return (
      <div className="goal-art goal-art--word">
        <WordbookArt />
      </div>
    );
  }
  if (kind === "news") return <NewsGoalArt />;
  if (kind === "guess") return <GuessGoalArt />;
  return <WordsGoalArt />;
}

/** Guess it's picture (`guess_art.dart`): a striped umbrella handle peeks
 * out of a crumpled paper bag with a question mark on it. */
export function GuessGoalArt() {
  const crook = "M58 -5L54 -21C52 -30 47 -34 40 -32C33 -30 30 -23 33 -17";
  return (
    <svg className="goal-art goal-art--guess" viewBox="0 0 128 96" width="128" height="96" aria-hidden="true">
      <g transform="translate(29 45) rotate(-7)">
        <path d="M0 5L7 1L12 -5L27 -3L43 -5L59 -2L77 -4L90 1L73 14Z" fill="#A73E45" />
        <path d="M62 11L57 -8" stroke="#3B32B8" strokeWidth={5} strokeLinecap="round" />
        <path d={crook} fill="none" stroke="#5146D9" strokeWidth={9} strokeLinecap="round" />
        {/* Its two bands, along the same curve so they end flush with the grip. */}
        <path d={crook} fill="none" stroke="#BEB6FF" strokeWidth={9} strokeDasharray="0 6 4 5 4 999" />
        <path d="M70 10L82 6L90 1L88 22L92 46L91 70L69 78Z" fill="#E5574A" />
        <path d="M82 6L82 37L91 70L71 77Z" fill="#C64B47" />
        <path d="M0 5L15 7L28 5L50 10L61 8L72 10L71 34L74 51L72 77L3 73L5 44L2 31Z" fill="#FF685B" />
        <path d="M0 5L15 7L28 5L50 10L61 8L72 10L71 18L55 17L47 19L26 13L17 15L1 13Z" fill="#FF9A85" />
        <path d="M27 30C29 23 43 23 43 31C43 37 35 36 35 41" fill="none" stroke="#FFF4DB" strokeWidth={4.6} strokeLinecap="round" />
        <circle cx={35} cy={47} r={2.7} fill="#FFF4DB" />
      </g>
    </svg>
  );
}

/** A goal's mark (`IslandGoalTile`): its picture in a rounded tile of its
 * own colour, cropped at the lower right as a Practice card crops it, with
 * a green tick on its corner once the goal is met. The island's game,
 * waiting for the rest (`locked`), is grey, its picture faded. */
export function GoalTile({
  kind,
  met,
  locked = false,
  size = 72,
}: {
  kind: string;
  met: boolean;
  locked?: boolean;
  size?: number;
}) {
  const unit = size / 72;
  return (
    <span
      className={`goal-tile${locked ? " is-locked" : ""}`}
      aria-hidden="true"
      data-kind={kind}
      style={
        { "--goal-tile": `${size}px`, "--goal-unit": unit, background: locked ? LOCKED_WASH : goalColours(kind).wash } as CSSProperties
      }
    >
      <span className="goal-tile__crop">
        <span className="goal-tile__picture">
          <GoalPicture kind={kind} />
        </span>
      </span>
      {met && <GoalTick />}
    </span>
  );
}

/** A met goal's tick (`IslandGoalTick`): a green disc ringed in white. */
export function GoalTick({ size = 24 }: { size?: number }) {
  return (
    <span className="goal-tick" style={{ width: size, height: size, borderWidth: (size * 2) / 24 }}>
      <svg viewBox="0 0 24 24" width={(size * 11) / 24} height={(size * 11) / 24} aria-hidden="true">
        <path d="M5 12.5l4.5 4.5L19 7.5" fill="none" stroke="#FFFFFF" strokeWidth={4} strokeLinecap="round" strokeLinejoin="round" />
      </svg>
    </span>
  );
}

/** Three of the learner's words, as the recap draws a word that is theirs
 * (`IslandWordsArt`): white pills, each with its green ticked disc and the
 * word as a line. */
function WordsGoalArt() {
  const pills: Array<[left: number, top: number, width: number, turn: number, line: number]> = [
    [36, 12, 72, 6, 28],
    [16, 38, 86, -5, 40],
    [30, 63, 78, 2, 32],
  ];
  return (
    <div className="goal-art goal-art--words">
      {pills.map(([left, top, width, turn, line]) => (
        <span key={top} className="goal-art__pill" style={{ left, top, width, transform: `rotate(${turn}deg)` }}>
          <span className="goal-art__disc">
            <svg viewBox="0 0 24 24" width={11} height={11} aria-hidden="true">
              <path d="M5 12.5l4.5 4.5L19 7.5" fill="none" stroke="#FFFFFF" strokeWidth={4} strokeLinecap="round" strokeLinejoin="round" />
            </svg>
          </span>
          <span className="goal-art__line" style={{ width: line }} />
        </span>
      ))}
    </div>
  );
}

/** News talk's picture, as Mobile's Practice first drew it (`_news` in
 * `practice_art.dart`): a newspaper on a faded one, with a headline, a green
 * photo and three lines. */
function NewsGoalArt() {
  const bar = (width: number, height: number, radius: number, color: string, gap: number) => (
    <span style={{ display: "block", width, height, borderRadius: radius, background: color, marginTop: gap }} />
  );
  const faint = `rgba(${INK}, 0.2)`;
  return (
    <div className="goal-art goal-art--news">
      <span className="goal-art__sheet goal-art__sheet--back" />
      <span className="goal-art__sheet goal-art__sheet--front">
        {bar(48, 7, 3, "#262626", 0)}
        {bar(60, 22, 3, "#68B506", 6)}
        {bar(60, 4, 2, faint, 6)}
        {bar(50, 4, 2, faint, 4)}
        {bar(56, 4, 2, faint, 4)}
      </span>
    </div>
  );
}
