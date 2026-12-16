import { useMemo, type CSSProperties } from "react";
import { paintLand, paintTrail, tideOf } from "../lib/islandArt/scenery";
import { LOOKS, MAP, SHADOW, Trail, lookOf, shoreOf, type IslandLook } from "../lib/islandLook";
import type { GoalView, IslandCrossing, IslandStats, PathView } from "../types";
import { IslandArt } from "./IslandArt";

/**
 * The island map, ported from Ella Mobile (`island_map.dart`,
 * `islands_screen.dart`, `island_recap_card.dart`): the island the learner
 * is on, its trail of stops, what crossing it takes, and every island on
 * the route. The backend says where they are (`PathView`); this only draws.
 *
 * Each island's scenery, landmark and trail stones are Mobile's own
 * painters, ported (`lib/islandArt`). Mobile's games are not here yet.
 */

/** What a stop on the trail shows (`StopState`). */
export type StopState = "ahead" | "current" | "ready" | "waiting" | "cleared";

/** Talks towards Ella's next lesson that make up a stop. */
const TALKS_A_STOP = 2;

/** What stop `k` of the island the learner is on shows: the next stop to
 * clear is theirs, with Ella on it once her lesson is ready; once the path
 * is walked they wait on its last stop until the goals are met. */
export function stopState(path: PathView, stops: number, k: number): StopState {
  const walked = Math.min(path.walked, stops);
  if (!path.done && walked < stops && k === walked) return path.ready ? "ready" : "current";
  if (!path.done && walked >= stops && k === stops - 1) return "waiting";
  return k < walked ? "cleared" : "ahead";
}

/** A goal's name, as Mobile's `islandGoalLabel` has it, in the laptop's words. */
export function goalLabel(kind: string): string {
  switch (kind) {
    case "words":
      return "Your words";
    case "word":
      return "Word builder";
    case "news":
      return "News talk";
    default:
      return kind;
  }
}

/** How a goal is moved, under its name, when there is something to say.
 *  As Mobile's goals sheet, Word builder's says nothing once the goal is met,
 *  nor while today's word is still to play (`wordToday`): its button is there. */
function goalHint(goal: GoalView, lap: number | undefined, wordToday: boolean): string | undefined {
  if (goal.kind === "words") {
    return lap !== undefined && lap > 1
      ? "Make new words yours on this lap by saying them in two talks."
      : "Say a word in two talks to make it yours.";
  }
  if (goal.kind === "news") return "A News talk or a Word builder talk counts. One of each a day.";
  if (goal.have >= goal.need || wordToday) return undefined;
  return "One a day. A new one comes tomorrow.";
}

/** What crossing an island took, in a line: "6 talks · 4 lessons · 12 words · 9 min". */
export function islandStatsLine(stats: IslandStats): string {
  const count = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
  return [
    count(stats.talks, "talk", "talks"),
    count(stats.lessons, "lesson", "lessons"),
    count(stats.words, "word", "words"),
    `${stats.minutes} min`,
  ].join(" · ");
}

/** The island the learner is on, as the path names it, and its look. */
function islandHere(path: PathView): { name: string; stops: number; look: IslandLook } {
  const here = path.islands[path.island];
  const name = here?.name ?? LOOKS[path.island]?.name ?? "";
  return { name, stops: here?.stops ?? 0, look: lookOf(path.island, name) };
}

/** What the learner's stop says: how far to Ella's lesson, or what is left. */
function stopTag(path: PathView, state: StopState): string | null {
  if (state === "ready") return "Lesson ready";
  if (state === "waiting") return "Finish the goals";
  // With no count sent there is nothing to count down: `part` 0 alone would
  // read as two talks to go.
  if (state !== "current" || path.talks_left === undefined) return null;
  const left = path.talks_left;
  return `${left} more ${left === 1 ? "talk" : "talks"}`;
}

/* ------------------------------------------------------------ Home strip --- */

/** Home's island card: where the learner is, and the way to the map. */
export function IslandStrip({ path, onOpen }: { path: PathView; onOpen: () => void }) {
  const { name, stops, look } = islandHere(path);
  return (
    <section className="card card--island" style={{ "--island": look.color, "--island-deep": look.deep } as CSSProperties}>
      <p className="eyebrow">Island map</p>
      <h4 className="card--island__name">
        {name}
        {path.lap !== undefined && path.lap > 1 && <span className="island-chip">Lap {path.lap}</span>}
      </h4>
      <ol className="island-dots" aria-label={`Stop ${Math.min(path.walked, stops)} of ${stops} cleared`}>
        {Array.from({ length: stops }, (_, k) => (
          <li key={k} className={`island-dot is-${stopState(path, stops, k)}`} />
        ))}
      </ol>
      <ul className="island-goals island-goals--small">
        {path.goals.map((goal) => (
          <GoalRow key={goal.kind} goal={goal} />
        ))}
      </ul>
      <button className="btn btn--violet btn--block" onClick={onOpen}>
        Open the map
      </button>
    </section>
  );
}

/* ------------------------------------------------------------- the map --- */

export function IslandMapScreen({
  path,
  busy,
  onLesson,
  onTalk,
  onWord,
  wordToday,
  onNews,
  newsToday,
}: {
  path: PathView;
  busy: boolean;
  /** Ella's lesson, once she has one ready. */
  onLesson: () => void;
  /** Today's talk. */
  onTalk: () => void;
  /** Word builder, while today's word is still to play. */
  onWord: () => void;
  wordToday: boolean;
  /** News talk, while Home offers today's story. */
  onNews: () => void;
  newsToday: boolean;
}) {
  const { name, stops, look } = islandHere(path);
  const goalsMet = path.goals.every((goal) => goal.have >= goal.need);
  // As Mobile's goals sheet: a goal that counts the day's talks leads
  // straight to that talk while Home still offers it.
  const owed = (kind: string) => !goalsMet && path.goals.some((goal) => goal.kind === kind && goal.have < goal.need);
  return (
    <div className="screen screen--scroll screen--islands" data-screen="islands">
      <header className="islands-head">
        <div>
          <p className="eyebrow">
            Island {path.island + 1} of {path.islands.length}
          </p>
          <h1 className="display page-title">{name}</h1>
        </div>
        <div className="islands-head__chips">
          {path.lap !== undefined && path.lap > 1 && <span className="island-chip">Lap {path.lap}</span>}
          <span className="island-chip">
            Path {Math.min(path.walked, stops)}/{stops}
          </span>
        </div>
      </header>

      <div className="islands-grid">
        <IslandDrawing path={path} look={look} stops={stops} />

        <div className="islands-side">
          <section className="card island-panel">
            <h3 className="island-panel__title">{path.done ? "Crossed!" : "To cross the island"}</h3>
            <p className="island-panel__note">Each stop: two talks, then a lesson with Ella.</p>
            <ul className="island-goals">
              {path.goals.map((goal) => (
                <GoalRow key={goal.kind} goal={goal} hint={goalHint(goal, path.lap, wordToday)} />
              ))}
            </ul>
            {!path.done && (
              <div className="island-panel__actions">
                <button
                  className="btn btn--violet btn--talk"
                  disabled={busy}
                  onClick={path.ready ? onLesson : onTalk}
                >
                  {path.ready ? "Start the lesson" : "Start talking"}
                </button>
                {/* Word builder moves a News talk goal too, offline or on. */}
                {wordToday && (owed("word") || owed("news")) && (
                  <button className="btn btn--quiet" disabled={busy} onClick={onWord}>
                    Word builder
                  </button>
                )}
                {newsToday && owed("news") && (
                  <button className="btn btn--quiet" disabled={busy} onClick={onNews}>
                    News talk
                  </button>
                )}
              </div>
            )}
          </section>

          <IslandsList path={path} />
        </div>
      </div>
    </div>
  );
}

/** One island drawn as Mobile's map draws it: its sea, its shore, its land,
 * the trail across it and the stops along the trail. */
function IslandDrawing({ path, look, stops }: { path: PathView; look: IslandLook; stops: number }) {
  const trail = useMemo(() => new Trail(look), [look]);
  const shore = shoreOf(look.name);
  const seats = useMemo(() => trail.seats(look, stops), [trail, look, stops]);
  const states = seats.map((_, k) => stopState(path, stops, k));
  const points = useMemo(() => seats.map((seat) => trail.at(seat)), [trail, seats]);
  const lit = litTo(path, seats, trail.length, stops);
  const land = useMemo(() => paintLand(look), [look]);
  const statesKey = states.join(",");
  const stones = useMemo(
    () => paintTrail(look, path.island, trail, points, statesKey.split(",") as StopState[], lit),
    [look, path.island, trail, points, statesKey, lit],
  );
  const pad = 24;
  const height = look.height + pad * 2;
  return (
    <figure className="island-drawing" style={{ background: look.water }}>
      <svg
        viewBox={`0 ${-pad} ${MAP.width} ${height}`}
        role="img"
        aria-label={`${look.name}: ${Math.min(path.walked, stops)} of ${stops} stops cleared`}
      >
        {/* The tide breaks on the shore under the land, swelling and easing. */}
        {tideOf(look.name).map(([width, swell, color], k) => (
          <path
            key={k}
            d={look.shore}
            className={swell > 0 ? "island-tide island-tide--swell" : "island-tide"}
            stroke={color}
            strokeWidth={width}
            style={{ "--tide": `${width}px`, "--tide-swell": `${swell}px` } as CSSProperties}
          />
        ))}
        <IslandArt marks={land.under} />
        <path d={look.shore} fill={SHADOW} transform={`translate(${shore.shadow[0]} ${shore.shadow[1]})`} />
        <path d={look.shore} fill={look.ray} transform={`translate(0 ${shore.edge})`} />
        <path d={look.shore} fill={look.tile} />
        <IslandArt marks={land.over} />
        <IslandArt marks={stones} />
        {points.map(([x, y], k) =>
          states[k] === "ahead" || states[k] === "cleared" ? null : (
            <Stop key={k} x={x} y={y} state={states[k]} part={path.part} look={look} tag={stopTag(path, states[k])} />
          ),
        )}
      </svg>
    </figure>
  );
}

/** How far along the trail its stones are lit in the island's colours, as
 * Mobile's map lights them (`IslandMapLayout.lit`): all of it once its stops
 * are walked; none before the first talk; else up to the cleared stops, and
 * a third of the way on to the next for each talk had towards it. */
export function litTo(path: PathView, seats: number[], length: number, stops: number): number {
  const done = path.done ? stops : Math.min(path.walked, stops);
  if (done >= stops) return length + 1;
  if (done === 0 && path.part === 0) return -1;
  const from = done > 0 ? seats[done - 1] : 0;
  return from + ((seats[done] - from) * path.part) / 3;
}

function Stop({
  x,
  y,
  state,
  part,
  look,
  tag,
}: {
  x: number;
  y: number;
  state: StopState;
  part: number;
  look: IslandLook;
  tag: string | null;
}) {
  const mine = state === "current" || state === "ready" || state === "waiting";
  const r = (mine ? MAP.go : MAP.stop) / 2;
  const ring = state === "waiting" || state === "ready" ? 1 : Math.min(1, part / TALKS_A_STOP);
  const around = 2 * Math.PI * (r + 4);
  // Tags sit on whichever side has more room.
  const right = x < MAP.middle;
  return (
    <g className={`island-stop is-${state}`} data-state={state}>
      {mine && (
        <>
          <circle cx={x} cy={y} r={r + 4} className="island-stop__track" />
          {/* A ring of no length would still draw its round end as a dot. */}
          {ring > 0 && (
            <circle
              cx={x}
              cy={y}
              r={r + 4}
              className="island-stop__ring"
              stroke={MAP.ella}
              strokeDasharray={`${around * ring} ${around}`}
              transform={`rotate(-90 ${x} ${y})`}
            />
          )}
        </>
      )}
      <circle
        cx={x}
        cy={y}
        r={r}
        fill={state === "cleared" ? look.color : state === "ready" ? MAP.ella : "#ffffff"}
        stroke={state === "ahead" ? look.ray : state === "cleared" ? look.deep : MAP.ella}
        strokeWidth={3}
      />
      {state === "cleared" || state === "waiting" ? (
        <path
          d={`M${x - 9} ${y} l6 6 l12 -12`}
          className="island-stop__tick"
          stroke={state === "cleared" ? "#ffffff" : MAP.ella}
        />
      ) : state === "ready" ? (
        <text x={x} y={y + 6} className="island-stop__ella">
          Ella
        </text>
      ) : state === "current" ? (
        <circle cx={x} cy={y} r={8} fill={MAP.ella} />
      ) : null}
      {tag && (
        <text
          x={right ? x + r + 14 : x - r - 14}
          y={y + 5}
          className="island-stop__tag"
          textAnchor={right ? "start" : "end"}
          fill={look.deep}
        >
          {tag}
        </text>
      )}
    </g>
  );
}

function GoalRow({ goal, hint }: { goal: GoalView; hint?: string }) {
  const done = goal.have >= goal.need;
  const share = goal.need > 0 ? Math.min(1, goal.have / goal.need) : 1;
  return (
    <li className={`island-goal ${done ? "is-done" : ""}`.trim()}>
      <div className="island-goal__head">
        <span>{goalLabel(goal.kind)}</span>
        <b>
          {Math.min(goal.have, goal.need)}/{goal.need}
        </b>
      </div>
      <div className="island-goal__bar" aria-hidden="true">
        <i style={{ width: `${share * 100}%` }} />
      </div>
      {hint && <small>{hint}</small>}
    </li>
  );
}

/* --------------------------------------------------------- every island --- */

/** Every island on the route, as Mobile's Islands page lists them. */
export function IslandsList({ path }: { path: PathView }) {
  return (
    <section className="card island-list">
      <h3 className="island-panel__title">Islands</h3>
      <ol>
        {path.islands.map((island, index) => {
          const look = lookOf(index, island.name);
          const status =
            index === path.island && !path.done
              ? "You are here"
              : island.crossed
                ? `Crossed · ${islandStatsLine(island.crossed)}`
                : island.bypassed
                  ? "Passed on an earlier route"
                  : index < path.island
                    ? "Crossed"
                    : "Ahead";
          const state = index === path.island ? "here" : island.crossed ? "crossed" : index < path.island ? "passed" : "ahead";
          return (
            <li key={island.name} className={`island-list__row is-${state}`}>
              <span className="island-list__mark" style={{ background: state === "ahead" ? undefined : look.color }}>
                {index + 1}
              </span>
              <span className="island-list__text">
                <strong>{island.name}</strong>
                <small>{status}</small>
              </span>
            </li>
          );
        })}
      </ol>
    </section>
  );
}

/* ------------------------------------------------------------- the recap --- */

/** What a crossing is called: the island crossed, or a lap of Andaman after
 *  its first, which crosses Andaman as any island is crossed (as on Mobile). */
export function crossingTitle(crossing: IslandCrossing): string {
  return crossing.lap !== undefined && crossing.lap > 1 ? "Lap complete!" : "Island crossed!";
}

/** The recap's word that its talk crossed an island, or finished a lap: a
 * pill in its band, beside "Step complete!", so the tiles keep their room.
 * With `onOpen`, it opens the map. */
export function IslandCrossedCard({ crossing, onOpen }: { crossing: IslandCrossing; onOpen?: () => void }) {
  const look = lookOf(crossing.island, crossing.name);
  const lap = crossing.lap;
  const Pill = onOpen ? "button" : "div";
  return (
    <Pill
      className="island-crossed"
      data-testid="island-crossed"
      style={{ "--island": look.color, "--island-tile": look.tile } as CSSProperties}
      onClick={onOpen}
    >
      <svg viewBox={`${look.land[0] - 8} ${look.land[1] - 8} ${look.land[2] - look.land[0] + 16} ${look.land[3] - look.land[1] + 16}`} aria-hidden="true">
        <path d={look.shore} fill={look.tile} stroke={look.color} strokeWidth={10} />
      </svg>
      <span className="island-crossed__text">
        <strong className="display">{crossingTitle(crossing)}</strong>
        <span>{lap !== undefined ? `${crossing.name} · Lap ${lap}` : crossing.name}</span>
      </span>
      {onOpen && <span className="island-crossed__go">See the map</span>}
    </Pill>
  );
}
