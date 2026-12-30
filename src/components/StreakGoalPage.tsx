// The streak goal page (Mobile's `screens/onboarding/streak_goal_page.dart`,
// #818): after onboarding's placement chat, a full page asks the learner to
// commit to a streak goal. A flame over the goals to pick from, one a row,
// the first picked: the flame grows and burns hotter the longer the goal,
// with a burst of sparks as each is picked. "Commit to my goal" hands the
// goal on, in days, and "Not now" hands on 0. It stands still where the
// laptop asks for less motion. Every line, size and colour is Mobile's.
//
// What differs from Mobile: no Hindi under the lines, as nowhere on the
// desktop has it; and Esc is "Not now", as Android's Back is.
import { useEffect, useId, useRef, useState } from "react";
import { GoalOptions, goalSize } from "./StreakGoal";
import type { StreakGoalStanding } from "../types";

/** The goals a streak not yet begun can aim at (Mobile's `firstStreakGoals`):
 * the first of the ladder. */
export const FIRST_STREAK_GOALS = [7, 14, 30];

/**
 * The goals the page offers a learner whose placement chat is over, or null
 * when it is not for them: with the map off, a goal already set, "Not now"
 * already said, or a chat that turned to support (Mobile's `afterFirstTalk`).
 * A streak not yet begun, as when the chat was skipped, has the first goals.
 */
export function goalPageChoices(standing: StreakGoalStanding | null | undefined): number[] | null {
  if (!standing || standing.goal) return null;
  const choices = standing.choices ?? [];
  if (choices.length === 0) return FIRST_STREAK_GOALS;
  return standing.ask ? choices : null;
}

/** The line under the title, for the goal picked (`lineFor`). */
export function goalPageLine(days: number): string {
  const size = goalSize(days);
  const line = `Talk with Ella ${days} days in a row.`;
  return size ? `${line} ${size}!` : line;
}

type Rgb = [number, number, number];

const ORANGE: Rgb = [0xff, 0x7a, 0x00];
const PINK: Rgb = [0xff, 0x31, 0x81];
const CORE_COOL: Rgb = [0xff, 0xd5, 0x47];
const CORE_HOT: Rgb = [0xff, 0xa6, 0x3d];

function mix(from: Rgb, to: Rgb, at: number): string {
  const part = (i: number) => Math.round(from[i] + (to[i] - from[i]) * at);
  return `rgb(${part(0)}, ${part(1)}, ${part(2)})`;
}

/** The flame's fill and core at `heat`, 0 for the nearest goal to 1 for the
 * furthest: orange to a hot pink (`flameAt`). */
export function flameAt(heat: number): { color: string; core: string } {
  const hot = Math.min(1, Math.max(0, heat));
  return { color: mix(ORANGE, PINK, hot * 0.85), core: mix(CORE_COOL, CORE_HOT, hot) };
}

/** How tall the flame stands on a page `height` tall (`_StreakGoalPageState`):
 * a fifth of the page, between a short laptop's and a tall one's; on a page
 * too short for that, a small one, so every goal shows without scrolling. */
export function flameHeight(height: number): { flame: number; tight: boolean } {
  const tight = height < 620;
  const flame = tight ? Math.min(62, Math.max(40, height * 0.1)) : Math.min(172, Math.max(84, height * 0.21));
  return { flame, tight };
}

/** The flame's pose at `t` through a round of its flicker (`FlamePose.at`). */
function poseAt(t: number) {
  const a = 2 * Math.PI * t;
  const lift = 0.05 * Math.sin(2 * a) + 0.02 * Math.sin(5 * a);
  return {
    sway: 0.045 * Math.sin(a) + 0.015 * Math.sin(3 * a),
    stretch: 1 + lift,
    width: 1 - lift / 2,
    ember: 1 + 0.12 * Math.sin(3 * a) ** 2,
  };
}

const FLICKER_MS = 1600;
const MOVE_MS = 420;
const BURST_MS = 700;
const SPARKS = 9;

/** Flutter's `Curves.easeOutBack`. */
function easeOutBack(x: number): number {
  const c1 = 1.70158;
  const c3 = c1 + 1;
  return 1 + c3 * (x - 1) ** 3 + c1 * (x - 1) ** 2;
}

function easeOutCubic(x: number): number {
  return 1 - (1 - x) ** 3;
}

function lessMotion(): boolean {
  return typeof window !== "undefined" && window.matchMedia?.("(prefers-reduced-motion: reduce)").matches === true;
}

const SILHOUETTE =
  "M23.7 4.1C25.1 2.4 27.6 3 28.1 5.3C29.8 13.6 31.2 22.6 39 28.8C41.1 26.8 42 23.5 42.7 20.9C43.5 18.1 46 17.6 47.7 19.7C53.6 26.8 57 35 57 44.5C57 59.9 46 69 30 69C14.2 69 3 59.3 3 45.3C3 32.8 11.8 18.6 23.7 4.1Z";
const EMBER =
  "M26.2 33.6C27.6 32 29.7 32.5 30.4 34.6C32.2 39.7 35.9 43.3 39.3 46.9C42 49.7 43.3 51.7 43.3 54.5C43.3 60 38.6 63.1 30.6 63.1C22.5 63.1 17 59.2 17 53.1C17 46.3 21 39.6 26.2 33.6Z";

/**
 * The flame on its glow, as big and as hot as `heat` says, burning, with a
 * burst of sparks each time `burst` changes (`_Stage`, `_Sparks`,
 * `BurningFlame`). Drawn only: it keeps its box, so nothing beside it moves.
 */
function FlameStage({ height, heat, burst, still }: { height: number; heat: number; burst: number; still: boolean }) {
  const glow = useId();
  const [now, setNow] = useState(0);
  // The heat moves to the goal picked from where it stood, overshooting a
  // little as it lands; the sparks fly from the moment it was picked.
  const move = useRef({ from: heat, to: heat, at: -Infinity });
  const sparks = useRef({ burst, at: -Infinity });
  const started = useRef<number | null>(null);
  const clock = () => (typeof performance !== "undefined" ? performance.now() : Date.now());
  if (move.current.to !== heat) {
    const shown = heatAt(move.current, clock());
    move.current = { from: shown, to: heat, at: clock() };
  }
  if (sparks.current.burst !== burst) sparks.current = { burst, at: clock() };

  useEffect(() => {
    if (still || typeof requestAnimationFrame === "undefined") return undefined;
    let frame = 0;
    const tick = () => {
      started.current ??= clock();
      setNow(clock());
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [still]);

  // Each frame, and each pick, is drawn as it stands now.
  const time = still ? Infinity : Math.max(now, clock());
  const shownHeat = still ? heat : heatAt(move.current, time);
  const { color, core } = flameAt(shownHeat);
  // The nearest goal's flame is three quarters of the furthest's.
  const size = height * (0.75 + 0.25 * shownHeat);
  const flameWidth = (size * 5) / 6;
  const stageHeight = height * 1.25;
  const width = height * 2;
  const pose = still || started.current === null ? poseAt(0) : poseAt(((time - started.current) % FLICKER_MS) / FLICKER_MS);
  const burstAt = still ? 1 : (time - sparks.current.at) / BURST_MS;
  const from = { x: width / 2, y: stageHeight - size * 0.45 };
  const out = easeOutCubic(Math.min(1, Math.max(0, burstAt)));

  return (
    <svg
      className="goal-page__flame"
      data-testid="streak-goal-flame"
      data-heat={heat.toFixed(2)}
      width={width}
      height={stageHeight}
      viewBox={`0 0 ${width} ${stageHeight}`}
      aria-hidden="true"
    >
      <defs>
        <radialGradient id={glow}>
          <stop offset="0" stopColor={color} stopOpacity={0.26} />
          <stop offset="1" stopColor={color} stopOpacity={0} />
        </radialGradient>
      </defs>
      <circle cx={width / 2} cy={stageHeight + size * 0.08 - size * 0.75} r={size * 0.75} fill={`url(#${glow})`} />
      {burstAt > 0 && burstAt < 1 && (
        <g fill={color} opacity={1 - burstAt} data-testid="streak-goal-sparks">
          {Array.from({ length: SPARKS }, (_, i) => {
            // Fanned over the upper half, a little uneven so it reads as fire.
            const angle = Math.PI * (1.08 + (0.84 * i) / (SPARKS - 1));
            const reach = size * (0.62 + (0.22 * ((i * 7) % 4)) / 3) * out;
            return (
              <circle
                key={i}
                cx={from.x + Math.cos(angle) * reach}
                cy={from.y + Math.sin(angle) * reach}
                r={size * 0.034 * (1 - burstAt * 0.5)}
              />
            );
          })}
        </g>
      )}
      <g
        transform={`translate(${width / 2} ${stageHeight}) rotate(${(pose.sway * 180) / Math.PI}) scale(${pose.width} ${pose.stretch})`}
      >
        <svg x={-flameWidth / 2} y={-size} width={flameWidth} height={size} viewBox="0 0 60 72" overflow="visible">
          <path d={SILHOUETTE} fill={color} />
          <path d={EMBER} fill={core} transform={`translate(30 63.1) scale(1 ${pose.ember}) translate(-30 -63.1)`} />
        </svg>
      </g>
    </svg>
  );
}

function heatAt(move: { from: number; to: number; at: number }, time: number): number {
  const share = (time - move.at) / MOVE_MS;
  if (share >= 1) return move.to;
  if (share <= 0) return move.from;
  return move.from + (move.to - move.from) * easeOutBack(share);
}

/**
 * The page. `onDone` is handed the goal committed to, in days, or 0 for
 * "Not now", once: the page then stays as it is until it is gone.
 */
export function StreakGoalPage({ choices, onDone }: { choices: number[]; onDone: (days: number) => void }) {
  const [picked, setPicked] = useState(choices[0]);
  const [burst, setBurst] = useState(0);
  const [done, setDone] = useState(false);
  const [pageHeight, setPageHeight] = useState(() => (typeof window !== "undefined" ? window.innerHeight : 800));
  const finished = useRef(false);
  const title = useId();
  const still = lessMotion();

  // The goals changed under the page: one no longer offered is no longer picked.
  const shown = choices.includes(picked) ? picked : choices[0];
  const last = choices.length - 1;
  const heat = last < 1 ? 0 : choices.indexOf(shown) / last;

  const leave = (days: number) => {
    if (finished.current) return;
    finished.current = true;
    setDone(true);
    onDone(days);
  };
  const leaveNow = useRef(leave);
  leaveNow.current = leave;

  useEffect(() => {
    const resized = () => setPageHeight(window.innerHeight);
    const key = (event: KeyboardEvent) => {
      if (event.key === "Escape") leaveNow.current(0);
    };
    window.addEventListener("resize", resized);
    window.addEventListener("keydown", key);
    return () => {
      window.removeEventListener("resize", resized);
      window.removeEventListener("keydown", key);
    };
  }, []);

  const pick = (days: number) => {
    if (finished.current || days === shown) return;
    setPicked(days);
    if (!still) setBurst((count) => count + 1);
  };

  const { flame, tight } = flameHeight(pageHeight);
  return (
    <section className={`goal-page${tight ? " is-tight" : ""}`} data-testid="streak-goal-page" aria-labelledby={title}>
      <div className="goal-page__scroll">
        <div className="goal-page__body">
          <h1 id={title} className="display goal-page__title">
            Commit to a streak goal
          </h1>
          <p className="goal-page__line" aria-live="polite">
            {goalPageLine(shown)}
          </p>
          <div className="goal-page__stage" style={{ marginTop: tight ? 2 : flame * 0.22, marginBottom: tight ? 6 : flame * 0.2 }}>
            <FlameStage height={flame} heat={heat} burst={burst} still={still} />
          </div>
          <GoalOptions choices={choices} picked={shown} onPick={pick} disabled={done} />
        </div>
      </div>
      <div className="goal-page__foot">
        <button type="button" className="btn goal-page__commit" onClick={() => leave(shown)} disabled={done}>
          {done ? "Saving…" : "Commit to my goal"}
        </button>
        <button type="button" className="btn btn--quiet goal-page__later" onClick={() => leave(0)} disabled={done}>
          Not now
        </button>
      </div>
    </section>
  );
}
