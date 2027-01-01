import type { CSSProperties } from "react";
import { EllaMascot } from "./EllaMascot";
import { OtherCopyNotice } from "./OtherCopyNotice";
import { LevelCard } from "./LevelCard";
import { FlameGlyph } from "./Sidebar";
import { DailyNewsCard } from "./NewsTalk";
import { DailyChainCard } from "./ChainTalk";
import { DailyGuessCard } from "./GuessTalk";
import { DailyWordCard } from "./WordOfTheDay";
import { IslandStrip, QUICK_PRACTICE, withStep } from "./IslandMap";
import { PetStrip } from "./Pets";
import { ShellGlyph } from "./Quests";
import { GoalOnStreak, runningGoal } from "./StreakGoal";
import {
  moreTalks,
  recommendedTopicId,
  spokenAmount,
  spokenTimeKnown,
  streak,
  unfinishedSession,
  weeklyDigest,
} from "../lib/presentation";
import type { AppSnapshot, MentorLesson, Tone, Topic } from "../types";

/** What Ella says in Today's talk's place while the level check is owed: Ella
 * Mobile's `placementInvitation`. */
export const LEVEL_CHECK_INVITATION =
  "I’ve updated how I choose your practice. Let’s talk to see what fits your English now.";

/** The four cards under "More topics": one tall, two small, one wide, each in
 * its own colour. Topics fill them in the order the backend offers them. */
const SLOTS: Array<{ slot: TopicSlot; tone: Tone }> = [
  { slot: "tall", tone: "green" },
  { slot: "small", tone: "pink" },
  { slot: "small", tone: "orange" },
  { slot: "wide", tone: "ink" },
];

export function HomeScreen({
  snapshot,
  busy,
  mood = "eager",
  onStart,
  onLesson,
  onWord,
  onNews = () => {},
  onGuess = () => {},
  onChain = () => {},
  onResume,
  onLevels,
  onAllTopics,
  onLevelCheck,
  onIslands,
  onQuests,
  onFriends,
  onShells,
  onPickGoal,
}: {
  snapshot: AppSnapshot;
  /** The island map, from its card on the rail, while it is switched on. */
  onIslands?: () => void;
  /** The day's quests, from the chest on the island card: the sheet, or a
   * ready chest opened. */
  onQuests?: () => void;
  /** Friends, from the card under the level, with the island map on. */
  onFriends?: () => void;
  /** Where the shells counter leads, with the island map on: the Shop, where
   * they are spent, or before the learner has a friend, Friends. */
  onShells?: () => void;
  /** Opens the sheet to pick a streak goal, while none runs. */
  onPickGoal?: () => void;
  busy: boolean;
  /** How Ella greets the learner, as on Ella Mobile: eager for the next talk,
   * or happy once they have finished one. */
  mood?: "eager" | "happy";
  onStart: (topic: Topic) => void;
  /** Today's talk once Ella has a lesson ready: her lesson, in today's topic. */
  onLesson: (lesson: MentorLesson) => void;
  /** Word of the day, from its card under Today's talk. */
  onWord: () => void;
  /** News talk, from its card beside Today's word. */
  onNews?: () => void;
  /** Guess it, from its card once Sri Lanka is crossed. */
  onGuess?: () => void;
  /** Word chain, from its card once the Maldives is crossed. */
  onChain?: () => void;
  onResume: (sessionId: string) => void;
  onLevels: () => void;
  /** "View all": every topic at the learner's level, on a page of its own. */
  onAllTopics: () => void;
  /** The level check, from its invitation in Today's talk's place. */
  onLevelCheck: () => void;
}) {
  const name = snapshot.learner?.name ?? "friend";
  const digest = weeklyDigest(snapshot.progress);
  const run = streak(snapshot.progress);
  // The streak goal that runs, as Mobile's streak pill shows it: "4/7".
  const goal = runningGoal(snapshot.streak_goal);
  // `streak` marks today "done" once the learner has given an answer today, so
  // a remaining "today" cell means they have not said anything to Ella yet.
  const talkedToday = !run.week.some((day) => day.state === "today");

  // Today's talk is Ella's lesson once she has one ready, as on Ella Mobile:
  // the skill it teaches, what she says of it, and "Start the lesson".
  const lesson = snapshot.lesson ?? null;
  // Until then, how many more talks it takes (`lesson::talks_to_lesson`).
  const countdown = lesson ? null : snapshot.talks_to_lesson ?? null;
  // While a step comes before her lesson, the card offers it, as Mobile's
  // island Home does: "Quick practice", on the lesson's topic in plain words
  // (the skill's own name is a grammar word as often as not), and no mic, as
  // nothing in it is said but tapped. Its end starts the lesson.
  const step = lesson?.step ? QUICK_PRACTICE : null;
  const recommended = lesson?.topic.id ?? recommendedTopicId(snapshot);
  const featured =
    snapshot.topics.find((topic) => topic.id === recommended) ?? lesson?.topic ?? snapshot.topics[0];
  const others = snapshot.topics.filter((topic) => topic.id !== featured?.id);
  const shown = others.slice(0, SLOTS.length);

  const unfinished = unfinishedSession(snapshot);
  // While the level check is owed, it is Today's talk, as on Ella Mobile.
  const recheckDue = snapshot.placement_recheck_due === true;

  return (
    <div className="screen screen--home" data-screen="home">
      <header className="page-head page-head--home">
        <div className="page-head__words">
          <h1 className="display">Namaste, {name}!</h1>
          <p className="page-head__sub">Ready for today&rsquo;s talk?</p>
        </div>
        {/* The learner's shells, as Mobile's Home header counts them, with
            the island map on: they open the Shop. */}
        {snapshot.path && typeof snapshot.shells === "number" && onShells && (
          <button
            className="home-shells"
            onClick={onShells}
            aria-label={`${snapshot.shells} ${snapshot.shells === 1 ? "shell" : "shells"}`}
            data-testid="home-shells"
          >
            <ShellGlyph size={17} />
            <span className="display" aria-hidden="true">
              {snapshot.shells}
            </span>
          </button>
        )}
      </header>

      <OtherCopyNotice />

      <div className="home-body">
        <div className="home-main">
          {recheckDue ? (
            <section className="today">
              <EllaMascot variant="home" className="ella--home-peek" expression="homeEager" decorative />
              <div className="today__card" data-testid="level-check-invitation">
                <div className="today__text">
                  <p className="eyebrow">Talk with Ella</p>
                  <p className="today__blurb">{LEVEL_CHECK_INVITATION}</p>
                </div>
                <button className="btn btn--violet btn--talk" disabled={busy} onClick={onLevelCheck}>
                  <MicGlyph size={17} />
                  Start talking
                </button>
              </div>
            </section>
          ) : featured && (
            <section className="today">
              <EllaMascot
                variant="home"
                className="ella--home-peek"
                expression={mood === "happy" ? "homeHappy" : "homeEager"}
                decorative
              />
              <div className={`today__card ${lesson ? "today__card--lesson" : ""}`.trim()}>
                <div className="today__text">
                  <p className="eyebrow">{step ?? (lesson ? "Today’s lesson" : "Today’s talk")}</p>
                  <h2 className="today__title">{step && lesson ? lesson.topic.label : (lesson?.title ?? featured.label)}</h2>
                  <p className="today__blurb">{lesson?.detail ?? featured.blurb}</p>
                  {countdown !== null && countdown > 0 && (
                    <p className="today__countdown">{moreTalks(countdown)} to your lesson with Ella</p>
                  )}
                </div>
                <button
                  className="btn btn--violet btn--talk"
                  disabled={busy}
                  onClick={() => (lesson ? onLesson(lesson) : onStart(featured))}
                >
                  {!step && <MicGlyph size={17} />}
                  {step ? `Start ${step.toLowerCase()}` : lesson ? "Start the lesson" : "Start talking"}
                </button>
              </div>
            </section>
          )}

          {/* Today's word, and the day's news beside it, under Today's talk
              as on Ella Mobile, each until it has been played today. The news
              card needs a story from the proxy: offline, there is none. */}
          {(snapshot.word || snapshot.news || snapshot.guess || snapshot.chain) && (
            <div
              className={`daily-row${
                // Four cards share the row as two rows of two, each as wide
                // as one of two, so no title is cut short.
                [snapshot.word, snapshot.news, snapshot.guess, snapshot.chain].filter(Boolean).length === 4
                  ? " is-two-rows"
                  : ""
              }`}
            >
              {snapshot.word && (
                <DailyWordCard word={snapshot.word} builder={snapshot.word_builder} disabled={busy} onStart={onWord} />
              )}
              {snapshot.news && <DailyNewsCard news={snapshot.news} disabled={busy} onStart={onNews} />}
              {snapshot.guess && <DailyGuessCard disabled={busy} onStart={onGuess} />}
              {snapshot.chain && <DailyChainCard disabled={busy} onStart={onChain} />}
            </div>
          )}

          <div className="section-head">
            <h3>More topics</h3>
            {others.length > SLOTS.length && (
              <button className="section-head__link" onClick={onAllTopics}>
                View all
              </button>
            )}
          </div>

          <div className="topics">
            {shown.map((topic, index) => (
              <TopicCard
                key={topic.id}
                topic={topic}
                slot={SLOTS[index].slot}
                tone={SLOTS[index].tone}
                disabled={busy}
                onStart={onStart}
              />
            ))}
          </div>
        </div>

        <aside className="rail">
          {snapshot.standing && <LevelCard standing={snapshot.standing} onOpen={onLevels} />}

          {/* The learner's friend, under their level, as Mobile's Home has
              it: with the island map on, as the friends live on its islands. */}
          {snapshot.path && onFriends && (
            <PetStrip pet={snapshot.pet} standing={snapshot.standing} onOpen={onFriends} />
          )}

          {snapshot.path && onIslands && (
            <IslandStrip
              path={withStep(snapshot.path, lesson)}
              onOpen={onIslands}
              quests={snapshot.quests}
              onQuests={onQuests}
            />
          )}

          {unfinished && (
            <section className="card card--resume">
              <p className="eyebrow">Unfinished talk</p>
              <h4>{unfinished.topic_label}</h4>
              <p className="card__note">
                You left this conversation open. Ella still remembers where you were.
              </p>
              <button
                className="btn btn--violet btn--block"
                disabled={busy}
                onClick={() => onResume(unfinished.id)}
              >
                Continue talking
              </button>
            </section>
          )}

          <section className="card card--streak">
            <span className="card--streak__orb" aria-hidden="true" />
            <div className="streak-head">
              <FlameGlyph />
              <div>
                {goal ? (
                  <strong className="display" aria-label={`${run.days} of ${goal.days} days`}>
                    {run.days}
                    <span className="streak-head__goal">/{goal.days}</span> {goal.days === 1 ? "day" : "days"}
                  </strong>
                ) : (
                  <strong className="display">
                    {run.days} {run.days === 1 ? "day" : "days"}
                  </strong>
                )}
                <small>talking streak</small>
              </div>
            </div>
            <ol className="week">
              {run.week.map((day, index) => (
                <li key={index} className={`week__day is-${day.state}`}>
                  <span className="week__mark">
                    <svg viewBox="0 0 24 24" aria-hidden="true">
                      <path d="M20 6L9 17L4 12" />
                    </svg>
                  </span>
                  <small>{day.label}</small>
                </li>
              ))}
            </ol>
            <p className="streak-foot">
              {talkedToday
                ? "Nice, today is already done."
                : `Talk today to make it ${run.days + 1}!`}
            </p>
            <GoalOnStreak standing={snapshot.streak_goal} days={run.days} onPick={onPickGoal} />
          </section>

          <section className="card card--week">
            <p className="eyebrow">This week</p>
            <dl className="stats">
              <div>
                <dt className="display">{digest.talks}</dt>
                <dd>{digest.talks === 1 ? "talk" : "talks"}</dd>
              </div>
              <WeekSpoken spokenMs={digest.spokenMs} answers={digest.answers} known={spokenTimeKnown(snapshot.progress)} />
            </dl>
          </section>
        </aside>
      </div>
    </div>
  );
}

/**
 * This week's time spoken, as the design has it. Until Ella has kept the
 * length of a spoken answer there is no time to add up — answers from before
 * she kept it, and typed ones, have none — so the answers stand in for it.
 */
function WeekSpoken({ spokenMs, answers, known }: { spokenMs: number; answers: number; known: boolean }) {
  if (!known) {
    return (
      <div>
        <dt className="display">{answers}</dt>
        <dd>{answers === 1 ? "answer spoken" : "answers spoken"}</dd>
      </div>
    );
  }
  const { value, unit } = spokenAmount(spokenMs);
  return (
    <div>
      <dt className="display">{value}</dt>
      <dd>{unit} spoken</dd>
    </div>
  );
}

/** A topic card's shape: Home's tall card quotes Ella's opener, a small one
 * stacks its title over its meta line, and a wide one sets them side by side. */
export type TopicSlot = "tall" | "small" | "wide";

export function TopicCard({
  topic,
  slot,
  tone,
  disabled,
  onStart,
  style,
}: {
  topic: Topic;
  slot: TopicSlot;
  tone: Tone;
  disabled: boolean;
  onStart: (topic: Topic) => void;
  /** Where "All topics" places it in its grid. */
  style?: CSSProperties;
}) {
  return (
    <button
      className={`topic topic--${slot} tone-${tone}`}
      disabled={disabled}
      onClick={() => onStart(topic)}
      style={style}
    >
      <span className="topic__title">{topic.label}</span>
      {slot === "tall" && (
        <span className="mono topic__bubble">
          <span className="topic__quote">{topic.opener}</span>
        </span>
      )}
      <span className="mono topic__meta">{topic.meta}</span>
    </button>
  );
}

export function MicGlyph({ size = 36 }: { size?: number }) {
  return (
    <svg viewBox="0 0 24 24" width={size} height={size} fill="currentColor" aria-hidden="true">
      <path d="M12 3a3 3 0 013 3v5a3 3 0 01-6 0V6a3 3 0 013-3z" />
      <path d="M6 11a6 6 0 0012 0h2a8 8 0 01-7 7.94V21h-2v-2.06A8 8 0 014 11z" />
    </svg>
  );
}
