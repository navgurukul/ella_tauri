import { useEffect, useRef, useState } from "react";
import type { CSSProperties, ReactNode } from "react";
import { BadgeDisc } from "./Badges";
import { PartnerFigure } from "./CastScreen";
import { EllaMascot } from "./EllaMascot";
import { FlameGlyph } from "./Sidebar";
import { IslandCrossedCard } from "./IslandMap";
import { IslandChestTile, RecapQuestsTile } from "./Quests";
import { FriendWaitingTile, RecapShellsTile, petNextLine } from "./RecapPet";
import { GoalTile } from "./IslandGoalArt";
import { CHAIN_CLICK_NOTE, ChainWords } from "./ChainTalk";
import { bridge } from "../lib/bridge";
import { levelTone } from "../lib/curriculum";
import {
  CHORE_RECAP,
  castName,
  goalFigure,
  reachedGoal,
  sceneBadge,
  streakRecap,
  type StreakRecap,
} from "../lib/presentation";
import { speakText } from "../lib/speech";
import type {
  Assessment,
  ChainCard,
  GuessCard,
  CastId,
  ChoreRecap,
  Fix,
  IslandCrossing,
  LearnerBadge,
  LearnerProgress,
  PetNext,
  QuestsAfterTalk,
  SessionSummary,
  SkillAim,
  SkillGrowth,
  Standing,
  StreakGoalStanding,
  TalkPet,
  TalkWords,
  WordShown,
  WordsRecap,
} from "../types";
import { progressLine, WordProgressBar } from "./WordOfTheDay";

/**
 * The recap, as the Ella Desktop Recap design draws it: a band that celebrates
 * the talk (Ella cheering, or the talk partner and how the goal went), then
 * Ella's notes in tiles — what went well, a fix or up to three, the skills
 * that grew (or, when none did, the one to try next time) — the streak, and
 * what is next.
 *
 * It opens at once, while the backend works out what the talk did. What went
 * well is there from the start, read off the learner's words as the talk
 * closed; the skills fill in once the model has scored the talk, and the
 * fixes once it has looked for them, each tile waiting with three dots until
 * then. The app owns that question, so leaving before the answer comes loses
 * nothing. A talk too short for notes says so straight away, and a talk that
 * could not be read offers to try again — the streak counts either way.
 *
 * Nothing on it moves: the scoring that fills it in, and the getting ready of
 * the next talk, run on the same CPU as this window.
 */
export function SummaryScreen({
  summary,
  assessment,
  fixPending = false,
  assessError,
  before,
  badgesEarned = [],
  learnerName,
  standing: standingBefore,
  nextTopic,
  onRetry,
  onCelebrated,
  onDone,
  onTryAgain,
  onLevels,
  crossing = null,
  onIslands,
  quests = null,
  talkPet = null,
  streakGoal = null,
}: {
  /** Where the learner stands with their streak goal, once the backend's
   * figures with this talk in them arrive: the recap says a goal reached,
   * and counts tomorrow towards one that runs. */
  streakGoal?: StreakGoalStanding | null;
  /** The island this talk crossed, once the backend says so: shown in a
   * talk's band, never a role's (`recapShowsCrossing`). */
  crossing?: IslandCrossing | null;
  onIslands?: () => void;
  /** The day's quests after this talk (`talkQuests`): shown when it
   * finished one, as Mobile's recap shows them. */
  quests?: QuestsAfterTalk | null;
  /** What the talk earned in shells and how it grew the pet (`talkPet`):
   * its shells beside the talk's other tiles, and how near the pet is to
   * growing under the step it finished. */
  talkPet?: TalkPet | null;
  summary: SessionSummary;
  /** Null until the backend has answered. */
  assessment: Assessment | null;
  /** The talk is scored, and its fixes are still being looked for. */
  fixPending?: boolean;
  /** Why it could not answer; asking again is safe. */
  assessError: string | null;
  /** The learner's figures from before this talk, which the streak counts on from. */
  before: LearnerProgress;
  /** Badges this talk earned (`newlyEarned`): they fill in once the backend's
   * figures with the talk in them arrive. */
  badgesEarned?: LearnerBadge[];
  learnerName: string;
  /** Where the learner stood as the talk began, until the assessment says
   * where it left them. */
  standing: Standing | null;
  /** The topic to suggest for tomorrow. */
  nextTopic: string | null;
  onRetry: () => void;
  /** The recap has shown the step or level this talk finished, so nothing
   * else needs to. */
  onCelebrated: () => void;
  onDone: () => void;
  /** Starts the same chore again, after a goal that was missed. */
  onTryAgain: (choreId: string) => void;
  onLevels: () => void;
}) {
  useEffect(() => {
    if (assessment?.advanced) onCelebrated();
    // Once per answer; `onCelebrated` is a fresh closure every render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [assessment?.session_id, assessment?.advanced]);

  const [streakRun] = useState(() => streakRecap(before, summary.turns > 0));
  // The goal this talk reached, by making today count (Mobile's "Goal
  // reached!"); and the one that runs, for tomorrow's "Day 5 of 7".
  const goal = streakGoal?.goal ?? null;
  const goalReached = Boolean(goal?.reached && goal.days === streakRun.to && streakRun.to > streakRun.from);
  const goalAhead = goal && !goal.reached && streakRun.to + 1 <= goal.days ? goal.days : null;

  const chore = summary.chore ?? null;
  const notes = assessment?.notes ?? null;
  const fixes = notes?.fix ? [notes.fix, ...(notes.more_fixes ?? [])] : [];
  const fixReady = assessment !== null && !fixPending;
  const aim = aimToTry(assessment);
  const wentWell = notes?.went_well ?? (summary.went_well?.length ? summary.went_well : null);
  const standing = assessment?.standing ?? standingBefore;
  const tiles = tilesFor(summary, assessment, assessError, fixPending);
  const noticeSpan = Math.max(1, 4 - tiles.length);
  const newWords = summary.new_words ?? null;
  // The game crossing the island put on Home, said beside the new words.
  const unlocked =
    crossing && recapShowsCrossing(summary) && (crossing.unlocks === "guess" || crossing.unlocks === "chain")
      ? crossing.unlocks
      : null;
  // The chest of an island crossed for the first time, and the day's quests
  // after a talk that finished one (#433): beside the new words.
  const islandChest = crossing?.chest && recapShowsCrossing(summary) ? crossing : null;
  const questsDone = quests && quests.finished.length > 0 ? quests : null;
  // The shells the talk earned, and the friend waiting on the island it
  // crossed to: short rows in the same column. What is in the island's
  // chest joins what the learner has once it is opened; a role's recap shows
  // no chest to open, so there it joins at once, as Home counts it.
  const [chestOpened, setChestOpened] = useState(false);
  const chestIn = crossing?.chest ? crossing.chest.shells + crossing.chest.bonus : 0;
  const chestHeld = islandChest ? (chestOpened ? chestIn : 0) : chestIn;
  const shells = talkPet?.shells ? { ...talkPet.shells, total: talkPet.shells.total + chestHeld } : null;
  const friend = crossing?.friend && recapShowsCrossing(summary) ? crossing.friend : null;
  // The column beside Ella's notes starts with what the talk earned and what
  // the island it crossed brought, a row each, and takes a new badge unless
  // four rows fill it. The new words may need the most room. They share it, so
  // the streak keeps its own, until it holds three other tiles, or two on a
  // day whose quests need another column anyway: then they take that one,
  // under the quests said short.
  const rows = [shells, islandChest, friend, unlocked].filter(Boolean).length;
  const badge = badgesEarned.length > 0;
  const badgeWithRows = badge && rows < 4;
  const above = rows === 0 ? 0 : rows + (badgeWithRows ? 1 : 0);
  const split = (newWords !== null && above >= (questsDone ? 2 : 3)) || (badge && !badgeWithRows);
  const wordsWithRows = newWords !== null && !split;
  // The quests share the column while at most one other tile is in it; with
  // two or more, they take a column of their own.
  const others = rows + (newWords ? 1 : 0) + (badge ? 1 : 0);
  const questsAlone = questsDone !== null && !split && others >= 2;
  const questsBeside = questsAlone || split ? null : questsDone;
  const extras = others > 0 || questsBeside !== null;
  const rowsOnly = rows >= 2 && !wordsWithRows;
  // The shells list what each was for while they share the column with one
  // tile at most and have one thing to list. Else they are a row too.
  const besideShells = rows - 1 + [badgeWithRows, wordsWithRows, questsBeside].filter(Boolean).length;
  const shellsShort =
    besideShells > 1 ||
    (besideShells === 1 && ((shells?.earned.length ?? 0) > 1 || (wordsWithRows && questsAlone)));
  const columns =
    tiles.reduce((sum, tile) => sum + (isNotice(tile) ? noticeSpan : 1), 1) +
    (extras ? 1 : 0) +
    (questsAlone || split ? 1 : 0);

  // A crossed island goes in a talk's band, beside "Step complete!". A
  // role's band has no room for it: the app's toast says it (`recapShowsCrossing`).
  const crossed = crossing && recapShowsCrossing(summary) && <IslandCrossedCard crossing={crossing} onOpen={onIslands} />;

  return (
    <div className="screen screen--recap" data-screen="summary">
      <div className="recap">
        {chore ? (
          <RoleBand chore={chore} assessment={assessment} onLevels={onLevels} petNext={talkPet?.pet_next ?? null} />
        ) : (
          <TalkBand
            summary={summary}
            first={firstName(learnerName)}
            assessment={assessment}
            onLevels={onLevels}
            crossed={crossed}
            petNext={talkPet?.pet_next ?? null}
          />
        )}

        <div className="recap__tiles" style={{ "--columns": columns } as CSSProperties}>
          {tiles.map((tile) => (
            <Tile
              key={tile}
              kind={tile}
              label={
                tile === "fix"
                  ? fixesTitle(fixes.length)
                  : tile === "skills" && aim
                    ? TRY_NEXT
                    : tile === "word" && summary.words_recap
                      ? "Today’s words"
                      : TILE_LABEL[tile]
              }
              span={isNotice(tile) ? noticeSpan : 1}
            >
              {tile === "well" ? (
                // "Nothing to fix" is only said when a model looked.
                <WentWell items={wentWell} nothingToFix={fixReady && Boolean(notes?.checked) && !notes?.fix} />
              ) : tile === "fix" ? (
                <Fixes fixes={fixes} ready={fixReady} sessionId={summary.session_id} />
              ) : tile === "skills" ? (
                aim ? <TryNext aim={aim} /> : <SkillsGrew skills={assessment?.skills ?? null} />
              ) : tile === "guess" && summary.guess ? (
                <GuessTile card={summary.guess} />
              ) : tile === "chain" && summary.chain ? (
                <ChainTile card={summary.chain} />
              ) : tile === "word" && summary.words_recap ? (
                <WordsRecapTile recap={summary.words_recap} />
              ) : tile === "word" && summary.word ? (
                <WordTile word={summary.word} />
              ) : tile === "failed" ? (
                <Failed message={assessError ?? ""} onRetry={onRetry} />
              ) : (
                <Notice
                  line={
                    summary.turns === 0
                      ? "Say a few words next time and it counts."
                      : summary.short
                        ? "Talk a little longer to get Ella’s notes."
                        : "No notes for this talk."
                  }
                />
              )}
            </Tile>
          ))}
          {extras && (
            <div className={`recap-extras${rowsOnly ? " recap-extras--rows" : ""}`}>
              {shells && <RecapShellsTile shells={shells} short={shellsShort} />}
              {islandChest && <IslandChestTile crossing={islandChest} onOpened={() => setChestOpened(true)} />}
              {friend && <FriendWaitingTile friend={friend} />}
              {questsBeside && <RecapQuestsTile quests={questsBeside} />}
              {unlocked && <UnlockedTile game={unlocked} alone={others === 1 && !questsBeside} />}
              {wordsWithRows && <NewWordsTile words={newWords} />}
              {badgeWithRows && <BadgeTile badges={badgesEarned} />}
            </div>
          )}
          {split && (
            <div className="recap-extras">
              {questsDone && <RecapQuestsTile quests={questsDone} short />}
              {newWords && <NewWordsTile words={newWords} />}
              {badge && !badgeWithRows && <BadgeTile badges={badgesEarned} />}
            </div>
          )}
          {questsAlone && questsDone && <RecapQuestsTile quests={questsDone} />}
          <StreakTile run={goalReached ? { ...streakRun, chip: "Goal reached!" } : streakRun} />
        </div>

        <footer className="recap__foot">
          {standing && <LevelPill standing={standing} onLevels={onLevels} />}
          <div className="recap-next">
            <span className="recap-next__label">Tomorrow</span>
            <strong className="display recap-next__topic">{nextTopic ?? "Another talk with Ella"}</strong>
            {streakRun.counted && (
              <span className="recap-next__day">
                <FlameGlyph className="flame--chip" />
                <span className="display">
                  {goalAhead ? `Day ${streakRun.to + 1} of ${goalAhead}` : `Day ${streakRun.to + 1}`}
                </span>
              </span>
            )}
          </div>
          {chore && !chore.met && (
            <button className="recap__button recap__button--again" onClick={() => onTryAgain(chore.chore_id)}>
              Try again
            </button>
          )}
          <button className="recap__button recap__button--done" onClick={onDone}>
            Done
          </button>
        </footer>
      </div>
    </div>
  );
}

/* ------------------------------------------------------------ the bands --- */

function TalkBand({
  summary,
  first,
  assessment,
  onLevels,
  crossed,
  petNext,
}: {
  summary: SessionSummary;
  first: string;
  assessment: Assessment | null;
  onLevels: () => void;
  /** The island this talk crossed, beside "Step complete!". */
  crossed: ReactNode;
  /** How near the pet is to growing, under the step it finished. */
  petNext: PetNext | null;
}) {
  const hero =
    summary.turns === 0
      ? `Next time, ${first}!`
      : summary.short
        ? `Short and sweet, ${first}!`
        : `Nice talking, ${first}!`;
  const cheer = !summary.short;
  return (
    <section className="recap-band recap-band--talk">
      <div className="recap-band__text">
        <p className="recap-band__eyebrow">{summary.topic_label}</p>
        <h1 className={`display recap-band__hero recap-band__hero--${heroSize(hero)}`}>{hero}</h1>
        <div className="recap-band__moves">
          <MovedOn assessment={assessment} onLevels={onLevels} petNext={petNext} />
          {crossed}
        </div>
      </div>
      <div className="recap-band__ella">
        <EllaMascot
          variant="conversation"
          mood={cheer ? "cheer" : "calm"}
          scale={0.62}
          className="ella--recap"
          decorative
        />
      </div>
    </section>
  );
}

function RoleBand({
  chore,
  assessment,
  onLevels,
  petNext,
}: {
  chore: ChoreRecap;
  assessment: Assessment | null;
  onLevels: () => void;
  petNext: PetNext | null;
}) {
  const told = CHORE_RECAP[chore.chore_id] ?? { track: "GOAL", agrees: "They agree" };
  const badge = sceneBadge(chore.chore_id);
  const name = castName(chore.character_id);
  return (
    <section className="recap-band recap-band--role" data-character={chore.character_id}>
      <div className="recap-band__text">
        <p className="recap-band__eyebrow">
          {name} · {told.track}
        </p>
        <h1 className="display recap-band__title">{chore.met ? "Goal met!" : "So close!"}</h1>
        <ul className="recap-goals" aria-label="Your goal">
          <GoalChip done={reachedGoal(chore)}>{goalFigure(chore)}</GoalChip>
          <GoalChip done={chore.agreed}>
            {told.agrees}
          </GoalChip>
        </ul>
        <MovedOn assessment={assessment} onLevels={onLevels} petNext={petNext} />
      </div>
      {badge && <RecapBadge name={badge} chore={chore} />}
      <div className="recap-band__partner" aria-hidden="true">
        <div className="recap-band__partner-box">
          <PartnerFigure id={chore.character_id as CastId} />
        </div>
      </div>
      {chore.last_line && (
        <p className="recap-band__bubble">
          <span className="sr-only">{name} said: </span>
          {chore.last_line}
        </p>
      )}
    </section>
  );
}

function GoalChip({ done, children }: { done: boolean; children: ReactNode }) {
  return (
    <li className={`recap-goal ${done ? "is-done" : ""}`.trim()}>
      <span className="recap-goal__tick" aria-hidden="true">
        {done && (
          <span className="recap-goal__fill">
            <Check size={13} />
          </span>
        )}
      </span>
      {children}
      <span className="sr-only">{done ? " (done)" : " (not this time)"}</span>
    </li>
  );
}

/** The badge a chore's goal earns: new the first time, earned again after,
 * and locked, with what earns it, when the goal was missed. */
function RecapBadge({ name, chore }: { name: string; chore: ChoreRecap }) {
  if (!chore.met) {
    return (
      <div className="recap-badge recap-badge--locked">
        <span className="recap-badge__lock" aria-hidden="true">
          <LockGlyph />
        </span>
        <div className="recap-badge__text">
          <strong className="display">{name}</strong>
          <p>
            Get it to {goalFigure(chore)} to earn {chore.times_met > 0 ? "it again" : "this badge"}.
          </p>
        </div>
      </div>
    );
  }
  const again = chore.times_met > 1;
  return (
    <div className={`recap-badge ${again ? "recap-badge--again" : "recap-badge--new"}`}>
      <span className="recap-badge__medal" aria-hidden="true">
        {!again && <span className="recap-badge__rays" />}
        <span className="recap-badge__disc">
          <SpeechGlyph />
        </span>
        {again && <span className="display recap-badge__count">×{chore.times_met}</span>}
      </span>
      <div className="recap-badge__text">
        <span className="recap-badge__label">{again ? "Earned again" : "New badge"}</span>
        <strong className="display">{name}</strong>
      </div>
    </div>
  );
}

/** "Step complete!" or "Level up!", in the new level's colour, when the talk
 * moved the learner on. It opens the level map. */
function MovedOn({
  assessment,
  onLevels,
  petNext = null,
}: {
  assessment: Assessment | null;
  onLevels: () => void;
  /** How near the pet is to growing: "1 more step and Taru grows up." */
  petNext?: PetNext | null;
}) {
  if (!assessment?.advanced) return null;
  const { standing } = assessment;
  const level = assessment.advanced === "level";
  return (
    <button className={`recap-moved ladder-${levelTone(standing.level_number)}`} onClick={onLevels}>
      <span className="recap-moved__badge" aria-hidden="true">
        {level ? standing.level_number : <Check size={18} />}
      </span>
      <span className="recap-moved__text">
        <strong className="display">{level ? "Level up!" : "Step complete!"}</strong>
        <span>
          {level
            ? `You’ve reached ${standing.level_name}.`
            : `On to Step ${standing.step} of ${standing.level_name}.`}
        </span>
        {petNext && (
          <span className="recap-moved__pet" data-testid="recap-pet-next">
            {petNextLine(petNext)}
          </span>
        )}
      </span>
    </button>
  );
}

/** Whether the recap of `summary` shows an island its talk crossed: a talk's
 * band has room for it beside "Step complete!", and a role's band does not. */
export function recapShowsCrossing(summary: SessionSummary): boolean {
  return !summary.chore;
}

/* ------------------------------------------------------------ the tiles --- */

type TileKey = "word" | "guess" | "chain" | "well" | "fix" | "skills" | "notice" | "failed";

function isNotice(tile: TileKey | "streak") {
  return tile === "notice" || tile === "failed";
}

/** Which tiles the recap has, in reading order. Before the answer it holds a
 * place for every note; once it lands, only what the talk has fills one, and
 * the fix keeps its place while it is still being looked for. A talk with
 * notes that counted no skill keeps the skills' place for the one it aimed
 * at, to try next time. Word of the day leads with its word, and holds no
 * place for skills: it is never scored. */
function tilesFor(
  summary: SessionSummary,
  assessment: Assessment | null,
  error: string | null,
  fixPending: boolean,
): TileKey[] {
  // Word chain has no notes, as on Mobile: its words were judged as they
  // came, so its own card, the talk's best game, stands in their place.
  if (summary.chain) return ["chain"];
  // Word of the day leads with its word, and Guess it with its game.
  const word: TileKey[] = summary.word ? ["word"] : summary.guess ? ["guess"] : [];
  const grew: TileKey[] = assessment && assessment.skills.length > 0 ? ["skills"] : [];
  if (summary.short) return [...word, "notice", ...grew];
  if (error) return [...word, "failed"];
  // Ella's own talks are never scored: no place kept for skills grown.
  if (!assessment) return summary.unscored || summary.word ? [...word, "well", "fix"] : ["well", "fix", "skills"];
  const notes = assessment.notes;
  if (!notes) return [...word, ...grew, "notice"];
  const skills: TileKey[] = grew.length > 0 || aimToTry(assessment) ? ["skills"] : [];
  return [...word, "well", ...(notes.fix || fixPending ? (["fix"] as TileKey[]) : []), ...skills];
}

/** The skill to try next time: the one the talk aimed at, when it was scored
 * and counted none. Not when nothing could judge it: then nothing was missed. */
function aimToTry(assessment: Assessment | null): SkillAim | null {
  return assessment?.scored && assessment.skills.length === 0 ? (assessment.aim ?? null) : null;
}

const TILE_LABEL: Record<TileKey, string> = {
  word: "Today’s word",
  guess: "Guess it",
  chain: "Word chain",
  well: "Went well",
  fix: "One fix",
  skills: "Skills grew",
  notice: "Ella’s notes",
  failed: "Ella’s notes",
};

const TRY_NEXT = "Try next time";

/** "One fix", "Two fixes", "Three fixes": the tile's title, and its name. */
function fixesTitle(count: number) {
  return count === 2 ? "Two fixes" : count === 3 ? "Three fixes" : TILE_LABEL.fix;
}

function Tile({ kind, label, span, children }: { kind: TileKey; label: string; span: number; children: ReactNode }) {
  return (
    <section
      className={`recap-tile recap-tile--${kind}`}
      aria-label={label}
      style={span > 1 ? { gridColumn: `span ${span}` } : undefined}
    >
      {children}
    </section>
  );
}

function Waiting() {
  return (
    <span className="recap-waiting" role="status" aria-label="Ella is looking back over your talk…">
      <i />
      <i />
      <i />
    </span>
  );
}

function WentWell({ items, nothingToFix }: { items: string[] | null; nothingToFix: boolean }) {
  return (
    <>
      {items ? (
        <span className="recap-well__check" aria-hidden="true">
          <Check size={32} />
        </span>
      ) : (
        <span className="recap-well__ring" aria-hidden="true" />
      )}
      <h2 className="display recap-tile__title">Went well</h2>
      {items ? <WellItems items={nothingToFix ? [...items, "Nothing to fix"] : items} /> : <Waiting />}
    </>
  );
}

function WellItems({ items }: { items: string[] }) {
  return (
    <ul className="recap-well__list">
      {items.map((item) => (
        <li key={item} className={`display recap-well__item ${item.length > 22 ? "is-long" : ""}`.trim()}>
          <span className="recap-well__tick" aria-hidden="true">
            <Check size={15} />
          </span>
          {item}
        </li>
      ))}
    </ul>
  );
}

/** The fixes, one at a time, the best first: each is the learner's words, the
 * better way, and Ella saying it. More than one turns over with the arrows
 * either side of "Hear it". */
function Fixes({ fixes, ready, sessionId }: { fixes: Fix[]; ready: boolean; sessionId: string }) {
  const [shown, setShown] = useState(0);
  const at = Math.min(shown, Math.max(0, fixes.length - 1));
  return (
    <>
      <h2 className="display recap-tile__title">{fixesTitle(fixes.length)}</h2>
      {ready && fixes.length > 0 ? (
        // A fix of its own each, so turning over stops Ella saying the last.
        <FixLines
          key={at}
          fix={fixes[at]}
          index={at}
          sessionId={sessionId}
          turn={fixes.length > 1 ? { count: fixes.length, to: setShown } : null}
        />
      ) : (
        <Waiting />
      )}
    </>
  );
}

function FixLines({
  fix,
  index,
  sessionId,
  turn,
}: {
  fix: Fix;
  index: number;
  sessionId: string;
  /** How many fixes there are, and how to show another; null for one alone. */
  turn: { count: number; to: (index: number) => void } | null;
}) {
  const [hearing, setHearing] = useState(false);
  const stop = useRef<(() => void) | null>(null);
  const live = useRef(true);
  useEffect(
    () => () => {
      live.current = false;
      stop.current?.();
    },
    [],
  );

  /** Ella says the better line, in her own voice when the backend can give
   * it, and in the system's otherwise. */
  async function hear() {
    stop.current?.();
    setHearing(true);
    const done = () => {
      if (live.current) setHearing(false);
    };
    let audio = null;
    try {
      audio = (await bridge.speakFix?.(sessionId, index))?.audio ?? null;
    } catch {
      // Her own voice could not be had; the system's says it instead.
    }
    if (!live.current) return;
    stop.current = speakText(fix.better, audio, { onEnd: done, onError: done });
  }

  return (
    <>
      <p className={`display recap-fix__said ${fix.said.length > 20 ? "is-long" : ""}`.trim()}>
        <span className="sr-only">You said: </span>
        {fix.said}
      </p>
      <span className="recap-fix__arrow" aria-hidden="true">
        <svg viewBox="0 0 24 24" width="26" height="26">
          <path d="M12 5v13" />
          <path d="M6 12.5l6 6 6-6" />
        </svg>
      </span>
      <p className={`display recap-fix__better recap-fix__better--${fixSize(fix.better)}`}>
        <span className="sr-only">Better: </span>
        {fix.better}
      </p>
      <div className="recap-fix__controls">
        {turn && (
          <button
            className="recap-fix__turn"
            onClick={() => turn.to(index - 1)}
            disabled={index === 0}
            aria-label="Previous fix"
          >
            <TurnGlyph back />
          </button>
        )}
        <button
          className={`recap-fix__hear ${hearing ? "is-hearing" : ""}`.trim()}
          onClick={() => void hear()}
          aria-label="Hear it"
        >
          {hearing ? (
            <span className="recap-fix__wave" aria-hidden="true">
              <i />
              <i />
              <i />
              <i />
            </span>
          ) : (
            <SpeakerGlyph />
          )}
        </button>
        {turn && (
          <button
            className="recap-fix__turn"
            onClick={() => turn.to(index + 1)}
            disabled={index === turn.count - 1}
            aria-label="Next fix"
          >
            <TurnGlyph />
          </button>
        )}
      </div>
      {turn && (
        <p className="recap-fix__count">
          {index + 1} of {turn.count}
        </p>
      )}
    </>
  );
}

/** The arrow on a fix's turn-over buttons: back, or on. */
function TurnGlyph({ back = false }: { back?: boolean }) {
  return (
    <svg className="recap-turn" viewBox="0 0 24 24" width="20" height="20" aria-hidden="true">
      <path d={back ? "M14.5 6l-6 6 6 6" : "M9.5 6l6 6-6 6"} />
    </svg>
  );
}

/** The most blocks a skill's bar stacks. */
const MAX_BLOCKS = 5;

function SkillsGrew({ skills }: { skills: SkillGrowth[] | null }) {
  return (
    <>
      <h2 className="display recap-tile__title">Skills grew</h2>
      {skills ? <SkillBars skills={skills} /> : <Waiting />}
    </>
  );
}

/** Each skill a stack of blocks, one per talk that has shown it: today's on
 * top in green, the earlier ones under it in violet. The key names both, the
 * earlier ones only when a bar has them. */
function SkillBars({ skills }: { skills: SkillGrowth[] }) {
  const before = skills.some((skill) => Math.min(MAX_BLOCKS, skill.count) > 1);
  return (
    <>
      <ul className="recap-skills">
        {skills.map((skill) => {
          const blocks = Math.max(1, Math.min(MAX_BLOCKS, skill.count));
          return (
            <li
              key={skill.label}
              className="recap-skill"
              aria-label={`${skill.label}: ${skill.count === 1 ? "first time" : `${skill.count} talks`}`}
            >
              <span className="recap-skill__bar" aria-hidden="true">
                <span className={`recap-skill__today ${blocks > 1 ? "has-rest" : ""}`.trim()} />
                {blocks > 1 && (
                  <span className="recap-skill__rest" style={{ "--blocks": blocks - 1 } as CSSProperties} />
                )}
              </span>
              <span className="display recap-skill__label" aria-hidden="true">
                {skill.label}
              </span>
            </li>
          );
        })}
      </ul>
      <p className="recap-skills__key" aria-hidden="true">
        <span>
          <i />
          Today
        </span>
        {before && (
          <span>
            <i className="is-before" />
            Before
          </span>
        )}
      </p>
    </>
  );
}

/** A talk that counted no skill: the one it aimed at, to try next time, as the
 * curriculum says it. */
function TryNext({ aim }: { aim: SkillAim }) {
  return (
    <>
      <h2 className="display recap-tile__title">{TRY_NEXT}</h2>
      <p className="display recap-aim__label">{aim.label}</p>
      <p className="recap-aim__text">{aim.text}</p>
    </>
  );
}

/** Word of the day's word, and now what it means, to use today. */
function WordTile({ word }: { word: WordShown }) {
  return (
    <>
      <p className="word-label">Today’s word</p>
      <p className="display recap-word__text">{word.text}</p>
      <p className="recap-word__meaning">{word.meaning}</p>
      <p className="display recap-word__try">Try to use it today.</p>
    </>
  );
}

/** Word builder's Today's words, for a talk that revised earlier ones (Ella
 * Mobile's `words_recap_card.dart`): the new word, those known and those back
 * tomorrow, and how far the learner is through their level's words, with
 * what this talk made learned. */
function WordsRecapTile({ recap }: { recap: WordsRecap }) {
  const revised = recap.knew.length + recap.again.length;
  const sections: { label: string; kind: string; words: string[] }[] = [
    { label: "New today", kind: "new", words: [recap.word] },
    { label: "You knew", kind: "knew", words: recap.knew },
    { label: "Back tomorrow", kind: "again", words: recap.again },
  ].filter((section) => section.words.length > 0);
  return (
    <>
      <p className="word-label">Word builder</p>
      <p className="recap-today__summary">{wordsSummary(revised)}</p>
      {sections.map((section) => (
        <div key={section.kind} className={`recap-today__section is-${section.kind}`}>
          <p className="recap-today__label">{section.label}</p>
          <ul className="recap-today__list">
            {section.words.map((word) => (
              <li key={word} className="recap-today__word">
                {word}
              </li>
            ))}
          </ul>
        </div>
      ))}
      <div className="recap-today__progress">
        <p className="recap-today__level">
          {recap.level_name}
          {recap.new_learned > 0 && <span className="recap-today__added"> +{recap.new_learned} learned</span>}
        </p>
        <WordProgressBar progress={recap} />
        <p className="recap-today__count">{progressLine(recap)}</p>
      </div>
    </>
  );
}

/** "One new, two revised.", as the recap says how many words there were. */
export function wordsSummary(revised: number): string {
  const count = ["no", "one", "two", "three"][revised] ?? String(revised);
  return revised === 0 ? "One new word." : `One new, ${count} revised.`;
}

function Notice({ line }: { line: string }) {
  return (
    <>
      <p className="recap-tile__eyebrow">Ella’s notes</p>
      <p className="display recap-notice__line">{line}</p>
    </>
  );
}

function Failed({ message, onRetry }: { message: string; onRetry: () => void }) {
  return (
    <>
      <span className="recap-failed__icon" aria-hidden="true">
        <svg viewBox="0 0 24 24" width="36" height="36">
          <path d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3" />
          <path d="M19.5 4.5v4h-4" />
        </svg>
      </span>
      <h2 className="display recap-failed__title">Not just now</h2>
      <p className="recap-failed__line" role="alert">
        {message} Your streak still counts.
      </p>
      <button className="recap__button recap__button--retry" onClick={onRetry}>
        Try again
      </button>
    </>
  );
}

/** Guess it's own tile, first in the row (Mobile's `GuessRecapCard`):
 * "Guess it" over the talk's last game in a line, "Ella got your banana in
 * 6 questions.", and the describing words the learner said aloud in it on a
 * white panel, when they said any. */
function GuessTile({ card }: { card: GuessCard }) {
  return (
    <>
      <p className="guess-label">Guess it</p>
      <p className="display recap-guess__headline">{card.headline}</p>
      {card.words.length > 0 && (
        <div className="recap-guess__panel" data-testid="recap-guess-words">
          <p className="guess-label">Words you used</p>
          <ul className="recap-guess__words">
            {card.words.map((word) => (
              <li key={word}>{word}</li>
            ))}
          </ul>
          <p className="recap-guess__line">Good describing words. Use them again!</p>
        </div>
      )}
    </>
  );
}

/** Word chain's tile (Mobile's `ChainRecapCard`): "WORD CHAIN" over the
 * talk's best game in a line, and that game's words on a white panel,
 * Ella's a click from what they mean. */
function ChainTile({ card }: { card: ChainCard }) {
  return (
    <>
      <p className="chain-label">Word chain</p>
      <p className="display recap-chain__headline">{card.headline}</p>
      {card.links.length > 0 && (
        <div className="recap-chain__panel" data-testid="recap-chain-words">
          <p className="chain-label">Your chain</p>
          <ChainWords links={card.links} />
          <p className="recap-chain__line">{CHAIN_CLICK_NOTE}</p>
        </div>
      )}
    </>
  );
}

/** The game crossing the island put on Home (Mobile's `GuessUnlockedCard`,
 * "New in Practice" there), Guess it or the Maldives' Word chain: its tile
 * as the map's goals show it, its name, and that it can be played any time
 * now. Beside the talk's new words or a badge, a card above them; `alone`
 * in its column, a tile as tall as the others, its picture larger and
 * everything centred. */
function UnlockedTile({ game, alone }: { game: "guess" | "chain"; alone: boolean }) {
  return (
    <section className={`recap-tile recap-tile--unlocked${alone ? " is-alone" : ""}`} aria-label="New on Home">
      <GoalTile kind={game} met={false} size={alone ? 96 : 60} />
      <div className="recap-unlocked__text">
        <p className="recap-badge__label">New on Home</p>
        <p className="display recap-badge__name">{game === "chain" ? "Word chain" : "Guess it"}</p>
        <p className="recap-badge__line">Play it any time now.</p>
      </div>
    </section>
  );
}

/** The streak as it stands now, today's day already counted. */
/** What this talk did to the learner's words, as Ella Mobile's recap card
 * says it: the words it made theirs, and those said for the first time. */
function NewWordsTile({ words }: { words: TalkWords }) {
  return (
    <section className="recap-tile recap-tile--words" aria-label="New words">
      <p className="recap-badge__label">New words</p>
      {words.yours_now.length > 0 && (
        <div className="recap-words">
          <p className="recap-words__kind">Yours now</p>
          <ul className="recap-words__list is-yours">
            {words.yours_now.map((word) => (
              <li key={word}>{word}</li>
            ))}
          </ul>
        </div>
      )}
      {words.almost_now.length > 0 && (
        <div className="recap-words">
          <p className="recap-words__kind">Almost yours</p>
          <ul className="recap-words__list">
            {words.almost_now.map((word) => (
              <li key={word}>{word}</li>
            ))}
          </ul>
        </div>
      )}
      <p className="recap-badge__line recap-words__hint">Say a word in two talks to make it yours.</p>
    </section>
  );
}

/** A badge this talk earned, as Ella Mobile's recap card says it: "Badge
 * earned", its disc and name, and how many more came with it. Saved to the
 * profile already, since nothing stores a badge: it is read off the talks. */
function BadgeTile({ badges }: { badges: LearnerBadge[] }) {
  const [first, ...more] = badges;
  return (
    <section className="recap-tile recap-tile--badge" aria-label="Badge earned">
      <p className="recap-badge__label">Badge earned</p>
      <BadgeDisc badge={first} size={64} glyph={30} ring={0} className="badge-disc--pop" />
      <p className="display recap-badge__name">{first.name}</p>
      <p className="recap-badge__line">
        {more.length > 0 ? `and ${more.length} more` : ""}
        <span className="recap-badge__saved">{more.length > 0 ? " · " : ""}Saved to your profile</span>
      </p>
    </section>
  );
}

function StreakTile({ run }: { run: StreakRecap }) {
  return (
    <section className="recap-tile recap-tile--streak" aria-label="Streak">
      <span className="recap-streak__flame">
        <FlameGlyph className="flame--recap" />
      </span>
      <p className="sr-only">
        {run.to} day streak{run.chip ? `. ${run.chip}` : ""}
      </p>
      <div className="display recap-streak__count" aria-hidden="true">
        <span>{run.to}</span>
      </div>
      <p className="display recap-streak__label" aria-hidden="true">
        day streak
      </p>
      {run.chip && (
        <span className="display recap-streak__chip" aria-hidden="true">
          {run.chip}
        </span>
      )}
      <ol className="recap-week" aria-hidden="true">
        {run.week.map((day, index) => (
          <li key={index} className={`recap-week__day is-${day.state}`}>
            <span className="recap-week__dot">
              {day.state === "done" && <Check size={14} />}
              {day.state === "new" && (
                <span className="recap-week__fill">
                  <Check size={14} />
                </span>
              )}
            </span>
            <small>{day.label}</small>
          </li>
        ))}
      </ol>
    </section>
  );
}

/* ----------------------------------------------------------- the footer --- */

function LevelPill({ standing, onLevels }: { standing: Standing; onLevels: () => void }) {
  return (
    <button
      className={`recap-level ladder-${levelTone(standing.level_number)}`}
      onClick={onLevels}
      aria-label={`Level ${standing.level_number}: ${standing.level_name}, Step ${standing.step} of ${standing.step_count}. See all levels`}
    >
      <span className="recap-level__text">
        <span className="recap-level__label">
          Level {standing.level_number} · Step {standing.step} of {standing.step_count}
        </span>
        <strong className="display">{standing.level_name}</strong>
      </span>
      <span className="recap-level__bar" aria-hidden="true">
        <span style={{ width: `${standing.percent}%` }} />
      </span>
    </button>
  );
}

/* -------------------------------------------------------------- helpers --- */

function firstName(name: string) {
  return name.trim().split(/\s+/)[0] || "friend";
}

/** The hero line's size, stepping down as it gets longer. */
function heroSize(line: string): "lg" | "md" | "sm" {
  return line.length <= 20 ? "lg" : line.length <= 26 ? "md" : "sm";
}

function fixSize(line: string): "lg" | "md" | "sm" {
  return line.length <= 16 ? "lg" : line.length <= 30 ? "md" : "sm";
}

function Check({ size }: { size: number }) {
  return (
    <svg className="recap-check" viewBox="0 0 24 24" width={size} height={size} aria-hidden="true">
      <path d="M5 12.5l4.5 4.5L19 7.5" />
    </svg>
  );
}

function SpeakerGlyph() {
  return (
    <svg className="recap-speaker" viewBox="0 0 24 24" width="25" height="25" aria-hidden="true">
      <path className="recap-speaker__cone" d="M4 9.5h3.2L12 5.5v13l-4.8-4H4z" />
      <path d="M15.5 9a4 4 0 010 6" />
      <path d="M18.2 6.3a8 8 0 010 11.4" />
    </svg>
  );
}

function SpeechGlyph() {
  return (
    <svg viewBox="0 0 24 24" width="52" height="52" aria-hidden="true">
      <path
        fill="currentColor"
        fillRule="evenodd"
        clipRule="evenodd"
        d="M12 2.9c5.3 0 9.6 3.5 9.6 7.8 0 4.3-4.3 7.8-9.6 7.8-.86 0-1.7-.09-2.5-.26l-3.9 1.86c-.9.43-1.86-.46-1.5-1.4l.94-2.5C3.4 14.9 2.4 13 2.4 10.7c0-4.3 4.3-7.8 9.6-7.8z"
      />
    </svg>
  );
}

function LockGlyph() {
  return (
    <svg viewBox="0 0 24 24" width="42" height="42" aria-hidden="true">
      <rect x="5" y="10.5" width="14" height="10" rx="2.5" />
      <path d="M8 10.5V8a4 4 0 018 0v2.5" />
    </svg>
  );
}
