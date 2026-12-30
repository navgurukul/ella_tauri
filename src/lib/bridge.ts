import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  atMost,
  levelCeiling,
  levelIndex,
  levelName,
  levelsAt,
  START,
  standingAt,
  stepCount,
  type Position,
} from "./curriculum";
import { dayKey } from "./days";
import { tooShort, wentWell } from "./notes";
import { catalogueTopic, dayNumber, offeredTopics, openingFor, RECENT_TOPICS } from "./topics";
import type {
  AppSnapshot,
  IntroField,
  OnboardingAnswers,
  ProfileEntry,
  Assessment,
  DayActivity,
  DesktopSettings,
  EllaBridge,
  PetAnimal,
  PetPage,
  StreakGoalStanding,
  Learner,
  LearnerProgress,
  IslandCrossing,
  QuestsAfterTalk,
  TalkPet,
  ChestOpened,
  LevelView,
  Message,
  ChainMoved,
  GuessMoved,
  KeptStep,
  Session,
  SessionSummary,
  SpeechSegment,
  SpokenLine,
  TurnResult,
  VoiceStreamFinishInput,
  VoiceTurnInput,
} from "../types";

/** Mirrors `PLACEMENT_MIN_TURNS` in `progress.rs`: without a model the
 * placement chat runs to the shortest length allowed. */
const PLACEMENT_MIN_TURNS = 5;

/** Mirrors `scripted_placement_question` and `PLACEMENT_WRAP` in engines.rs. */
const PLACEMENT_QUESTIONS = [
  "That sounds nice. Who do you usually spend your day with?",
  "Lovely. What did you do last weekend?",
  "That sounds fun. What is your favourite food, and why do you like it?",
  "Good reason! If you could visit any place, where would you go?",
  "Wonderful. What would you like to do there first?",
];
const PLACEMENT_WRAP = "Thank you, I really enjoyed hearing about that!";

/**
 * Mirrors `chores()` and `chore_opening_for` in the Rust domain, as far as the
 * preview needs them: the preview has no characters to play, so a chore here is
 * its title and the authored line it opens on.
 */
const chores: Array<{ id: string; title: string; opening: string }> = [
  {
    id: "market-cloth-price",
    title: "Talk a stall price down",
    opening: "Come, come, look at these shirts. Best cloth in this market. Which one has caught your eye?",
  },
  {
    id: "deposit-refund",
    title: "Get a deposit refunded",
    opening: "Oh, it is you. I am rather busy this morning. What did you want to talk about?",
  },
  {
    id: "sell-me-a-pen",
    title: "Sell me a pen",
    opening: "Right, you have thirty seconds and one pen. Go on then, what have you got for me?",
  },
];

/**
 * The topics the learner has talked about lately, each once, newest first:
 * what Home moves back. Mirrors `Database::recent_topics`, sessions being
 * stored in the order they started.
 */
function recentTopics(sessions: StoredSession[]): string[] {
  const recent: string[] = [];
  for (const session of [...sessions].reverse()) {
    const spoke = session.messages.some((message) => message.speaker === "learner");
    if (!spoke || session.topic_id === "placement" || recent.includes(session.topic_id)) continue;
    recent.push(session.topic_id);
    if (recent.length === RECENT_TOPICS) break;
  }
  return recent;
}

/** The learner as the preview keeps them: what the app sees, plus the
 * `signed_out` flag the backend keeps on the same row. A preview from before
 * log out kept anything has no flag, which reads as signed in, just as the
 * backend's column defaults to 0. */
interface StoredLearner extends Omit<Learner, "has_pin"> {
  signed_out?: boolean;
  /** Their PIN, through `previewPinHash`. */
  pin_hash?: string | null;
  /** Where they are, as the backend's `level_code` and `step`; absent until
   * something has put them anywhere. */
  level_code?: string | null;
  step?: number | null;
  /** Whether a placement chat has read a level for them. */
  placed?: boolean;
}

/** A session as the preview keeps it: what the app sees, plus the kind and
 * assessment the backend keeps on the same row. */
interface StoredSession extends Session {
  kind?: "placement" | null;
  assessment?: Assessment | null;
}

/**
 * Mirrors the backend's tables: the one learner this laptop keeps, once
 * someone has been saved, and every session. Signing out only sets the flag.
 * v0.1.6's preview stored the same two fields (and a count of finished talks,
 * which is now summed from the sessions instead), so it is read as it is.
 */
interface BrowserState {
  learner?: StoredLearner;
  sessions: StoredSession[];
}

/** Where the learner is; `null` until something has put them anywhere. The
 * step is kept inside the level, as the backend keeps it. */
function positionOf(learner: StoredLearner): Position | null {
  if (!learner.level_code || levelIndex(learner.level_code) < 0) return null;
  const steps = stepCount(learner.level_code);
  return { level: learner.level_code, step: Math.min(Math.max(learner.step ?? 1, 1), steps) };
}

/** The session without what only the preview's storage keeps. */
function publicSession({ kind: _kind, assessment: _assessment, ...session }: StoredSession): Session {
  return structuredClone(session);
}

/**
 * What a development preview stored while it kept several learners on one
 * laptop, each session stamped with its owner and a pointer to whoever was
 * signed in. It was never released; it is read once and converted back.
 */
interface MultiLearnerState {
  learners: Array<Learner & { id: number; last_active_at: string }>;
  signed_in: number | null;
  sessions: Array<Session & { learner_id?: number | null }>;
}

type StoredState = Partial<BrowserState> & Partial<MultiLearnerState> & { conversations?: number };

export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

const storageKey = "ella-desktop-state";
/** Which learner is open, and the ids of every learner but the first, whose
 * state stays under `storageKey` as it always was. Each learner added since
 * has a state of their own under `storageKey:<id>`, as each has a database
 * file of their own in the app. */
const activeProfileKey = "ella-desktop-profile";
const profileListKey = "ella-desktop-profiles";
const MAIN_PROFILE = "main";

function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

class TauriBridge implements EllaBridge {
  bootstrap = () => invoke<AppSnapshot>("bootstrap");
  finishOwnTalksLeftOpen = () => invoke<number>("finish_own_talks_left_open");
  saveLearner = (name: string, age?: number | null) =>
    invoke<Learner>("save_learner", { name, age: age ?? null });
  startSession = (topicId: string) => invoke<Session>("start_session", { topicId });
  startLesson = () => invoke<Session>("start_lesson");
  startWord = () => invoke<Session>("start_word");
  startNews = () => invoke<Session>("start_news");
  startGuess = () => invoke<Session>("start_guess");
  guessNext = (sessionId: string, after: number) => invoke<GuessMoved>("guess_next", { sessionId, after });
  startChain = () => invoke<Session>("start_chain");
  chainNext = (sessionId: string, after: number) => invoke<ChainMoved>("chain_next", { sessionId, after });
  startPlacement = () => invoke<Session>("start_placement");
  /** The scores come back early on a channel of this call's own. */
  assessSession = (sessionId: string, onScored?: (scored: Assessment) => void) =>
    invoke<Assessment>("assess_session", {
      sessionId,
      scored: new Channel<Assessment>((scored) => onScored?.(scored)),
    });
  levels = () => invoke<LevelView[]>("levels");
  islandCrossing = (sessionId: string) => invoke<IslandCrossing | null>("island_crossing", { sessionId });
  talkQuests = (sessionId: string) => invoke<QuestsAfterTalk | null>("talk_quests", { sessionId });
  talkPet = (sessionId: string) => invoke<TalkPet | null>("talk_pet", { sessionId });
  openQuestChest = (day: string) => invoke<ChestOpened>("open_quest_chest", { day });
  petPage = () => invoke<PetPage>("pet_page");
  choosePet = (animal: PetAnimal, meetOnly = false) => invoke<PetPage>("choose_pet", { animal, meetOnly });
  buyForPet = (item: string) => invoke<PetPage>("buy_for_pet", { item });
  wearOnPet = (item: string | null, slot: string | null = null) => invoke<PetPage>("wear_on_pet", { item, slot });
  setStreakGoal = (days: number) => invoke<StreakGoalStanding>("set_streak_goal", { days });
  startChore = (choreId: string) => invoke<Session>("start_chore", { choreId });
  getSession = (sessionId: string) => invoke<Session>("get_session", { sessionId });
  speakOpening = (sessionId: string) => invoke<SpokenLine>("speak_opening", { sessionId });
  speakRetryPrompt = (sessionId: string) =>
    invoke<SpokenLine>("speak_retry_prompt", { sessionId });
  speakFix = (sessionId: string, index = 0) => invoke<SpokenLine>("speak_fix", { sessionId, index });
  speakWord = (sessionId: string) => invoke<SpokenLine>("speak_word", { sessionId });
  speakGuessStarter = (sessionId: string, index: number) =>
    invoke<SpokenLine>("speak_guess_starter", { sessionId, index });
  keepLessonStep = (skill: string, answers: string) => invoke<KeptStep>("keep_lesson_step", { skill, answers });
  speakLessonStep = (skill: string, index: number) =>
    invoke<SpokenLine>("speak_lesson_step", { skill, index });
  speakIntro = (page: number) => invoke<SpokenLine>("speak_intro", { page });
  keepOnboardingAnswer = (field: IntroField, value: string | null) =>
    invoke<OnboardingAnswers>("keep_onboarding_answer", { field, value });
  sendTextTurn = (sessionId: string, text: string, button = false) =>
    invoke<TurnResult>("send_text_turn", { sessionId, text, button });
  sendVoiceTurn = ({ sessionId, samples, sampleRate, browserTranscript }: VoiceTurnInput) =>
    invoke<TurnResult>("send_voice_turn", {
      sessionId,
      samples,
      sampleRate,
      browserTranscript,
    });
  /** Matches SPEECH_STREAM_EVENT in src-tauri/src/lib.rs. */
  onSpeechSegment = async (handler: (segment: SpeechSegment) => void) => {
    const stop = await listen<SpeechSegment>("ella://speech-segment", (event) =>
      handler(event.payload),
    );
    return stop;
  };
  /** Matches WINDOW_HIDDEN_EVENT in src-tauri/src/tray.rs. */
  onWindowHidden = async (handler: () => void) => listen("ella://window-hidden", () => handler());
  /** Matches WINDOW_SHOWN_EVENT in src-tauri/src/tray.rs. */
  onWindowShown = async (handler: () => void) => listen("ella://window-shown", () => handler());
  desktopSettings = () => invoke<DesktopSettings>("desktop_settings");
  saveDesktopSettings = (chosen: DesktopSettings) =>
    invoke<DesktopSettings>("save_desktop_settings", { chosen });
  storeBuild = () => invoke<boolean>("store_build");
  storeBesideGithub = () => invoke<boolean>("store_beside_github");
  beginVoiceStream = (sessionId: string) => invoke<string>("begin_voice_stream", { sessionId });
  pushVoiceStream = (streamId: string, samples: number[], sampleRate: number) =>
    invoke<void>("push_voice_stream", { streamId, samples, sampleRate });
  cancelVoiceStream = (streamId: string) => invoke<void>("cancel_voice_stream", { streamId });
  finishVoiceStreamTurn = ({ streamId, tailSamples, sampleRate, browserTranscript }: VoiceStreamFinishInput) =>
    invoke<TurnResult>("finish_voice_stream_turn", {
      streamId,
      tailSamples,
      sampleRate,
      browserTranscript,
    });
  completeSession = (sessionId: string) =>
    invoke<SessionSummary>("complete_session", { sessionId });
  logIn = (pin?: string) => invoke<Learner>("log_in", { pin: pin ?? null });
  setPin = (pin: string, current?: string) => invoke<Learner>("set_pin", { pin, current: current ?? null });
  logOut = () => invoke<AppSnapshot>("log_out");
  switchProfile = (id: string, pin?: string) => invoke<Learner>("switch_profile", { id, pin: pin ?? null });
  newProfile = () => invoke<AppSnapshot>("new_profile");
  saveAvatarColor = (color: string) => invoke<Learner>("save_avatar_color", { color });
}

/** The backend's name checks for `save_learner`. */
function cleanName(name: string): string {
  const clean = name.trim();
  const letters = [...clean].length;
  if (letters < 2) throw new Error("Please enter at least two letters.");
  if (letters > 40) throw new Error("Please use a name shorter than 40 letters.");
  return clean;
}

const AVATAR_COLOR = /^#[0-9A-Fa-f]{6}$/;

/**
 * A PIN as the preview keeps it. The backend salts and hashes it properly
 * (`pin.rs`); the preview only keeps it from sitting in storage as typed. A
 * test can seed a learner who has a PIN with it.
 */
export function previewPinHash(pin: string): string {
  let hash = 0x811c9dc5;
  for (const char of `ella-pin:${pin}`) {
    hash ^= char.charCodeAt(0);
    hash = Math.imul(hash, 0x01000193) >>> 0;
  }
  return `preview$${hash.toString(16).padStart(8, "0")}`;
}

/** The backend's PIN checks, without its wait after five wrong ones. */
function checkPin(stored: string | null | undefined, pin: string | undefined) {
  if (!stored) return;
  if (!pin) throw new Error("Type your PIN.");
  if (previewPinHash(pin) !== stored) throw new Error("That PIN is not right. Try again.");
}

/** No talks, no days: what a signed-out snapshot and a brand-new learner show. */
function emptyProgress(): LearnerProgress {
  return {
    days: [],
    talks_finished: 0,
    answers: 0,
    finished_topics: [],
    chores_met: [],
    talks: [],
    spoken_ms: 0,
    spoken_answers: 0,
    xp: { total: 0, today: 0, ms_per_xp: 10_000 },
  };
}

/**
 * The same sums the backend's progress query makes. An answer is a learner
 * message; a talk day is a local day with at least one; each talk is counted
 * on the day of its first answer; a finished talk is one ended with at least
 * one answer, so a talk where nothing was said counts for nothing at all.
 */
function progressOf(sessions: Session[]): LearnerProgress {
  const days = new Map<string, DayActivity>();
  const on = (key: string) => {
    const known = days.get(key);
    if (known) return known;
    const fresh = { day: key, talks: 0, answers: 0, spoken_ms: 0 };
    days.set(key, fresh);
    return fresh;
  };
  let answers = 0;
  const finished: Array<{ topic_id: string; ended: Date }> = [];

  for (const session of sessions) {
    const given = session.messages
      .filter((message) => message.speaker === "learner")
      .map((message) => new Date(message.created_at));
    if (given.length === 0) continue;
    answers += given.length;
    for (const at of given) on(dayKey(at)).answers += 1;
    const first = given.reduce((earliest, at) => (at < earliest ? at : earliest));
    on(dayKey(first)).talks += 1;
    if (session.status === "complete") {
      const last = session.messages[session.messages.length - 1]?.created_at;
      finished.push({ topic_id: session.topic_id, ended: new Date(session.completed_at ?? last) });
    }
  }
  // Stored in the order they started; listed in the order they ended.
  const ended = finished.map((talk, index) => ({ ...talk, index }));
  ended.sort((left, right) => left.ended.getTime() - right.ended.getTime() || left.index - right.index);

  return {
    // `YYYY-MM-DD` sorts as text in date order.
    days: [...days.values()].sort((left, right) => right.day.localeCompare(left.day)),
    talks_finished: finished.length,
    answers,
    finished_topics: [...new Set(finished.map((talk) => talk.topic_id))].sort(),
    // The preview plays no ledger, so no goal is ever met in it.
    chores_met: [],
    talks: ended.map((talk) => ({ topic_id: talk.topic_id, day: dayKey(talk.ended), goal_met: false })),
    // Nor does it hear anyone: its answers are typed, and earn no XP.
    spoken_ms: 0,
    spoken_answers: 0,
    xp: { total: 0, today: 0, ms_per_xp: 10_000 },
  };
}

/** The stored learner without the flag, and with the fields a preview from
 * before they existed left out filled in as the backend fills them. */
function publicLearner({
  signed_out: _,
  level_code: _code,
  step: _step,
  placed: _placed,
  pin_hash: pinHash,
  ...learner
}: StoredLearner): Learner {
  return {
    ...structuredClone(learner),
    age: learner.age ?? null,
    avatar_color: learner.avatar_color ?? null,
    has_pin: Boolean(pinHash),
  };
}

/** Most recently active first; the newer learner first when two tie. */
function byRecentActivity(
  left: MultiLearnerState["learners"][number],
  right: MultiLearnerState["learners"][number],
): number {
  return Date.parse(right.last_active_at) - Date.parse(left.last_active_at) || right.id - left.id;
}

/**
 * The several-learner preview goes back to one learner the way the backend's
 * conversion does it: whoever was signed in stays, signed in, or else whoever
 * was about most recently, signed out. Every session is kept, whoever it was
 * stamped with, so no talk is lost.
 */
function fromMultiLearner(multi: MultiLearnerState): BrowserState {
  const pointed = multi.learners.find((learner) => learner.id === multi.signed_in);
  const kept = pointed ?? multi.learners.slice().sort(byRecentActivity)[0];
  return {
    learner: kept && {
      name: kept.name,
      age: kept.age ?? null,
      level_name: kept.level_name,
      created_at: kept.created_at,
      avatar_color: kept.avatar_color ?? null,
      signed_out: !pointed,
    },
    sessions: (multi.sessions ?? []).map(({ learner_id: _, ...session }) => session),
  };
}

export function createBrowserBridge(storage: StorageLike = window.localStorage): EllaBridge {
  const keyOf = (id: string) => (id === MAIN_PROFILE ? storageKey : `${storageKey}:${id}`);
  const profileIds = (): string[] => {
    const raw = storage.getItem(profileListKey);
    return [MAIN_PROFILE, ...(raw ? (JSON.parse(raw) as string[]) : [])];
  };
  const activeProfile = () => {
    const id = storage.getItem(activeProfileKey);
    return id && profileIds().includes(id) ? id : MAIN_PROFILE;
  };

  const writeAt = (id: string, state: BrowserState) => storage.setItem(keyOf(id), JSON.stringify(state));
  const write = (state: BrowserState) => writeAt(activeProfile(), state);

  const readAt = (id: string): BrowserState => {
    const raw = storage.getItem(keyOf(id));
    if (!raw) return { sessions: [] };
    const saved = JSON.parse(raw) as StoredState;
    if (Array.isArray(saved.learners)) {
      // Left by the several-learner development preview. Written straight
      // back, so it is converted once and never again.
      const single = fromMultiLearner(saved as MultiLearnerState);
      writeAt(id, single);
      return single;
    }
    return { learner: saved.learner, sessions: saved.sessions ?? [] };
  };
  const read = () => readAt(activeProfile());

  /** Every learner saved here, oldest first, as `AppService::profiles`. */
  const profiles = (): ProfileEntry[] => {
    const active = activeProfile();
    return profileIds()
      .flatMap((id) => {
        const learner = readAt(id).learner;
        return learner ? [{ id, learner }] : [];
      })
      .sort((a, b) => a.learner.created_at.localeCompare(b.learner.created_at))
      .map(({ id, learner }) => ({
        id,
        name: learner.name,
        avatar_color: learner.avatar_color ?? null,
        has_pin: Boolean(learner.pin_hash),
        active: id === active,
      }));
  };

  /** The learner, unless they have logged out. */
  const signedIn = (state: BrowserState) => (state.learner?.signed_out ? undefined : state.learner);

  /** Same refusal as `start_session` and `start_chore`: a conversation needs
   * someone to belong to. */
  const talker = (state: BrowserState) => {
    const learner = signedIn(state);
    if (!learner) throw new Error("Tell Ella your name before starting a conversation.");
    return learner;
  };

  /** Home's topics, as `AppService::offering` works them out. */
  const offering = (state: BrowserState, learner: StoredLearner | undefined) => {
    const today = dayNumber(new Date());
    if (!learner) return { topics: offeredTopics(START.level, [], today), tomorrow_topic: null };
    const level = (positionOf(learner) ?? START).level;
    const recent = recentTopics(state.sessions);
    return {
      topics: offeredTopics(level, recent, today, learner.age),
      tomorrow_topic: offeredTopics(level, recent, today + 1, learner.age)[0] ?? null,
    };
  };

  const snapshot = (state: BrowserState): AppSnapshot => {
    const learner = signedIn(state);
    return {
      learner: learner ? publicLearner(learner) : null,
      // Signed in or not, so the welcome-back step can greet them by name.
      saved_learner: state.learner
        ? { name: state.learner.name, avatar_color: state.learner.avatar_color ?? null }
        : null,
      ...offering(state, learner),
      // Signed out, the talks stay saved but none of them are on show.
      // Sessions are stored in the order they started.
      recent_sessions: learner
        ? state.sessions
            .slice()
            .reverse()
            .slice(0, 5)
            .map((session) => ({
              id: session.id,
              topic_id: session.topic_id,
              topic_label: session.topic_label,
              status: session.status,
              started_at: session.started_at,
              message_count: session.messages.length,
            }))
        : [],
      progress: learner ? progressOf(state.sessions) : emptyProgress(),
      standing: learner ? standingAt(positionOf(learner) ?? START, Boolean(learner.placed)) : null,
      profiles: profiles(),
      // The preview scores no talk, so none is ever counted towards a lesson
      // and no skill is ever stuck: as the backend's demo mode, Ella never
      // has one ready.
      lesson: null,
      // ...and with nothing counted, there is no lesson to count down to.
      talks_to_lesson: null,
      // Word of the day's words and its talk are the backend's alone
      // (`words.rs`), so the preview offers none.
      word: null,
      // Nor has it the day's news, which the proxy tells the app alone.
      news: null,
      // Nor does it hear anyone, so no word is ever said aloud in it.
      words: null,
      // With no model to read a level, the backend never asks for the level
      // check (`placement_recheck`), and nor does the preview.
      placement_recheck_due: false,
      engine_status: {
        mode: "demo",
        label: "Browser demo",
        ready: true,
        components: [
          { name: "Conversation", ready: true, detail: "Deterministic local tutor" },
          { name: "Voice", ready: true, detail: "System speech when available" },
          { name: "Storage", ready: true, detail: "Browser-local preview data" },
        ],
      },
    };
  };

  /** A new conversation that has only Ella's (or her stand-in's) opening line. */
  const openSession = (
    state: BrowserState,
    topicId: string,
    label: string,
    opening: string,
    kind: StoredSession["kind"] = null,
  ) => {
    const session: StoredSession = {
      kind,
      id: crypto.randomUUID(),
      topic_id: topicId,
      topic_label: label,
      status: "active",
      started_at: new Date().toISOString(),
      messages: [
        {
          id: crypto.randomUUID(),
          speaker: "ella",
          content: opening,
          turn: 0,
          created_at: new Date().toISOString(),
        },
      ],
    };
    state.sessions.push(session);
    write(state);
    return publicSession(session);
  };

  const getSessionOrThrow = (state: BrowserState, sessionId: string) => {
    const session = state.sessions.find((candidate) => candidate.id === sessionId);
    if (!session) throw new Error("That conversation could not be found.");
    return session;
  };

  /** Closes a session and builds its summary. Shared so a conversation that
   * ends on its own last turn and one the learner ends by hand produce the
   * same thing, and worded as `complete_session` words it. */
  const closeSession = (state: BrowserState, sessionId: string): SessionSummary => {
    const session = getSessionOrThrow(state, sessionId);
    session.status = "complete";
    session.completed_at = new Date().toISOString();
    const answers = answersIn(session);
    const turns = answers.length;
    const conversations = progressOf(state.sessions).talks_finished;
    const short = tooShort(answers);
    return {
      session_id: session.id,
      topic_label: session.topic_label,
      turns,
      short,
      chore: null,
      // As the backend: ready as the talk closes, and none for a placement.
      went_well: short || session.kind === "placement" ? [] : wentWell(answers),
      headline: turns >= 3 ? "You kept that conversation going" : "Every answer counts",
      // A talk with nothing said in it is not counted, so it is not thanked
      // for as though it were.
      encouragement:
        turns === 0
          ? "Say a few words next time and it counts. Come back and talk to Ella again."
          : `That is ${conversations} conversation${conversations === 1 ? "" : "s"} finished. Come back and talk to Ella again.`,
    };
  };

  const send = async (sessionId: string, text: string): Promise<TurnResult> => {
    const clean = text.trim();
    if (!clean) throw new Error("Say or type something first.");
    const state = read();
    const session = getSessionOrThrow(state, sessionId);
    if (session.status !== "active") throw new Error("This conversation has already ended.");
    const turn = session.messages.filter((message) => message.speaker === "learner").length + 1;
    const now = new Date().toISOString();
    const learnerMessage: Message = {
      id: crypto.randomUUID(),
      speaker: "learner",
      content: clean,
      turn,
      created_at: now,
    };
    // The placement chat asks its own questions and, with no model to say it
    // has heard enough, ends at the shortest length allowed, as the backend's
    // demo mode does.
    const placement = session.kind === "placement";
    const lastPlacementTurn = placement && turn >= PLACEMENT_MIN_TURNS;
    const ellaMessage: Message = {
      id: crypto.randomUUID(),
      speaker: "ella",
      content: placement
        ? lastPlacementTurn
          ? PLACEMENT_WRAP
          : PLACEMENT_QUESTIONS[(turn - 1) % PLACEMENT_QUESTIONS.length]
        : demoReply(session.topic_id, clean, turn),
      turn,
      created_at: new Date().toISOString(),
    };
    session.messages.push(learnerMessage, ellaMessage);

    // Mirrors FREE_TOPIC_TURNS in engines.rs: the sixth turn is the last one,
    // and the session closes itself rather than saying goodbye again.
    const over = placement ? lastPlacementTurn : turn >= 6;
    const sessionSummary = over ? closeSession(state, session.id) : null;
    write(state);
    return {
      learner_message: learnerMessage,
      ella_message: ellaMessage,
      correction: gentleCorrection(clean),
      suggested_complete: placement ? lastPlacementTurn : turn >= 3,
      session_summary: sessionSummary,
      // The browser bridge has no Piper, so nothing streams ahead of the turn
      // and there are no timings to highlight against.
      streamed_segments: 0,
      speech_words: [],
    };
  };

  return {
    async bootstrap() {
      return snapshot(read());
    },
    /** The preview has no word or news talk to leave open. */
    async finishOwnTalksLeftOpen() {
      return 0;
    },
    async saveLearner(name, age) {
      const clean = cleanName(name);
      if (age != null && (age < 3 || age > 120)) {
        throw new Error("Please enter an age between 3 and 120.");
      }
      const state = read();
      const kept = state.learner;
      if (kept?.signed_out && kept.pin_hash) throw new Error("Log in with your PIN first.");
      const position = kept ? positionOf(kept) : null;
      state.learner = {
        name: clean,
        // Onboarding can be re-run without the age step; keep what we know.
        age: age ?? kept?.age ?? null,
        level_name: levelName((position ?? START).level),
        created_at: kept?.created_at ?? new Date().toISOString(),
        avatar_color: kept?.avatar_color ?? null,
        pin_hash: kept?.pin_hash ?? null,
        // Saving signs in. After a log out, "Let's start" is the same learner
        // onboarding again, so every talk stays theirs; unless they have a
        // PIN, which is all that signs them in.
        signed_out: false,
        level_code: position?.level ?? null,
        step: position?.step ?? null,
        placed: kept?.placed ?? false,
      };
      write(state);
      return publicLearner(state.learner);
    },
    async logIn(pin) {
      const state = read();
      if (!state.learner) throw new Error("Tell Ella your name first.");
      checkPin(state.learner.pin_hash, pin);
      state.learner.signed_out = false;
      write(state);
      return publicLearner(state.learner);
    },
    async setPin(pin, current) {
      const state = read();
      const learner = signedIn(state);
      if (!learner) throw new Error("Log in first.");
      if (!/^[0-9]{4}$/.test(pin)) throw new Error("A PIN is 4 numbers.");
      checkPin(learner.pin_hash, current);
      learner.pin_hash = previewPinHash(pin);
      write(state);
      return publicLearner(learner);
    },
    async logOut() {
      const state = read();
      // Nothing else changes: logging back in finds every talk where it was.
      if (state.learner) state.learner.signed_out = true;
      write(state);
      return snapshot(state);
    },
    async switchProfile(id, pin) {
      const chosen = profileIds().includes(id) ? readAt(id).learner : undefined;
      if (!chosen) throw new Error("That learner is not on this laptop.");
      if (id === activeProfile()) return this.logIn(pin);
      // Checked before their state is opened, so a wrong PIN changes nothing.
      checkPin(chosen.pin_hash, pin);
      const left = read();
      if (left.learner) {
        left.learner.signed_out = true;
        write(left);
      }
      storage.setItem(activeProfileKey, id);
      return this.logIn(pin);
    },
    async newProfile() {
      const state = read();
      if (state.learner) {
        state.learner.signed_out = true;
        write(state);
      } else {
        // The learner open now has nobody in it: it is the empty one.
        return snapshot(state);
      }
      const ids = profileIds();
      let id = ids.find((candidate) => candidate !== MAIN_PROFILE && !readAt(candidate).learner);
      if (!id) {
        id = `learner-${Math.random().toString(36).slice(2, 10)}`;
        storage.setItem(profileListKey, JSON.stringify([...ids.slice(1), id]));
      }
      storage.setItem(activeProfileKey, id);
      return snapshot(read());
    },
    async saveAvatarColor(color) {
      const state = read();
      const learner = signedIn(state);
      if (!learner) throw new Error("Tell Ella your name first.");
      if (!AVATAR_COLOR.test(color)) throw new Error("Please choose one of the colours on the profile screen.");
      learner.avatar_color = color;
      write(state);
      return publicLearner(learner);
    },
    async startSession(topicId) {
      const state = read();
      const topic = catalogueTopic(topicId);
      if (!topic) throw new Error("Choose one of the available topics.");
      const learner = talker(state);
      return openSession(state, topic.id, topic.label, openingFor(topic.id, learner.name));
    },
    /** With no lesson ever ready in the preview, today's talk, as the
     * backend opens it when it has none. */
    async startLesson() {
      const state = read();
      const learner = talker(state);
      const today = snapshot(state).topics[0];
      if (!today) throw new Error("Ella has no talk to give her lesson in just now.");
      return openSession(state, today.id, today.label, openingFor(today.id, learner.name));
    },
    /** The preview has no word talk: Home never offers it one. */
    async startWord() {
      throw new Error("Word builder needs the Ella app.");
    },
    async startNews() {
      throw new Error("News talk needs the Ella app.");
    },
    async startGuess() {
      throw new Error("Guess it needs the Ella app.");
    },
    async guessNext() {
      throw new Error("Guess it needs the Ella app.");
    },
    async startChain() {
      throw new Error("Word chain needs the Ella app.");
    },
    async chainNext() {
      throw new Error("Word chain needs the Ella app.");
    },
    async startChore(choreId) {
      const state = read();
      const chore = chores.find((candidate) => candidate.id === choreId);
      if (!chore) throw new Error(`No chore called ${choreId}.`);
      talker(state);
      return openSession(state, chore.id, chore.title, chore.opening);
    },
    async startPlacement() {
      const state = read();
      const learner = talker(state);
      return openSession(
        state,
        "placement",
        "First talk",
        `So ${learner.name}, tell me about your day so far!`,
        "placement",
      );
    },
    /**
     * As the backend assesses a talk with no model to judge it: a placement
     * the learner spoke in places them where everyone starts (only ever
     * moving an already-placed learner up), and a talk is kept unscored.
     */
    async assessSession(sessionId) {
      const state = read();
      const learner = signedIn(state);
      if (!learner) throw new Error("Tell Ella your name first.");
      const session = getSessionOrThrow(state, sessionId);
      if (session.assessment) return structuredClone(session.assessment);
      if (session.status !== "complete") throw new Error("This talk is still going.");
      const stored = positionOf(learner);
      let assessment: Assessment;
      if (session.kind === "placement") {
        const answers = session.messages
          .filter((message) => message.speaker === "learner")
          .map((message) => message.content);
        // As the backend: a chat that heard fewer answers than the shortest
        // placement places nobody.
        const heard = answers.length >= PLACEMENT_MIN_TURNS;
        const found: Position = { level: atMost(START.level, levelCeiling(answers)), step: 1 };
        const moved =
          heard && (!stored || levelIndex(found.level) > levelIndex(stored.level)) ? found : null;
        if (moved) {
          learner.level_code = moved.level;
          learner.step = moved.step;
          learner.level_name = levelName(moved.level);
        }
        if (heard) learner.placed = true;
        assessment = {
          session_id: session.id,
          kind: "placement",
          standing: standingAt(moved ?? stored ?? START, Boolean(learner.placed)),
          closing: `That was lovely, ${learner.name.split(/\s+/)[0]}!`,
          advanced: null,
          skills: [],
          aim: null,
          scored: heard,
          notes: null,
        };
      } else {
        assessment = {
          session_id: session.id,
          kind: "talk",
          standing: standingAt(stored ?? START, Boolean(learner.placed)),
          closing: null,
          advanced: null,
          skills: [],
          aim: null,
          scored: false,
          // What went well needs no model; a fix does, so there is none, and
          // nothing claims there was nothing to fix.
          notes: tooShort(answersIn(session))
            ? null
            : { went_well: wentWell(answersIn(session)), fix: null, more_fixes: [], checked: false },
        };
      }
      session.assessment = assessment;
      write(state);
      return structuredClone(assessment);
    },
    async levels() {
      const learner = signedIn(read());
      if (!learner) throw new Error("Tell Ella your name first.");
      return levelsAt(positionOf(learner) ?? START);
    },
    async getSession(sessionId) {
      return publicSession(getSessionOrThrow(read(), sessionId));
    },
    sendTextTurn: send,
    async sendVoiceTurn(input) {
      if (!input.browserTranscript?.trim()) {
        throw new Error(
          "I captured your voice, but speech recognition is unavailable in this preview. Try typing your answer.",
        );
      }
      return send(input.sessionId, input.browserTranscript);
    },
    async completeSession(sessionId) {
      const state = read();
      const summary = closeSession(state, sessionId);
      write(state);
      return summary;
    },
  };
}

export const bridge: EllaBridge = isTauriRuntime() ? new TauriBridge() : createBrowserBridge();

function answersIn(session: Session): string[] {
  return session.messages.filter((message) => message.speaker === "learner").map((message) => message.content);
}

function demoReply(topicId: string, text: string, turn: number): string {
  const lead = text.split(/\s+/).slice(0, 4).join(" ");
  if (turn >= 3) {
    return `I enjoyed hearing that, especially \u201C${lead}\u201D. Before we finish, what feeling does this story give you?`;
  }
  if (topicId === "street-food") {
    return `That sounds delicious! You said \u201C${lead}\u201D. Who would you like to share that with, and why?`;
  }
  if (topicId === "job-interview") {
    return "Good, that is a clear answer. What part of that work do you enjoy the most?";
  }
  return "I can picture that! What happened next, and how did you feel?";
}

function gentleCorrection(text: string): string | null {
  if (/\bi goed\b/i.test(text)) return "Try “I went” instead of “I goed.”";
  if (/\bi am went\b/i.test(text)) return "Try “I went” when you are talking about the past.";
  return null;
}
