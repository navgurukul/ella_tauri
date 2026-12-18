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
    case "chain":
      return { wash: "#F9E3F5", strong: "#B8339E" };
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
  if (kind === "chain") return <ChainGoalArt />;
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

/** Word chain's picture (`chain_art.dart`): a wooden cat pulls a toy
 * alphabet block. T ends "cat" and starts "toy". */
export function ChainGoalArt() {
  const honey = "#FFC568";
  const ginger = "#CB722D";
  const walnut = "#542D36";
  const cream = "#FFF1D4";
  const magenta = "#B8339E";
  const label = "#8A1F75";
  const tail = "M48 52C66 53 67 38 60 35Q55 33 55 38";
  const cat =
    "M9 13Q9 9 12 11L22 17Q27 15 33 17L42 8Q45 5 45 10L46 29Q48 36 42 41C53 43 59 51 58 61Q58 65 53 65L17 65Q13 65 13 60Q13 51 17 44Q7 41 8 30Z";
  const wheel = (x: number, y: number, r: number) => (
    <g key={`${x}-${y}`}>
      <circle cx={x + 1.3} cy={y + 1} r={r} fill={walnut} />
      <circle cx={x} cy={y} r={r} fill={label} />
      <circle cx={x} cy={y} r={r * 0.38} fill={honey} />
    </g>
  );
  return (
    <svg className="goal-art goal-art--chain" viewBox="0 0 128 96" width="128" height="96" aria-hidden="true">
      {/* The cord sags between the bodies, clear of their wheels. */}
      <path d="M56 57Q68 69 79 58" fill="none" stroke={walnut} strokeWidth={2.6} />
      <path d={tail} transform="translate(1.5 2)" fill="none" stroke={ginger} strokeWidth={7} strokeLinecap="round" />
      <path d={tail} fill="none" stroke={honey} strokeWidth={7} strokeLinecap="round" />
      {/* A single cut-out silhouette, with a darker edge like the side of plywood. */}
      <path d={cat} transform="translate(2 2)" fill={ginger} />
      <path d={cat} fill={honey} />
      <path d="M12 15L18 19L12 22ZM36 18L42 12L42 22ZM43 46Q43 57 47 57Q49 57 50 49Z" fill={ginger} />
      <ellipse cx={21} cy={36.5} rx={12} ry={7.5} fill={cream} />
      <circle cx={16} cy={27} r={2} fill={walnut} />
      <circle cx={30} cy={26} r={2.4} fill={walnut} />
      <path d="M17.5 31Q17 30 19 30L23 30Q25 30 24 31.5L21 34Z" fill={walnut} />
      <path d="M21 33Q21 39 26 35" fill="none" stroke={walnut} strokeWidth={1.5} strokeLinecap="round" />
      <path d="M3 32L11 33M4 38L11 36M33 32L41 30M33 35L41 36" fill="none" stroke={walnut} strokeWidth={1.5} strokeLinecap="round" />
      {/* A painted collar follows the shoulder, with a brass bell below it. */}
      <path d="M18 45Q29 49 39 42" fill="none" stroke={magenta} strokeWidth={3.8} strokeLinecap="round" />
      <circle cx={23} cy={49} r={3} fill={cream} />
      {wheel(21, 66, 7.5)}
      {wheel(50, 66, 7.5)}
      <g transform="translate(76 39) rotate(-4.58)">
        {/* The top and end grain give the square block its thickness. */}
        <path d="M0.5 2L7 -6Q8 -7 11 -7L37 -7Q41 -7 40 -4L33 3Z" fill="#ED8AD0" />
        <path d="M32 2L40 -5L40 24Q40 27 38 29L32 34Z" fill={label} />
        <rect x={0} y={0} width={34} height={34} rx={3.5} fill={magenta} />
        <rect x={4} y={4} width={26} height={26} rx={1.8} fill={cream} />
        <text x={17} y={20} textAnchor="middle" dominantBaseline="central" className="goal-art__letter" fill={label}>
          T
        </text>
        {wheel(7, 35, 4.8)}
        {wheel(28, 35, 4.8)}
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
