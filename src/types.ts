export type Speaker = "learner" | "ella";
export type SkillStrand = "vocabulary" | "grammar" | "fluency";

/** The one learner a laptop keeps. */
export interface Learner {
  name: string;
  /** Collected during onboarding so Ella can pick age-appropriate topics. */
  age?: number | null;
  level_name: string;
  created_at: string;
  /** `#RRGGBB`: the colour of their avatar, which names it (`lib/avatar.ts`).
   * Null until they have one. */
  avatar_color?: string | null;
  /** Whether they have chosen the PIN that signs them in. A learner saved
   * before PINs has none, and is asked to choose one. The PIN itself never
   * leaves the backend. */
  has_pin: boolean;
}

/** Whoever is saved on this laptop, as the welcome-back step greets them. */
export interface LearnerProfile {
  name: string;
  avatar_color?: string | null;
}

/** One learner kept on this laptop, as the learner picker shows them. */
/** How Ella behaves on this laptop while her window is closed. Mirrors
 * `DesktopSettings` in src-tauri/src/desktop_settings.rs. */
export interface DesktopSettings {
  /** Closing the window leaves Ella in the tray; off, closing quits. */
  keep_running: boolean;
  /** Ella starts hidden in the tray when the laptop starts. */
  start_with_laptop: boolean;
  /** `HH:MM`: a daily practice notification. Null is none. */
  reminder: string | null;
  /** Ella lets go of her model after a while hidden, for a laptop short of memory. */
  free_memory_when_hidden: boolean;
}

export interface ProfileEntry {
  id: string;
  name: string;
  avatar_color?: string | null;
  /** Whether picking them asks for their PIN. */
  has_pin: boolean;
  /** The learner whose talks are open now. */
  active: boolean;
}

/** One local calendar day on which the learner gave at least one answer. */
export interface DayActivity {
  /** `YYYY-MM-DD` on the learner's own clock. */
  day: string;
  /** Talks whose first answer fell on this day, so a talk that ran past
   * midnight is counted once, not on both days. */
  talks: number;
  /** Answers given this day, in any talk. */
  answers: number;
  /** How long this day's spoken answers lasted. Typed answers, and spoken
   * ones from before Ella kept their length, add nothing. */
  spoken_ms: number;
}

/** One finished talk, as the badges read them. */
export interface FinishedTalk {
  /** The topic, chore or placement (`placement`) it was. */
  topic_id: string;
  /** `YYYY-MM-DD` it ended on, on the learner's own clock. */
  day: string;
  /** A ledger chore whose character agreed at or past the target. */
  goal_met: boolean;
}

/** What the signed-in learner has done, over their whole history. */
export interface LearnerProgress {
  /** Every day they talked on, newest first. Not capped. */
  days: DayActivity[];
  /** Talks that were finished with at least one answer in them. */
  talks_finished: number;
  /** Every answer given, in finished talks or not. */
  answers: number;
  /** Topic and chore ids of the finished talks, each once. */
  finished_topics: string[];
  /** Ledger chores whose goal a finished talk met, each once. */
  chores_met: string[];
  /** Every finished talk, the first to end first. */
  talks: FinishedTalk[];
  /** How long the spoken answers lasted, over the `spoken_answers` whose
   * length was kept. None kept means not known yet, not nothing said. */
  spoken_ms: number;
  spoken_answers: number;
  /** Their XP, from every answer said aloud (`xp.rs`). Left out only by an
   * older backend. */
  xp?: XpView;
  /** Every placement, and every talk that moved them up a level, the first
   * first: what the level badges are earned from. */
  level_ups?: LevelUp[];
}

/** A talk that left the learner on a higher level: a placement, or one that
 * finished a level. */
export interface LevelUp {
  /** The level it left them on, 1 to 6. */
  level_number: number;
  /** `YYYY-MM-DD` it ended on. */
  day: string;
  placement: boolean;
}

/** A learner's XP: in all, and earned today, with the spoken time that makes
 * one, so the XP sheet names the backend's rate rather than one of its own. */
export interface XpView {
  total: number;
  today: number;
  ms_per_xp: number;
}

/** A topic as its cards print it, from `shared/topics.json`. */
export interface Topic {
  id: string;
  label: string;
  /** `role_play`, `vocab`, `grammar`, `real_life`, `culture`, `debate` or `fluency`. */
  kind: string;
  minutes: number;
  /** The card's mono line: "ROLE-PLAY · ~5 MIN", or a cadence of its own. */
  meta: string;
  /** The "Today's talk" card's line about it. */
  blurb: string;
  /** What Ella says first, after greeting the learner; the tall card quotes it. */
  opener: string;
}

export interface Message {
  id: string;
  speaker: Speaker;
  content: string;
  turn: number;
  created_at: string;
}

export interface Session {
  id: string;
  topic_id: string;
  topic_label: string;
  status: "active" | "complete";
  started_at: string;
  completed_at?: string | null;
  messages: Message[];
  /** On a Word of the day talk, the word its card shows; absent otherwise. */
  word?: WordShown | null;
  /** On a News talk, the story its card shows; absent otherwise. */
  news?: NewsShown | null;
  /** On a Guess it talk, where its game stands; absent otherwise. */
  guess?: GuessShown | null;
  /** On a Word chain talk, where its game stands; absent otherwise. */
  chain?: ChainShown | null;
}

/** A day's story, as Home's news card and a News talk's card show it
 * (`news.rs`). */
/** Who guesses in a game of Guess it: Ella the learner's thing, or the learner hers. */
export type GuessGame = "ella" | "you";
/** Where a game of Guess it stands. */
export type GuessPhase = "write" | "ask" | "guess" | "reveal" | "end";
/** How a game of Guess it ended. */
export type GuessEnding = "got" | "stumped" | "nofit" | "found" | "told";

/** A Guess it talk as the window is shown it (`guess.rs`, `GuessShown`):
 * never Ella's thing before her game ends. */
export interface GuessShown {
  game: GuessGame;
  phase: GuessPhase;
  scene: string;
  /** The scene is Sri Lanka's, the island whose game Guess it is. */
  island: boolean;
  /** The moves on a button so far, which `guess_next` is sent. */
  step: number;
  /** Questions used in this game. */
  asked: number;
  max: number;
  /** Ella's guess, while the learner says yes or no to it. */
  guess: string | null;
  /** At a game's end: the thing, how it ended, whether the written thing fit, and the note on it. */
  word: string | null;
  result: GuessEnding | null;
  fit: boolean | null;
  note: string;
  score: { you: number; ella: number };
  /** At a game's end, whose game comes next. */
  next: GuessGame | null;
  /** Words a beginner may start with while someone asks; absent for others. */
  starters?: string[];
}

/** Where a game of Word chain stands: the learner's word is wanted, or it is over. */
export type ChainPhase = "turn" | "end";
/** How a game of Word chain ended: five words in a row (`won`), the time
 * running out (`late`), a word with another first letter, a word already
 * said (`again`), or Ella's help in place of the game (`stopped`). */
export type ChainResult = "won" | "late" | "letter" | "again" | "stopped";

/** One word of the chain: Ella's comes with what it means. */
export interface ChainLink {
  by: "ella" | "you";
  word: string;
  meaning?: string | null;
}

/** A Word chain talk as the window is shown it (`chain.rs`, `ChainShown`). */
export interface ChainShown {
  phase: ChainPhase;
  /** The moves so far, which `chain_next` is sent. */
  step: number;
  /** The round, from 1, while it is the learner's turn; their words once it is over. */
  round: number;
  rounds: number;
  /** A turn's time. */
  seconds: number;
  /** The letter the learner's word must start with, on their turn. */
  letter: string | null;
  links: ChainLink[];
  /** A word heard that is no word, to be said again. */
  heard: string | null;
  result: ChainResult | null;
  /** The word of the learner's that ended the game. */
  missed: string | null;
  /** A word that would have fit, when time ran out or the letter was wrong. */
  could: string | null;
}

/** A Word chain talk moved on with no word: the time ran out, or Try again
 * or Play again. Ella's line, the game, and her line said. */
export interface ChainMoved {
  ella_message: Message;
  chain: ChainShown;
  spoken: SpokenLine;
}

/** A Guess it talk moved on by a button: Ella's line, the game, and her line said. */
export interface GuessMoved {
  ella_message: Message;
  guess: GuessShown;
  spoken: SpokenLine;
}

export interface NewsShown {
  /** "Pune opens a new metro line". */
  headline: string;
  /** What it is about: "Space news", or "India news" or "World news". */
  category: string;
  /** Whether it is the day's own news, not an earlier day's or Ella's own. */
  fresh: boolean;
  /** What the card's Meaning shows; absent when the story has none. */
  headline_help?: HeadlineHelp | null;
}

/** Help with a headline: it said simply, its hard words, and in Hindi. */
export interface HeadlineHelp {
  simple: string;
  words: { word: string; meaning: string }[];
  hindi: string;
}

/** Today's word, as Home's daily card, the word talk's card and its recap
 * show it. */
export interface WordShown {
  text: string;
  /** What Ella says it means: only the recap shows it, since the talk opens
   * by asking whether the learner knows. */
  meaning: string;
  /** The word as it is heard in a line, lower case ("brave", "bravely"):
   * each is bold where Ella says it. */
  forms: string[];
  /** While Ella revises earlier words, which the card shows: "REVISE · 2 OF 3". */
  revising?: WordRevising | null;
  /** Today's words in a talk that revises earlier ones, the new word first;
   * absent otherwise. */
  today?: TodayWord[];
}

/** Where a word talk is in the earlier words it revises. */
export interface WordRevising {
  at: number;
  of: number;
  /** The day the learner had it, `YYYY-MM-DD`. */
  had: string;
}

/** One of today's words, on the word talk's row of them. */
export interface TodayWord {
  text: string;
  /** Today's new word, rather than one revised. */
  new: boolean;
  state: "now" | "next" | "done" | "knew" | "again";
}

/** How far the learner is through their level's words. */
export interface WordProgress {
  learned: number;
  learning: number;
  to_go: number;
  of: number;
}

/** Word builder on Home and My words: the level's name, its counts, and the
 * words learned, the latest first. */
export interface WordBuilder extends WordProgress {
  level_name: string;
  learned_words: string[];
}

/** The recap's Today's words, for a word talk that revised earlier ones. */
export interface WordsRecap extends WordProgress {
  word: string;
  level_name: string;
  knew: string[];
  again: string[];
  /** How many words this talk made learned. */
  new_learned: number;
}

export interface SessionListItem {
  id: string;
  topic_id: string;
  topic_label: string;
  status: "active" | "complete";
  started_at: string;
  message_count: number;
}

export interface EngineComponent {
  name: string;
  ready: boolean;
  detail: string;
}

export interface EngineStatus {
  mode: "demo" | "local";
  label: string;
  ready: boolean;
  components: EngineComponent[];
}

export interface AppSnapshot {
  /** The learner while signed in; null when signed out or nobody is saved. */
  learner?: Learner | null;
  /** Whoever is saved on this laptop, signed in or not; null on a laptop
   * nobody has used yet. */
  saved_learner?: LearnerProfile | null;
  /** Every learner saved on this laptop, signed in or not, oldest first, for
   * the learner picker. Empty on a laptop nobody has used yet. */
  profiles?: ProfileEntry[];
  /** Every topic written for the learner's level, in the order Home offers
   * them: today's talk first. */
  topics: Topic[];
  /** The talk Home will lead with tomorrow, which the recap suggests; null
   * when signed out. */
  tomorrow_topic?: Topic | null;
  /** The signed-in learner's five newest talks, newest first. Empty when
   * signed out. */
  recent_sessions: SessionListItem[];
  /** All zero and empty when nobody is signed in. */
  progress: LearnerProgress;
  /** Where the signed-in learner stands in the curriculum; null when signed out. */
  standing?: Standing | null;
  /** The lesson Ella, as mentor, has ready: Home's Today's talk is then that
   * lesson, and the mentor card on Talk partners offers it. Null when she has
   * none, and when signed out. */
  lesson?: MentorLesson | null;
  /** With no lesson ready, how many more successful talks until Ella has one:
   * Home's "2 more talks to your lesson with Ella". Null while one is ready,
   * and when signed out. */
  talks_to_lesson?: number | null;
  /** The learner owes the level check (`placement_recheck`): Home invites
   * them to it, and every other talk waits for it. */
  placement_recheck_due?: boolean;
  /** Today's Word of the day, for Home's daily card under Today's talk. Null
   * once the learner has played it today, and when signed out. */
  word?: WordShown | null;
  /** The day's story, for Home's News talk card. Null before the laptop has
   * had one from the proxy, once the learner has talked about the news
   * today, below A2, and when signed out. */
  news?: NewsShown | null;
  /** Whether Home offers Guess it: once Sri Lanka, the island whose game it
   * is, is crossed, with the map on. */
  guess?: boolean;
  /** Whether Home offers Word chain: once the Maldives, the island whose
   * game it is, is crossed, with the map on. */
  chain?: boolean;
  /** How far the learner is through their level's words, for Home's Word
   * builder card and My words. Null when signed out. */
  word_builder?: WordBuilder | null;
  /** The learner's words, for Profile's "My words" card (`vocab.rs`). Null
   * when signed out. */
  words?: LearnerWords | null;
  /** Where the learner is on the island map (`islands.rs`). Null or left out
   * while the map is switched off, when signed out, and when it could not be
   * worked out: Home then shows no island. */
  path?: PathView | null;
  /** The day's quests and their chest, with the island map on (`quests.rs`). */
  quests?: DailyQuests | null;
  /** The shells the learner has, with the island map on: the 20 every
   * learner starts with, and every one earned or spent since. */
  shells?: number | null;
  /** Their pet as Home shows it (`pets.rs`), with the island map on; null
   * before they choose one. */
  pet?: HomePet | null;
  /** Where the learner stands with their streak goal, with the island map
   * on (`streak_goals::GoalStanding`). */
  streak_goal?: StreakGoalStanding | null;
  /** What the learner answered in Ella's introduction (`onboarding_intro.rs`),
   * with the island map on: its being there is what tells onboarding to show
   * the introduction. Null or left out otherwise. */
  onboarding_answers?: OnboardingAnswers | null;
  engine_status: EngineStatus;
}

/** One goal of the island the learner is on: `words` made their own, or
 * talks of a mode (`word`, `news`) since they stepped on. */
export interface GoalView {
  kind: string;
  have: number;
  need: number;
}

/** What crossing an island took. */
export interface IslandStats {
  talks: number;
  lessons: number;
  words: number;
  minutes: number;
}

/** An island as the map shows it. */
export interface PathIsland {
  name: string;
  stops: number;
  /** What crossing it took, once crossed. */
  crossed?: IslandStats;
  /** Passed by without being stepped onto. */
  bypassed?: boolean;
}

/** Where the learner is on the island map, as Ella Mobile's `PathView`. */
export interface PathView {
  /** The island they are on, by its place on the route. */
  island: number;
  islands: PathIsland[];
  /** Stops cleared on it. */
  walked: number;
  /** Talks towards Ella's next lesson, 0 to 2; 2 once it is ready. */
  part: number;
  /** Ella has a lesson ready: the learner stands on the next stop. */
  ready: boolean;
  /** Successful talks until she has one; absent where there is no counting
   * them, and the map shows no count. */
  talks_left?: number;
  goals: GoalView[];
  /** Crossed, with nowhere further to go. */
  done: boolean;
  /** On Andaman, the lap they are on, from 1. */
  lap?: number;
  /** The step to do before her lesson, "Quick practice", while there is one:
   * the app's own word, from the lesson it holds (`withStep`), as on Ella
   * Mobile. The backend sends the path without it. */
  step?: string;
}

/** An island a talk crossed, for the recap's card. */
export interface IslandCrossing extends IslandStats {
  /** Its place on the route. */
  island: number;
  name: string;
  /** On Andaman, the lap just finished. */
  lap?: number;
  /** The game crossing it put on Home, by its kind: `guess` after Sri Lanka. */
  unlocks?: string;
  /** The chest on its card (`quests.rs`): the shells the crossing earned and
   * the bonus on top. Only on an island's first crossing, with the quests on. */
  chest?: IslandChest;
  /** The friend who waits on the island it brought the learner to
   * (`pets::FriendWaiting`); absent for an island no friend lives on, a lap of
   * Andaman, a learner with no pet yet, and one they have met. */
  friend?: FriendWaiting;
}

/** What an island's chest held (`quests::IslandChest`). */
export interface IslandChest {
  shells: number;
  bonus: number;
  /** The island's souvenir, for the pet's closet; absent for an island with
   * none, and for a learner who had no pet when they crossed it. */
  souvenir?: { id: string; name: string };
}

/** What a daily quest asks, by the name it is kept under (`quests::QuestKind`). */
export type QuestKind = "talks" | "xp" | "lesson" | "word" | "news";

/** A daily quest, and how far the learner is with it (`quests::QuestView`). */
export interface DailyQuest {
  kind: QuestKind;
  need: number;
  /** What it asks: "Earn 30 XP". */
  title: string;
  /** How far they are, at most `need`. */
  have: number;
  done: boolean;
}

/** The day's chest: locked until all its quests are done, then ready, then open. */
export type ChestState = "locked" | "ready" | "open";

/** The learner's quests today, and their chest (`quests::QuestsView`). */
export interface DailyQuests {
  /** The laptop's day they are for, `YYYY-MM-DD`, which opening the chest names. */
  day: string;
  quests: DailyQuest[];
  chest: { state: ChestState; shells?: number };
}

/** The day's quests after a talk, with the ones it finished (`quests::QuestsAfterTalk`). */
export interface QuestsAfterTalk extends DailyQuests {
  finished: QuestKind[];
}

/** What opening the day's chest answers (`quests::ChestOpened`). */
export interface ChestOpened {
  shells: number;
  /** Every shell the learner has now. */
  total: number;
  /** Today's quests after, when the chest was today's. */
  quests?: DailyQuests;
}

/** A friend a learner can have, by its id (`pets::ANIMALS`). */
export type PetAnimal = "leopard" | "dodo" | "lemur" | "polarbear" | "tortoise" | "devil";

/** How big a friend is drawn: it grows as the learner finishes steps. */
export type PetStage = "baby" | "young" | "grown";

/** How a friend stands with the learner (`pets::FriendState`). */
export type FriendState = "with" | "met" | "open" | "locked";

/** A streak goal in force (`streak_goals::Goal`): the days in a row it aims
 * at, and whether the run has reached them. */
export interface StreakGoal {
  days: number;
  reached: boolean;
}

/** Where the learner stands with the goal of the run they are on
 * (`streak_goals::GoalStanding`): the goal that runs or was reached, the
 * goals they can choose, nearest first, and whether to ask them now. */
export interface StreakGoalStanding {
  goal?: StreakGoal;
  choices?: number[];
  ask?: boolean;
}

/** The learner's pet as Home shows it (`pets::HomePet`). */
export interface HomePet {
  animal: PetAnimal;
  stage: PetStage;
  /** What it wears, slot to the thing's id. */
  wears: Record<string, string>;
  /** The step the learner is on, by its title, when finishing it makes the
   * pet bigger. */
  grows_on?: string;
  /** How many more steps until it grows bigger, the one the learner is on
   * counted; absent once it is grown. */
  grows_in?: number;
}

/** A friend on the pet's page (`pets::FriendView`). */
export interface FriendView {
  id: PetAnimal;
  name: string;
  kind: string;
  from: string;
  /** Where to meet it, when that is not its home: Tilly waits in New Zealand. */
  island?: string;
  state: FriendState;
  /** Its stage, once met. */
  stage?: PetStage;
  /** How many times it grew while away, when that made it bigger. */
  grew_away?: number;
}

/** A line of the pet's story, newest first (`pets::StoryEntry`). */
export type StoryEntry =
  | { kind: "next"; stage: PetStage; step: string }
  | { kind: "grew"; on: string; stage: PetStage; step: string }
  | { kind: "met"; on: string; stage: PetStage };

/** The learner's pet on its page (`pets::PetView`). */
export interface PetView {
  animal: PetAnimal;
  name: string;
  kind: string;
  from: string;
  stage: PetStage;
  wears: Record<string, string>;
  story: StoryEntry[];
}

/** A friend come back to that grew bigger while it was away (`pets::PetAway`). */
export interface PetAway {
  animal: PetAnimal;
  stage: PetStage;
  was: PetStage;
  times: number;
}

/** A friend waiting on an island just reached (`pets::FriendWaiting`). */
export interface FriendWaiting {
  id: PetAnimal;
  name: string;
  kind: string;
  from: string;
  /** The route's island it is met on, when its home is not one of them. */
  island?: string;
}

/** What a talk earned shells for, by the reason it was kept under. */
export type ShellReason = "day" | "stop" | "island" | "level" | "milestone" | "goal" | "quest" | "chest" | "placement";

/** One thing a talk earned shells for (`pets::ShellEarning`). */
export interface ShellEarning {
  for: ShellReason;
  shells: number;
  /** A streak milestone's days. */
  days?: number;
}

/** What a talk earned in shells, and what the learner had once it had,
 * without what waits in a chest still to open (`pets::ShellsEarned`). */
export interface ShellsEarned {
  earned: ShellEarning[];
  total: number;
}

/** A talk that made the pet bigger: a new stage (`pets::PetGrew`). */
export interface PetGrew {
  animal: PetAnimal;
  stage: PetStage;
  was: PetStage;
  /** The step it finished, by its title. */
  step: string;
}

/** A step that brought the pet nearer its next stage (`pets::PetNext`). */
export interface PetNext {
  animal: PetAnimal;
  steps: number;
}

/** What a talk's end says of its shells and the pet (`pets::TalkPet`). */
export interface TalkPet {
  shells?: ShellsEarned;
  pet_grew?: PetGrew;
  pet_next?: PetNext;
}

/** A thing in the closet as the learner has it (`pets::ThingState`). */
export type ThingState = "wearing" | "yours" | "open" | "locked";

/** A thing in the closet, as the pet's page lists it (`pets::ClosetThing`). */
export interface ClosetThing {
  id: string;
  name: string;
  slot: string;
  from: "island" | "streak" | "shop";
  state: ThingState;
  badge?: string;
  price?: number;
}

/** The pet's page (`pets::PetPage`), as Mobile's `/v1/pet` sends it. */
export interface PetPage {
  shells: number;
  animals: FriendView[];
  next_friend_in: number | null;
  pet: PetView | null;
  slots: string[];
  closet: ClosetThing[];
  /** On choosing a friend come back to that grew while away: how. */
  grew_away?: PetAway;
}

/** A learner's words, as My words and Profile's card show them (`vocab.rs`). */
export interface LearnerWords {
  /** Talks done, the placement aside. */
  talks: number;
  /** Shown once they have done three talks. */
  unlocked: boolean;
  /** Words said in two talks on two topics, and words said once so far. */
  yours: number;
  almost: number;
  /** The words they say most, the most said first, at most 40, each in the
   * form they say most. Profile's card shows the first three. */
  most_said: CloudWord[];
  /** How they speak; null until unlocked, and while they have said nothing.
   * Left out by an older backend. */
  voice?: LearnerVoice | null;
}

/** One of the words said most, and the talks it came up in. */
export interface CloudWord {
  word: string;
  talks: number;
}

/** Which kind of speaker a learner's talks show (`vocab::VoiceKind`). */
export type VoiceKind = "storyteller" | "explainer" | "collector" | "quick" | "steady";

/** When in the day, on the laptop's clock, a learner talks most. */
export type DayPart = "mornings" | "afternoons" | "evenings" | "nights";

/** How fast a learner talks. */
export type Pace = "calm" | "steady" | "quick";

/** My words' "How you speak" card (`vocab::Voice`). A fact that cannot be
 * told is null, and the card leaves it out. */
export interface LearnerVoice {
  kind: VoiceKind;
  active: DayPart | null;
  /** Their word said in the most talks, when said in two at least. */
  word: string | null;
  pace: Pace | null;
}

/** What a talk did to the learner's words, for the recap's "New words" tile. */
export interface TalkWords {
  /** Words this talk made theirs. */
  yours_now: string[];
  /** Words first said in this talk, the rarest first. */
  almost_now: string[];
}

/** The lesson Ella has ready, as Home's Today's talk and the mentor card
 * show it (Ella Mobile's `lessonView`). */
export interface MentorLesson {
  /** The skill it teaches, by the name the recap gives it: "Past time words". */
  title: string;
  /** What Ella can honestly say about it: what she noticed, what grew, or
   * just that two talks have been had. */
  detail: string;
  /** The talk "Start the lesson" opens it in: today's, as Home offers it. */
  topic: Topic;
  /** The learner went past it in a talk since it was ready: before any other
   * talk, Ella asks them to talk to her first. */
  overdue: boolean;
  /** Quick practice: the written step to do before it, with the island map
   * on, while it is still to do. Absent once done, and for a skill with none. */
  step?: LessonStep;
}

/** One question of Quick practice, as the backend sends it. */
export interface StepQuestion {
  /** What the card shows. A blank to fill is written `___`. */
  text: string;
  /** The three answers, in the order they are shown. */
  options: string[];
  /** The right one's place in `options`, from 0. */
  answer: number;
  /** Why the right one is right, in one short line, after "Yes!" or "Not yet.". */
  why: string;
}

/** Quick practice: the written step before Ella's lesson (Ella Mobile's
 * `WrittenStep`): five questions, each answered by picking one of three. */
export interface LessonStep {
  kind: "written";
  /** Its name: "Fill in the blanks". */
  title: string;
  /** The skill of the lesson it is before, by its progress key. */
  skill: string;
  /** What Ella asks with each question: "Tap what fits in the blank." */
  ask: string;
  questions: StepQuestion[];
}

/** What keeping a step's answers came to: done once every question has one. */
export interface KeptStep {
  done: boolean;
}

/**
 * Where the learner stands in the curriculum: six levels of five steps, as on
 * Ella Mobile. The window shows a level's name and its number on the ladder,
 * never its CEFR code, which stays in the backend.
 */
export interface Standing {
  /** 1 to `level_count`. */
  level_number: number;
  level_count: number;
  level_name: string;
  /** 1 to `step_count`. */
  step: number;
  step_count: number;
  step_title: string;
  /** How far through the level, 0-100: the steps behind and this step's share. */
  percent: number;
  /** False until a placement chat has read a level for them. A learner can
   * move on through talks without one; the level map offers it until then. */
  placed: boolean;
}

/** How far a talk moved the learner. */
export type Advance = "step" | "level";

/** One skill a talk counted: its short label and how many talks have shown it. */
export interface SkillGrowth {
  label: string;
  count: number;
}

/** The skill a talk aimed at: its short label, and the curriculum's "I can …". */
export interface SkillAim {
  label: string;
  text: string;
}

/** What a finished talk did for the learner. Worked out once by the backend
 * and kept on the talk, so asking again answers the same. */
export interface Assessment {
  session_id: string;
  /** `word` for Word of the day, which is never scored: it counts for the
   * streak alone. */
  kind: "placement" | "talk" | "word" | "news";
  /** Where the learner stands after this talk. */
  standing: Standing;
  /** A placement's closing line, for its result. */
  closing?: string | null;
  /** A step or level this talk finished. */
  advanced?: Advance | null;
  /** Skills the talk counted, its aim first, at most three. */
  skills: SkillGrowth[];
  /** The skill the talk aimed at, which the recap suggests trying next time
   * when it counted none. Absent from assessments kept before. */
  aim?: SkillAim | null;
  /** False when nothing judged the talk: nothing said, or no model to judge. */
  scored: boolean;
  /** Ella's notes for the recap; null for a placement, and for a talk too
   * short to say anything about (`SessionSummary.short`). */
  notes?: TalkNotes | null;
  /** On a level check that read a level: the cut-off it answered, where the
   * learner was before it, and where it put them. Absent for every other
   * talk. */
  recheck?: PlacementRecheck | null;
}

/** A level check's record, kept with its assessment. */
export interface PlacementRecheck {
  before: string;
  previous: { level: string; step: number };
  position: { level: string; step: number };
}

/** What the recap says about a talk. */
export interface TalkNotes {
  /** At most two short lines, read off what the learner said. */
  went_well: string[];
  /** One of the learner's own phrases and how to say it: the best of them. */
  fix?: Fix | null;
  /** Up to two more, when the cloud's model corrected the talk. */
  more_fixes?: Fix[];
  /** Whether a model looked for a mistake; without one, no fix does not mean
   * nothing to fix. */
  checked: boolean;
}

export interface Fix {
  /** Word for word what the learner said. */
  said: string;
  better: string;
}

export type LevelState = "done" | "current" | "next" | "locked";

export interface LevelSkill {
  label: string;
  /** "I can …", word for word from the curriculum. */
  text: string;
  passed: boolean;
  /** Where it stands, as a level's page words it. */
  standing: SkillStanding;
  /** How far towards passing, as a whole percent, for its bar: 100 once
   * passed, else 90 at most (`progress::towards_passing`). */
  towards_passing: number;
  /** The skill Ella is working on now: her lesson's once she has one ready,
   * else the one the next talk aims at. */
  ellas_focus: boolean;
  /** The titles of the talks it showed in, in the order they came:
   * "Booking a cab". */
  topics: string[];
}

/**
 * How far a skill has come, short of the numbers: passed (or in a step behind
 * the learner), shown in a talk but not yet enough, aimed at by a talk the
 * learner spoke in, or none of these. Mirrors `SkillStanding` in domain.rs.
 */
export type SkillStanding = "done" | "shown" | "practising" | "not_started";

export interface LevelStep {
  number: number;
  title: string;
  focus: string;
  skills: LevelSkill[];
}

/** One level of the ladder as it stands for the learner. */
export interface LevelView {
  number: number;
  name: string;
  /** The level's "I can …" headline. */
  goal: string;
  state: LevelState;
  percent: number;
  steps: LevelStep[];
}

export interface AudioPayload {
  mime_type: string;
  base64: string;
}

/** What the live chore progress bar draws. Only sent for ledger chores. */
export interface LedgerView {
  unit: string;
  current: number;
  target: number;
  opening: number;
  /** 0-1, from the chore's opening figure to its target. */
  progress: number;
  agreed: boolean;
  reached_target: boolean;
  regenerated: boolean;
}

/** How a chore character signed off. */
export type TurnSignal = "deal" | "walk";

/** When one word of a reply is spoken, relative to the start of its clip. */
export interface WordSpan {
  text: string;
  start_ms: number;
  end_ms: number;
}

/** How long one token Piper spoke lasted, relative to the start of its clip:
 * a sound, a stress mark, a word space, the blank after every token, or a
 * sentence's start (`^`) or end (`$`). From the same inference as the audio,
 * so Ella's mouth can follow what she really says. */
export interface PhonemeSpan {
  phoneme: string;
  start_ms: number;
  end_ms: number;
}

/** One sentence of a reply, synthesized and pushed while the rest of the turn
 * is still being written. Playback starts on the first of these. */
export interface SpeechSegment {
  session_id: string;
  turn: number;
  /** 0-based playback order. Segments must be played in this order. */
  index: number;
  text: string;
  audio: AudioPayload;
  /** Milliseconds from the start of the generation to this segment. */
  ready_ms: number;
  /** When each word of `text` is spoken, from the start of `audio`. */
  words: WordSpan[];
  /** Every token of `audio`, in order. Empty or missing when the voice cannot
   * time them, and then her mouth only opens while she talks. */
  phonemes?: PhonemeSpan[];
  /** The whole reply, on the first of its sentences sent once its text is
   * settled, and on no other: it is shown whole then. */
  reply?: string | null;
  /** True for a sentence said before the reply's text was settled (early
   * speech). The line shown is cleared, and the reply
   * appears once its text comes, whole, on a later sentence or with the turn. */
  text_follows?: boolean;
}

/** The result of speaking a line the app already had — Ella's opening. Carries
 * the same three things a turn does, so the screen highlights it and the replay
 * button can say it again, exactly as it does for a reply. */
export interface SpokenLine {
  audio?: AudioPayload | null;
  speech_words: WordSpan[];
  /** Every token of `audio`, for her mouth on a replay. */
  speech_phonemes?: PhonemeSpan[];
  streamed_segments: number;
}

export interface TurnResult {
  learner_message: Message;
  ella_message: Message;
  correction?: string | null;
  suggested_complete: boolean;
  /** Set once the conversation is over and the backend has already closed the
   * session. The shell shows the summary instead of asking for another turn. */
  session_summary?: SessionSummary | null;
  audio?: AudioPayload | null;
  timings?: TurnTimings | null;
  ledger?: LedgerView | null;
  signal?: TurnSignal | null;
  /** How many `SpeechSegment`s this turn already sent. Above zero, the reply
   * has been playing since before this result arrived, and `audio` is the same
   * recording kept for the replay button — playing it again repeats the turn. */
  streamed_segments: number;
  /** On a word talk, the card after this turn: the word revised next, and
   * the row of today's words as it now stands. Absent on any other talk. */
  word?: WordShown | null;
  /** On a Guess it talk, where its game stands after this turn. */
  guess?: GuessShown | null;
  /** On a Word chain talk, where its game stands after this turn. */
  chain?: ChainShown | null;
  /** When each word of the whole reply is spoken, from the start of `audio`. */
  speech_words: WordSpan[];
  /** Every token of the whole reply, from the start of `audio`. */
  speech_phonemes?: PhonemeSpan[];
}

export interface TurnTimings {
  interaction_id: string;
  kind: "voice" | "text";
  audio_input_ms?: number | null;
  audio_after_vad_ms?: number | null;
  vad_ms?: number | null;
  stt_ms?: number | null;
  stt_engine?: string | null;
  stt_backend?: string | null;
  stt_fallback_from?: string | null;
  stt_mel_ms?: number | null;
  stt_encode_ms?: number | null;
  stt_decode_ms?: number | null;
  llm_ttft_ms?: number | null;
  llm_completion_ms?: number | null;
  tts_first_audio_ms?: number | null;
  tts_completion_ms?: number | null;
  /** When Ella started to speak, from the start of the turn. */
  speech_ms?: number | null;
  total_ms: number;
}

export interface SessionSummary {
  session_id: string;
  topic_label: string;
  turns: number;
  headline: string;
  encouragement: string;
  /** Too little said for notes, known before the assessment is. */
  short: boolean;
  /** How a ledger chore ended; null for a free talk and a rubric chore. */
  chore?: ChoreRecap | null;
  /** What went well, read off the learner's words as the talk closed, so
   * the recap shows it before the model has read the talk. Empty for a talk
   * too short for notes, and for the placement chat. */
  went_well?: string[];
  /** On a Word of the day talk, its word, for the recap's card. */
  word?: WordShown | null;
  /** One of Ella's own talks, Word builder or News talk: never scored, so
   * the recap keeps no place for skills grown. */
  unscored?: boolean;
  /** On a word talk that revised earlier words, today's words by how they
   * went, for the recap's Today's words. */
  words_recap?: WordsRecap | null;
  /** The words this talk made the learner's, and those it first said, for
   * the recap's "New words" tile. Null before three talks, and when it made
   * nothing new. */
  new_words?: TalkWords | null;
  /** On a Guess it talk in which a game ended, its card (`guess::GuessCard`). */
  guess?: GuessCard | null;
  /** On a Word chain talk in which a game got a word or ended, its card
   * (`chain::ChainCard`). */
  chain?: ChainCard | null;
}

/** Word chain's recap card: the talk's best game, a win first, then the
 * most words of the learner's, in a line and in its words. */
export interface ChainCard {
  headline: string;
  won: boolean;
  links: ChainLink[];
  /** The games played in the talk, the one left part way included. */
  games: number;
}

/** A finished game of Guess it, kept for the recap (`guess::Played`). */
export interface GuessPlayed {
  game: GuessGame;
  result: GuessEnding;
  word: string | null;
  asked: number;
}

/** Guess it's recap card: the talk's last game in a line, and the
 * describing words the learner said aloud in it. */
export interface GuessCard {
  headline: string;
  games: GuessPlayed[];
  words: string[];
}

/** How a ledger chore ended, for the recap's role-play band. */
export interface ChoreRecap {
  chore_id: string;
  character_id: string;
  unit: string;
  /** Which way the learner pushed the figure: a price down, a refund up. */
  direction: "down" | "up";
  target: number;
  /** Where the figure stood when the talk ended. */
  figure: number;
  agreed: boolean;
  /** Agreed, at or past the target. */
  met: boolean;
  /** Finished talks that met this goal, this one included. */
  times_met: number;
  /** The character's last line. */
  last_line?: string | null;
}

export interface VoiceTurnInput {
  sessionId: string;
  samples: number[];
  sampleRate: number;
  browserTranscript?: string;
}

export interface VoiceStreamFinishInput {
  streamId: string;
  tailSamples: number[];
  sampleRate: number;
  browserTranscript?: string;
}

export interface EllaBridge {
  bootstrap(): Promise<AppSnapshot>;
  /** Home is shown: closes the learner's word and news talks left open on an
   * earlier day, and says how many it closed. */
  finishOwnTalksLeftOpen(): Promise<number>;
  /** Saves the open learner and signs them in. To save somebody new
   * alongside the learners already here, `newProfile` first. */
  saveLearner(name: string, age?: number | null): Promise<Learner>;
  /** Signs the saved learner back in, with their PIN if they have one.
   * Refused when nobody is saved yet, and for a wrong PIN. */
  logIn(pin?: string): Promise<Learner>;
  /** Signs out. Deletes nothing: logging back in finds every talk again. */
  logOut(): Promise<AppSnapshot>;
  /** The learner picker: opens learner `id` and signs them in to everything
   * they had, with their PIN if they have one. Refused for an id that is not
   * a learner on this laptop, and for a wrong PIN, which leaves the learner
   * open now as they were. */
  switchProfile(id: string, pin?: string): Promise<Learner>;
  /** Chooses the signed-in learner's 4-number PIN, or changes it: changing
   * needs `current`, the PIN it replaces. */
  setPin(pin: string, current?: string): Promise<Learner>;
  /** "Add a learner": signs out whoever is in and opens an empty learner,
   * for onboarding to save somebody new in. */
  newProfile(): Promise<AppSnapshot>;
  /** Stores the signed-in learner's avatar, by its `#RRGGBB` colour. */
  saveAvatarColor(color: string): Promise<Learner>;
  startSession(topicId: string): Promise<Session>;
  /** Ella's lesson, the one she has ready, in today's talk. With none ready
   * any more, today's talk as an ordinary talk. */
  startLesson(): Promise<Session>;
  /** Word of the day: a short talk on today's word, from Home's daily card.
   * Its last answer closes the session, as a conversation's last turn does. */
  startWord(): Promise<Session>;
  startNews(): Promise<Session>;
  startGuess(): Promise<Session>;
  /** Moves a Guess it talk on a button, from the step the window has. */
  guessNext(sessionId: string, after: number): Promise<GuessMoved>;
  /** Word chain, from its card on Home. */
  startChain(): Promise<Session>;
  /** Moves a Word chain talk with no word, from the step the window has:
   * the time ran out, or Try again or Play again. */
  chainNext(sessionId: string, after: number): Promise<ChainMoved>;
  /** The placement chat: a friendly first talk that ends once Ella has heard
   * enough to read a level, between five answers and twelve. Its last turn
   * closes the session, as a conversation's last turn does. */
  startPlacement(): Promise<Session>;
  /** What a finished talk did: a placement's level, or a talk's skills and any
   * step or level it finished. Slow the first time (the model reads the talk),
   * then kept. Rejects while the talk is still going, or when the model could
   * not be read — asking again later is safe. `onScored` hears a talk's
   * assessment as soon as the talk is scored and what it counted is kept,
   * before its fixes have been looked for; the whole of it follows. */
  assessSession(sessionId: string, onScored?: (scored: Assessment) => void): Promise<Assessment>;
  /** Every level, lowest first, as it stands for the learner. */
  levels(): Promise<LevelView[]>;
  /** The island a finished talk crossed, once its assessment is in; null when
   * it crossed none, and while the island map is switched off. Tauri bridge
   * only: the browser demo has no map. */
  islandCrossing?(sessionId: string): Promise<IslandCrossing | null>;
  /** The day's quests as a talk left them, for its recap; null for none. */
  talkQuests?(sessionId: string): Promise<QuestsAfterTalk | null>;
  /** What the talk earned in shells and how it grew the pet (`talk_pet`). */
  talkPet?(sessionId: string): Promise<TalkPet | null>;
  /** Opens the chest of `day`'s quests, once they are all done. */
  openQuestChest?(day: string): Promise<ChestOpened>;
  /** The pet's page: the learner's shells, friends, pet and closet. Tauri
   * bridge only, with the island map on. */
  petPage?(): Promise<PetPage>;
  /** Makes `animal` the friend with the learner, or with `meetOnly` meets it
   * without switching; answers with the page. */
  choosePet?(animal: PetAnimal, meetOnly?: boolean): Promise<PetPage>;
  /** Buys `item` in the shop, which the pet then wears; answers with the page. */
  buyForPet?(item: string): Promise<PetPage>;
  /** Puts `item`, a thing of the learner's, on their pet; or, with no item,
   * takes off what is in `slot`. Answers with the page. */
  wearOnPet?(item: string | null, slot?: string | null): Promise<PetPage>;
  /** Sets the learner's streak goal to `days`, 0 being "Not now"; answers
   * with where they stand after. */
  setStreakGoal?(days: number): Promise<StreakGoalStanding>;
  /** Start a talk partner's goal: a chore from the Rust catalog, played by its
   * character and scored by the backend. The session reads like any other. */
  startChore(choreId: string): Promise<Session>;
  /** Say Ella's opening aloud, streaming it like a reply. Tauri bridge only;
   * in the browser the opening falls back to system speech. */
  speakOpening?(sessionId: string): Promise<SpokenLine>;
  /** Said aloud when a voice turn came back with no words at all, so the
   * learner hears that Ella missed them instead of only reading it. Tauri
   * bridge only; in the browser this falls back to system speech. */
  speakRetryPrompt?(sessionId: string): Promise<SpokenLine>;
  /** One of the recap's fixes said aloud, the `index`-th of those kept on
   * the talk (the first by default). Tauri bridge only; in the browser it
   * falls back to system speech. */
  speakFix?(sessionId: string, index?: number): Promise<SpokenLine>;
  /** Today's word said by Ella, for the speaker on a word talk's card.
   * Tauri bridge only; in the browser it falls back to system speech. */
  speakWord?(sessionId: string): Promise<SpokenLine>;
  /** One of the game's starters, by its place among them, said by Ella. */
  speakGuessStarter?(sessionId: string, index: number): Promise<SpokenLine>;
  /** Quick practice: the learner's answers to the step before Ella's lesson
   * on `skill`, a character a question (the place picked, or `-`). Tauri
   * bridge only: the browser demo has no island map. */
  keepLessonStep?(skill: string, answers: string): Promise<KeptStep>;
  /** Quick practice: question `index` of the step for `skill` read out by
   * Ella with its right answer in it. Tauri bridge only. */
  speakLessonStep?(skill: string, index: number): Promise<SpokenLine>;
  /** Ella's introduction in onboarding: what she says on `page`. Tauri bridge only. */
  speakIntro?(page: number): Promise<SpokenLine>;
  /** Keeps an answer to a question of Ella's introduction, null for one
   * skipped; resolves with all the learner has answered. Tauri bridge only. */
  keepOnboardingAnswer?(field: IntroField, value: string | null): Promise<OnboardingAnswers>;
  getSession(sessionId: string): Promise<Session>;
  /** `button`: the turn is a button's (Guess it's Yes and No, or the thing
   * written), not the learner's own words, and its notes leave it out. */
  sendTextTurn(sessionId: string, text: string, button?: boolean): Promise<TurnResult>;
  sendVoiceTurn(input: VoiceTurnInput): Promise<TurnResult>;
  /** Sentence audio arriving mid-turn. Resolves to an unsubscribe function.
   * Only the Tauri bridge streams; in the browser a turn speaks when it ends. */
  onSpeechSegment?(handler: (segment: SpeechSegment) => void): Promise<() => void>;
  /** The window was closed and Ella went on running in the tray. Resolves to
   * an unsubscribe function. Only the Tauri bridge has a tray. */
  onWindowHidden?(handler: () => void): Promise<() => void>;
  /** The window was opened again from the tray. Tauri only. */
  onWindowShown?(handler: () => void): Promise<() => void>;
  /** This laptop's tray settings. Tauri only: a browser has no tray. */
  desktopSettings?(): Promise<DesktopSettings>;
  /** Keeps them, and answers with what is now in force. */
  saveDesktopSettings?(settings: DesktopSettings): Promise<DesktopSettings>;
  /** Whether this is the Microsoft Store build, which cannot start with the
   * laptop yet. Tauri only. */
  storeBuild?(): Promise<boolean>;
  /** Whether the Store build finds the GitHub copy of Ella installed beside
   * it, which shares its learners. False outside the Store build. Tauri only. */
  storeBesideGithub?(): Promise<boolean>;
  /** Live chunked STT while recording; only implemented by the Tauri bridge. */
  beginVoiceStream?(sessionId: string): Promise<string>;
  pushVoiceStream?(streamId: string, samples: number[], sampleRate: number): Promise<void>;
  cancelVoiceStream?(streamId: string): Promise<void>;
  finishVoiceStreamTurn?(input: VoiceStreamFinishInput): Promise<TurnResult>;
  completeSession(sessionId: string): Promise<SessionSummary>;
}

/* ------------------------------------------------------------------ *
 * Presentation layer
 *
 * The Ella Desktop design shows framing the Rust backend does not model
 * yet: badges, and a cast of talk partners. Everything below is derived from
 * `AppSnapshot` where the data exists (the streak and badges from the
 * learner's `progress`) and filled from the editorial tables in
 * `lib/presentation.ts` where it does not.
 * ------------------------------------------------------------------ */

/** A topic card's colour. */
export type Tone = "violet" | "pink" | "green" | "orange" | "ink" | "blue";

export type StreakDayState = "done" | "today" | "future";

export interface StreakDay {
  label: string;
  state: StreakDayState;
}

export interface Streak {
  days: number;
  week: StreakDay[];
}

/** Talks, the answers given in them and how long the spoken ones lasted,
 * over whatever window was asked for. */
export interface TalkTally {
  talks: number;
  answers: number;
  spokenMs: number;
}

/** The glyph a badge is drawn with, by the design's names for them. */
export type BadgeGlyph = "ella" | "mic" | "tag" | "house" | "flame" | "star";

/** What a badge's mic starts: its partner's scenes on Talk partners, the
 * placement chat, or a talk (today's when the topic is null). */
export type BadgeStart =
  | { kind: "partners" }
  | { kind: "placement" }
  | { kind: "topic"; topicId: string | null };

/** A count a badge waits on: a streak's days or a number of talks. */
export interface BadgeGoal {
  have: number;
  of: number;
  /** `%` for a level badge: how far through the level, out of 100. */
  unit: "days" | "talks" | "%";
}

/** A badge as it stands for the learner. */
export interface LearnerBadge {
  id: string;
  name: string;
  /** The ladder level it is listed at, 1 to 6; null for the anytime badges. */
  level: number | null;
  /** `#RRGGBB`: its disc once earned, its ring and glyph until then. */
  color: string;
  glyph: BadgeGlyph;
  /** What earns it, as its sheet says. */
  how: string;
  /** Where it is earned, on its row: "Bippo · Talk a stall price down". */
  where: string;
  /** And on its sheet, as a title and a line: "Bippo", "Talk a stall price
   * down". */
  place: string;
  line: string;
  /** The talk partner whose scene earns it, drawn on its sheet. */
  partner: CastId | null;
  minutes: number | null;
  start: BadgeStart;
  earned: boolean;
  /** `YYYY-MM-DD` it was first earned; null until it is, and for a level
   * passed before levels kept the day. */
  earnedOn: string | null;
  /** Not open yet: a level badge above the learner's level. */
  locked: boolean;
  /** Finished talks of its scene, goal met or not. */
  tries: number;
  goal: BadgeGoal | null;
}

export type CastId = "stall-owner" | "landlord" | "doctor" | "debater";

/** What pressing a goal starts: a scored chore, a free topic, or nothing yet. */
export type CastGoalStart =
  | { kind: "chore"; choreId: string }
  | { kind: "topic"; topicId: string }
  | { kind: "soon" };

export interface CastGoal {
  id: string;
  title: string;
  /** Shown to the learner: what counts as walking away happy. */
  goal: string;
  /** The mono label's first half, e.g. `NEGOTIATION`. */
  track: string;
  minutes: number;
  /** Mirrors the chore's `min_age`; younger learners are not offered it. */
  minAge: number;
  start: CastGoalStart;
}

export interface CastMember {
  id: CastId;
  name: string;
  blurb: string;
  goals: CastGoal[];
}


/** A question of Ella's introduction, by the name Mobile's server gives it. */
export type IntroField = "mother_tongue" | "practice_time" | "daily_minutes";

/** What a learner answered in Ella's introduction, each one of its choices;
 * left out when not answered, or skipped. */
export interface OnboardingAnswers {
  mother_tongue?: string;
  practice_time?: string;
  daily_minutes?: number;
}
