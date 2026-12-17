// The pictures the island's goals are drawn with, as Mobile's goals sheet
// draws them (`island_goal_art.dart`): each goal in its own colour, with the
// picture the app already has for it, and a green tick once it is met.
import type { CSSProperties } from "react";
import { WordbookArt } from "./WordOfTheDay";

const INK = "38, 38, 38";

/** A goal's own colours (`islandGoalColours`): the wash its picture sits
 * on, and the colour its bar fills with. */
export function goalColours(kind: string): { wash: string; strong: string } {
  switch (kind) {
    case "word":
      return { wash: "#FFE3EE", strong: "#FF3181" };
    case "news":
      return { wash: "#E7F4D6", strong: "#539105" };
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
  return <WordsGoalArt />;
}

/** A goal's mark (`IslandGoalTile`): its picture in a rounded tile of its
 * own colour, cropped at the lower right as a Practice card crops it, with
 * a green tick on its corner once the goal is met. */
export function GoalTile({ kind, met, size = 72 }: { kind: string; met: boolean; size?: number }) {
  const unit = size / 72;
  return (
    <span
      className="goal-tile"
      aria-hidden="true"
      data-kind={kind}
      style={{ "--goal-tile": `${size}px`, "--goal-unit": unit, background: goalColours(kind).wash } as CSSProperties}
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
