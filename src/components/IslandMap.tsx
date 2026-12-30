import { useEffect, useMemo, useState, type CSSProperties } from "react";
import { paintLand, paintTrail, tideOf } from "../lib/islandArt/scenery";
import { LOOKS, MAP, SHADOW, Trail, lookOf, shoreOf, type IslandLook } from "../lib/islandLook";
import type { DailyQuests, GoalView, IslandCrossing, IslandStats, MentorLesson, PathView } from "../types";
import { DEFAULT_AVATAR, type Avatar } from "../lib/avatar";
import { ARRIVAL, IslandClouds, stillMotion } from "./IslandArrival";
import { IslandArt } from "./IslandArt";
import { IslandBoat } from "./IslandBoat";
import { GoalTile, goalColours } from "./IslandGoalArt";
import { IslandStamp } from "./IslandStamp";
import { QuestsBadge } from "./Quests";
import { IslandGoStop, goLabel, tagOffset, type MyStopState, type StopPet } from "./IslandStop";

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

/** What the step before Ella's lesson is called, on the map and on Home
 * (Ella Mobile's `LessonStep.label`). */
export const QUICK_PRACTICE = "Quick practice";

/** `path` with the step to do before Ella's lesson, while the lesson it
 * holds has one (Mobile's `IslandPath.withStep`): the backend sends the path
 * without it, and the lesson with it. */
export function withStep(path: PathView, lesson: MentorLesson | null | undefined): PathView {
  const step = lesson?.step ? QUICK_PRACTICE : undefined;
  return step === path.step ? path : { ...path, step };
}

/** The step that comes next on the stop, by its name, once Ella's lesson is
 * ready (Mobile's `stepNext`); `undefined` when none does. With no word of a
 * step to come before then (Mobile's `step_ahead`), it is only ever this. */
export function stepNext(path: PathView): string | undefined {
  return path.ready ? path.step : undefined;
}

/** The parts of the stop before Ella's lesson, which its ring is shared
 * between: its two talks, and its step when it has one (Mobile's `parts`). */
export function partsOf(path: PathView): number {
  return TALKS_A_STOP + (stepNext(path) ? 1 : 0);
}

/** What stop `k` of the island the learner is on shows: the next stop to
 * clear is theirs, with Ella on it once her lesson is what comes next (ready,
 * with no step to do before it); once the path is walked they wait on its
 * last stop until the goals are met. */
export function stopState(path: PathView, stops: number, k: number): StopState {
  const walked = Math.min(path.walked, stops);
  if (!path.done && walked < stops && k === walked) return path.ready && !stepNext(path) ? "ready" : "current";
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
    case "guess":
      return "Guess it";
    case "chain":
      return "Word chain";
    default:
      return kind;
  }
}

/** The islands' games, by the kind their talks are kept as. */
const GAMES = ["guess", "chain"];

/** The island's own game, its last goal: Guess it on Sri Lanka, Word chain
 * on the Maldives. `undefined` on an island with none. */
export function gameOf(path: PathView): GoalView | undefined {
  return path.goals.find((goal) => GAMES.includes(goal.kind));
}

/** What the button that plays the island's game says, once it is all that
 * is left (Mobile's `islandPlayLabel`): "Play Guess it", "Play Word chain". */
export function playLabel(kind: string): string {
  return `Play ${goalLabel(kind)}`;
}

/** The game is all that is left (Mobile's `gameOpen`): the path walked and
 * every other goal met. Only then is it played, and its talk crosses. */
export function gameOpen(path: PathView): boolean {
  const game = gameOf(path);
  return (
    game !== undefined &&
    game.have < game.need &&
    !path.done &&
    path.walked >= stopsOf(path) &&
    path.goals.every((goal) => goal.kind === game.kind || goal.have >= goal.need)
  );
}

/** Whether `goal` is the island's game, still waiting for everything else:
 * it comes last, and is drawn grey until then. */
export function waits(path: PathView, goal: GoalView): boolean {
  return goal.kind === gameOf(path)?.kind && goal.have < goal.need && !gameOpen(path);
}

function stopsOf(path: PathView): number {
  return path.islands[path.island]?.stops ?? 0;
}

/** How a goal is moved, under its name, when there is something to say.
 *  As Mobile's goals sheet, Word builder's says nothing once the goal is met,
 *  nor while today's word is still to play (`wordToday`): its button is there. */
function goalHint(goal: GoalView, lap: number | undefined, wordToday: boolean, locked = false): string | undefined {
  if (GAMES.includes(goal.kind) && locked) return "Unlocks when the rest is done.";
  if (goal.kind === "guess") return "Play one guessing game with Ella.";
  if (goal.kind === "chain") return "Play one game of Word chain with Ella.";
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

/** What the map does with a crossing it has not shown yet: `play` it, from
 * the island just behind the path to the one it is on; `wait` while the path
 * still stands on the island crossed, till the learner's new path comes; or
 * `skip` it, for good, where it has nowhere to slide on to (a lap of
 * Andaman, the last island, an island not just behind) or the learner asks
 * for less motion. */
export function arrivalMove(
  arrival: IslandCrossing | null | undefined,
  path: PathView,
  still: boolean,
): "play" | "wait" | "skip" | null {
  if (!arrival) return null;
  if (still) return "skip";
  if (arrival.island === path.island - 1 && !path.done) return "play";
  const movesOn = arrival.lap === undefined && arrival.island < path.islands.length - 1;
  if (arrival.island === path.island && movesOn) return "wait";
  return "skip";
}

/* ------------------------------------------------------------ Home strip --- */

/** Home's island card: where the learner is, and the way to the map. */
export function IslandStrip({
  path,
  onOpen,
  quests = null,
  onQuests,
}: {
  path: PathView;
  onOpen: () => void;
  /** The day's quests, beside the island's name, as Mobile's island Home has them. */
  quests?: DailyQuests | null;
  onQuests?: () => void;
}) {
  const { name, stops, look } = islandHere(path);
  return (
    <section className="card card--island" style={{ "--island": look.color, "--island-deep": look.deep } as CSSProperties}>
      <div className="card--island__head">
        <div>
          <p className="eyebrow">Island map</p>
          <h4 className="card--island__name">
            {name}
            {path.lap !== undefined && path.lap > 1 && <span className="island-chip">Lap {path.lap}</span>}
          </h4>
        </div>
        {quests && onQuests && <QuestsBadge quests={quests} onTap={onQuests} />}
      </div>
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
  onGuess = () => {},
  onChain = () => {},
  avatar = DEFAULT_AVATAR,
  pet = null,
  arrival = null,
  onArrived,
  onPlayed,
  quests = null,
  onQuests,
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
  /** Guess it, Sri Lanka's game, once it is all that is left to cross it. */
  onGuess?: () => void;
  /** Word chain, the Maldives' game, likewise. */
  onChain?: () => void;
  /** The learner's avatar, in their button on their stop. */
  avatar?: Avatar;
  /** Their pet, on their stop in their button's place, once they have one. */
  pet?: StopPet | null;
  /** An island crossed that the map has not yet shown the learner moving
   * on from: it plays the crossing, once, as the map opens. */
  arrival?: IslandCrossing | null;
  /** The crossing has been taken up to play: it is not to play again. */
  onArrived?: () => void;
  /** The crossing has played out, or was skipped: what celebrates it can
   * show now (Mobile's `celebrateOnMap`). */
  onPlayed?: () => void;
  /** The day's quests, where the island is named, as Mobile's open map has them. */
  quests?: DailyQuests | null;
  onQuests?: () => void;
}) {
  const { name, stops, look } = islandHere(path);
  const move = arrivalMove(arrival, path, stillMotion());
  const [playing, setPlaying] = useState<IslandCrossing | null>(null);
  const [stage, setStage] = useState<"leaving" | "arriving" | null>(null);
  // Started as it renders, whether the crossing came as the map opened or
  // while it was open, so the new island never shows before it plays.
  if (move === "play" && arrival && playing !== arrival) {
    setPlaying(arrival);
    setStage("leaving");
  }
  // Taken up once it plays, or once it is clear it never will; not while the
  // path still stands on the island crossed.
  useEffect(() => {
    if (move === "play" || move === "skip") onArrived?.();
    if (move === "skip") onPlayed?.();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [move, arrival]);
  useEffect(() => {
    if (!playing) return undefined;
    const header = window.setTimeout(() => setStage("arriving"), Math.round(ARRIVAL.header * 1000));
    const end = window.setTimeout(() => {
      setStage(null);
      onPlayed?.();
    }, Math.round(ARRIVAL.end * 1000));
    return () => {
      window.clearTimeout(header);
      window.clearTimeout(end);
    };
  }, [playing]);
  const left = playing && stage === "leaving" ? islandHere({ ...path, island: playing.island }) : null;
  const goalsMet = path.goals.every((goal) => goal.have >= goal.need);
  // As Mobile's goals sheet: a goal that counts the day's talks leads
  // straight to that talk while Home still offers it.
  const owed = (kind: string) => !goalsMet && path.goals.some((goal) => goal.kind === kind && goal.have < goal.need);
  // Once the island's game is all that is left, the map's buttons play it.
  const playGame = gameOpen(path);
  const game = gameOf(path)?.kind ?? "";
  const go = playGame ? (game === "chain" ? onChain : onGuess) : path.ready ? onLesson : onTalk;
  return (
    <div className="screen screen--scroll screen--islands" data-screen="islands">
      <header className="islands-head">
        <div>
          <p className="eyebrow">
            Island {(left ? playing!.island : path.island) + 1} of {path.islands.length}
          </p>
          <h1 className="display page-title">{left ? left.name : name}</h1>
        </div>
        <div className="islands-head__chips">
          {path.lap !== undefined && path.lap > 1 && <span className="island-chip">Lap {path.lap}</span>}
          <span className="island-chip">
            Path {Math.min(path.walked, stops)}/{stops}
          </span>
          {quests && onQuests && <QuestsBadge quests={quests} onTap={onQuests} />}
        </div>
      </header>

      <div className="islands-grid">
        {playing && stage !== null ? (
          <CrossingStage crossing={playing} path={path} avatar={avatar} pet={pet} busy={busy} onGo={go} />
        ) : (
          <IslandDrawing
            path={path}
            look={look}
            stops={stops}
            avatar={avatar}
            pet={pet}
            busy={busy}
            onGo={go}
          />
        )}

        <div className="islands-side">
          <section className="card island-panel">
            <h3 className="island-panel__title">{path.done ? "Crossed!" : "To cross the island"}</h3>
            <p className="island-panel__note">Each stop: two talks, then a lesson with Ella.</p>
            <ul className="island-goals">
              {path.goals.map((goal) => (
                <GoalRow
                  key={goal.kind}
                  goal={goal}
                  hint={goalHint(goal, path.lap, wordToday, waits(path, goal))}
                  locked={waits(path, goal)}
                  pictured
                />
              ))}
            </ul>
            {!path.done && (
              <div className="island-panel__actions">
                <button className="btn btn--violet btn--talk" disabled={busy} onClick={go}>
                  {playGame ? playLabel(game) : (stepNext(path) ?? (path.ready ? "Start the lesson" : "Start talking"))}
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
function IslandDrawing({
  path,
  look,
  stops,
  avatar,
  pet = null,
  busy,
  onGo,
  arriving = false,
  boat = true,
}: {
  path: PathView;
  look: IslandLook;
  stops: number;
  avatar: Avatar;
  pet?: StopPet | null;
  busy: boolean;
  /** What the learner's stop starts: a talk, or Ella's lesson once ready. */
  onGo: () => void;
  /** Being arrived on: its clouds part and the learner's button pops up. */
  arriving?: boolean;
  /** Its boat; not on the island being left. */
  boat?: boolean;
}) {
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
    <figure className={`island-drawing${arriving ? " is-arriving" : ""}`} style={{ background: look.water }}>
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
        {/* The island's boat waits off its shore till the island is
            crossed; Sri Lanka's, at the start of the route, is always there. */}
        {boat && (!path.done || look.name === "Sri Lanka") && <IslandBoat name={look.name} index={LOOKS.indexOf(look)} />}
        {/* The stops ahead and those cleared are drawn with the trail; the
            learner's own is their button, or Ella once her lesson is ready. */}
        {points.map((at, k) => {
          const state = states[k];
          if (state === "ahead" || state === "cleared") return null;
          const step = stepNext(path);
          const { tag, label } = goLabel(
            state as MyStopState,
            path.talks_left,
            path.ready,
            gameOpen(path) ? playLabel(gameOf(path)?.kind ?? "") : null,
            step,
          );
          return (
            <IslandGoStop
              key={k}
              at={at}
              state={state as MyStopState}
              share={path.part / partsOf(path)}
              look={look}
              avatar={avatar}
              pet={pet}
              tag={tag}
              tagAt={tagOffset(look, points, k, state, path.ready, step !== undefined)}
              label={label}
              busy={busy}
              onGo={onGo}
            />
          );
        })}
        {arriving && <IslandClouds name={look.name} />}
      </svg>
    </figure>
  );
}

/** The crossing as the laptop plays it: the island left behind, every stop
 * ticked, its stamp landing in its corner; then the map slides on to the
 * new island, whose clouds part, and the learner's button pops up there. */
function CrossingStage({
  crossing,
  path,
  avatar,
  pet,
  busy,
  onGo,
}: {
  crossing: IslandCrossing;
  path: PathView;
  avatar: Avatar;
  pet: StopPet | null;
  busy: boolean;
  onGo: () => void;
}) {
  const here = islandHere(path);
  const behind = islandHere({ ...path, island: crossing.island });
  // The island left behind as crossed: every stop cleared, nothing owed.
  const walked: PathView = { ...path, island: crossing.island, walked: behind.stops, part: 0, ready: false, talks_left: undefined, done: true };
  return (
    <div className="island-crossing" data-testid="island-crossing" style={{ "--slide": `${ARRIVAL.slide}s`, "--slide-over": `${ARRIVAL.slideOver}s` } as CSSProperties}>
      <div className="island-crossing__behind" aria-hidden="true">
        <IslandDrawing path={walked} look={behind.look} stops={behind.stops} avatar={avatar} busy onGo={() => undefined} boat={false} />
        <span
          className="island-crossing__stamp"
          style={{ animationDelay: `${ARRIVAL.stampLands}s`, animationDuration: `${ARRIVAL.stampOver}s` }}
        >
          <IslandStamp look={behind.look} height={92} />
        </span>
      </div>
      <div className="island-crossing__ahead" style={{ "--marker": `${ARRIVAL.marker}s`, "--marker-over": `${ARRIVAL.markerOver}s` } as CSSProperties}>
        <IslandDrawing path={path} look={here.look} stops={here.stops} avatar={avatar} pet={pet} busy={busy} onGo={onGo} arriving />
      </div>
    </div>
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

/** One goal: on Home, its name, count and bar; on the map's panel, as a
 * row of Mobile's goals sheet, with its picture first, "4 of 10", and the
 * bar in the goal's own colour. */
function GoalRow({
  goal,
  hint,
  locked = false,
  pictured = false,
}: {
  goal: GoalView;
  hint?: string;
  locked?: boolean;
  pictured?: boolean;
}) {
  const done = goal.have >= goal.need;
  const share = goal.need > 0 ? Math.min(1, goal.have / goal.need) : 1;
  if (pictured) {
    return (
      <li className={`island-goal island-goal--pictured ${done ? "is-done" : ""}`.trim()} data-kind={goal.kind}>
        <GoalTile kind={goal.kind} met={done} locked={locked} />
        <div className="island-goal__body">
          <div className="island-goal__head">
            <span className="island-goal__name">{goalLabel(goal.kind)}</span>
            <b>
              {Math.min(goal.have, goal.need)} of {goal.need}
            </b>
          </div>
          <div className="island-goal__bar" aria-hidden="true">
            <i style={{ width: `${share * 100}%`, background: goalColours(goal.kind).strong }} />
          </div>
          {hint && <small>{hint}</small>}
        </div>
      </li>
    );
  }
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
          // An island crossed has earned its stamp, as on Mobile's Islands
          // page; one passed on an earlier route has none.
          const stamped = (island.crossed !== undefined || index < path.island) && !island.bypassed && (index !== path.island || path.done);
          return (
            <li key={island.name} className={`island-list__row is-${state}${stamped ? " is-stamped" : ""}`}>
              {stamped ? (
                <IslandStamp look={look} height={48} />
              ) : (
                <span className="island-list__mark" style={{ background: state === "ahead" ? undefined : look.color }}>
                  {index + 1}
                </span>
              )}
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
      <IslandStamp look={look} height={40} />
      <span className="island-crossed__text">
        <strong className="display">{crossingTitle(crossing)}</strong>
        <span>{lap !== undefined ? `${crossing.name} · Lap ${lap}` : crossing.name}</span>
      </span>
      {onOpen && <span className="island-crossed__go">See the map</span>}
    </Pill>
  );
}
