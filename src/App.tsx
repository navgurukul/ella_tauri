import { useCallback, useEffect, useRef, useState, type CSSProperties } from "react";
import { CircleCheck, LoaderCircle, X } from "lucide-react";
import { CastScreen } from "./components/CastScreen";
import { HomeScreen } from "./components/HomeScreen";
import { IslandMapScreen, crossingTitle, withStep } from "./components/IslandMap";
import { PetScreen } from "./components/Pets";
import { ShopScreen } from "./components/Shop";
import { LessonNudge } from "./components/LessonNudge";
import { LessonStepScreen } from "./components/LessonStep";
import { LevelsScreen } from "./components/LevelsScreen";
import { MicRecheck, OnboardingFlow, PinChange, PinGate, type ObStep } from "./components/OnboardingFlow";
import { PlacementTalk } from "./components/PlacementTalk";
import { ChestCelebration, QuestsSheet } from "./components/Quests";
import { PetGrew, grewUp, type Growing } from "./components/PetGrew";
import { StreakGoalSheet } from "./components/StreakGoal";
import { StreakGoalPage, goalPageChoices } from "./components/StreakGoalPage";
import { ProfileScreen } from "./components/ProfileScreen";
import { SetupScreen } from "./components/SetupScreen";
import { Sidebar, type NavKey } from "./components/Sidebar";
import { SummaryScreen, recapShowsCrossing } from "./components/SummaryScreen";
import { TalkScreen } from "./components/TalkScreen";
import { TopicsScreen } from "./components/TopicsScreen";
import { ageBand, analytics, learnerTraits, levelCode, osOf } from "./lib/analytics";
import { avatarFor, forgetLegacyAvatarColor, legacyAvatarColor, randomAvatar } from "./lib/avatar";
import { bridge } from "./lib/bridge";
import { lookOf } from "./lib/islandLook";
import { CAST, chorePartner, newlyEarned, nextTopicLabel, recommendedTopicId, streak } from "./lib/presentation";
import { useSetup } from "./lib/setup";
import { catalogueTopic } from "./lib/topics";
import {
  downloadUpdateInBackground,
  installExitsTheApp,
  type ApplyUpdate,
  type UpdateProgress,
} from "./lib/updates";
import { markWhatsNewSeen, whatsNewAfterUpdate, type WhatsNew } from "./lib/whatsNew";
import { hasWords, learnerKey, markWordsSeen, wordsSeen } from "./lib/myWords";
import { dropGoalPledge, goalPledge, keepGoalPledge } from "./lib/streakGoalPledge";
import { WordsScreen } from "./components/MyWords";
import { levelTone } from "./lib/curriculum";
import type {
  AppSnapshot,
  Assessment,
  BadgeStart,
  CastGoal,
  CastId,
  ChestOpened,
  IslandCrossing,
  QuestKind,
  PetAnimal,
  QuestsAfterTalk,
  TalkPet,
  LearnerProgress,
  LessonStep,
  Session,
  SessionSummary,
  Standing,
  StreakGoalStanding,
  Topic,
} from "./types";

/** A finished talk's summary, with what the recap needs from before it: the
 * learner's figures, which its streak counts on from, and its topic, which
 * tomorrow's suggestion steers away from. */
interface Finished {
  result: SessionSummary;
  before: LearnerProgress;
  /** Where they stood before it, which the level badges read with `before`. */
  beforeStanding: Standing | null;
  topicId: string | null;
}

/** The assessment of one finished talk, as far as it has got: nothing yet,
 * the talk scored with its fix still to come, or all of it (`settled`). */
interface Assessing {
  sessionId: string;
  result: Assessment | null;
  settled: boolean;
  error: string | null;
}

/** `miccheck` is the mic check opened again from the profile's settings, and
 * `pin` is Change PIN from there; `placement` is the placement chat opened
 * from the level map by a learner who never had one; `words` is My words,
 * opened from the profile's card. */
type Screen =
  | "onboarding"
  | "home"
  | "topics"
  | "cast"
  | "profile"
  | "levels"
  | "islands"
  | "pets"
  | "shop"
  | "words"
  | "miccheck"
  | "pin"
  | "placement"
  | "goal"
  | "talk"
  | "step"
  | "summary";

/** The pages a talk comes back to, outside any talk: where a celebration
 * left owing from a recap shows (Ella Mobile's `onAfterTalk`). */
const AFTER_TALK: ReadonlySet<Screen> = new Set<Screen>([
  "home",
  "topics",
  "cast",
  "profile",
  "levels",
  "islands",
  "pets",
  "shop",
  "words",
]);

/** Which nav item each screen that shows the sidebar lights up. */
const NAV_FOR: Partial<Record<Screen, NavKey | null>> = {
  home: "home",
  topics: "home",
  cast: "cast",
  islands: "islands",
  pets: "home",
  shop: "home",
  profile: null,
  levels: null,
  words: null,
};

/** When Home looks again for the day's story after Ella is ready, in ms:
 * the proxy can take some seconds to make it, and asking takes up to 15. */
export const NEWS_LOOKS_MS = [5_000, 12_000, 25_000];

/** How often the window looks whether the day has moved on, in ms. Timers
 * sleep with the laptop, so it also looks as the window is seen again. */
const DAY_LOOK_MS = 60_000;

/** The day now, as the laptop has it (a talk's day, the streak, Today's
 * word) and as India has it (the day's story, `news::india_today`). */
function dayNow(now = new Date()): string {
  const india = new Date(now.getTime() + 330 * 60_000).toISOString().slice(0, 10);
  return `${now.getFullYear()}-${now.getMonth() + 1}-${now.getDate()}/${india}`;
}

export default function App() {
  const [snapshot, setSnapshot] = useState<AppSnapshot | null>(null);
  const [screen, setScreen] = useState<Screen>("onboarding");
  // Where the Shop goes back to: Home, or Friends, whichever opened it, as
  // Mobile's `closeShop` does.
  const [shopBack, setShopBack] = useState<"home" | "pets">("pets");
  /** Where onboarding opens next: the welcome, or Profile's "Switch learner"
   * going straight to the learner picker. */
  const [onboardingStart, setOnboardingStart] = useState<ObStep>("welcome");
  const [session, setSession] = useState<Session | null>(null);
  /** Quick practice open: the step before Ella's lesson, as it was when
   * opened. Home's lesson loses it the moment it is done. */
  const [step, setStep] = useState<LessonStep | null>(null);
  // The partner whose card started a topic, for the talk it started. Dr
  // Wobble's goal opens the doctor's topic, which Home offers as Ella's own,
  // so only where it was started from says the talk is his. It is kept while
  // the app is open, so his talk picked up again after a restart is Ella's. A
  // chore needs none of this: its id names its partner.
  const [topicPartner, setTopicPartner] = useState<{ sessionId: string; partner: CastId } | null>(null);
  const [finished, setFinished] = useState<Finished | null>(null);
  const summary = finished?.result ?? null;
  // What the last finished talk did for the learner. Asked for here rather
  // than by the summary, so leaving the summary before the model has read
  // the talk loses nothing: the snapshot is re-read whenever the answer
  // lands, and a step or level it finished is still celebrated (`movedOn`).
  const [assessing, setAssessing] = useState<Assessing | null>(null);
  const [movedOn, setMovedOn] = useState<Assessment | null>(null);
  /** The island a finished talk crossed: in its recap's band while that is
   * up (a talk's, not a role's), else in a toast wherever the learner is (`seen` once either shows
   * it), as a step or level finished late is (`movedOn`); `played` once the
   * map has taken it up to play the learner moving on from it, and `landed`
   * once that has played out. */
  const [crossed, setCrossed] = useState<{
    sessionId: string;
    crossing: IslandCrossing;
    seen: boolean;
    played?: boolean;
    landed?: boolean;
  } | null>(null);
  // The crossing's own recap is up, and shows it in its band: no toast need.
  // A role's recap has no room for it, so the toast says it there too.
  const crossingOnRecap =
    crossed !== null &&
    screen === "summary" &&
    summary?.session_id === crossed.sessionId &&
    recapShowsCrossing(summary);
  useEffect(() => {
    if (crossingOnRecap) setCrossed((current) => (current && !current.seen ? { ...current, seen: true } : current));
  }, [crossingOnRecap]);
  const [busy, setBusy] = useState(false);
  // The day's quests' sheet, open over the window; and the day's chest being
  // opened over all of it, with what it held on its way.
  const [questsOpen, setQuestsOpen] = useState(false);
  // The streak goal sheet: asked for after a recap (Mobile's ask, shown on
  // Home or Talk partners once nothing else is up), or opened from Home's
  // streak card to pick one.
  const [goalSheet, setGoalSheet] = useState<{ asked: boolean } | null>(null);
  // The streak goal page's goals, while it shows after the placement chat.
  const [goalPage, setGoalPage] = useState<number[] | null>(null);
  // The day's quests after the talk just had, for its recap (`talkQuests`).
  const [afterTalk, setAfterTalk] = useState<{ sessionId: string; quests: QuestsAfterTalk } | null>(null);
  // What the talk just had earned in shells and how it grew the pet
  // (`talkPet`), for its recap.
  const [talkPet, setTalkPet] = useState<{ sessionId: string; pet: TalkPet } | null>(null);
  // The pet growing bigger, over the whole window, and what comes after it.
  const [growing, setGrowing] = useState<{ growing: Growing; then: () => void } | null>(null);
  // A friend to introduce as the Friends page opens: one waiting on an island
  // a talk crossed to.
  const [introduce, setIntroduce] = useState<PetAnimal | null>(null);
  // Which talk's growing has been celebrated, so it is celebrated once.
  const celebrated = useRef<string | null>(null);
  // The talks whose recaps the learner left with their celebration still
  // owed, oldest first, each with what it earned once that is in: the pet it
  // grew, then the friend waiting on the island it crossed to. Shown once
  // they are on a page outside a talk, the map once it has played the
  // arrival, as Ella Mobile holds a late one (`lateMove`).
  const [owed, setOwed] = useState<{ sessionId: string; pet: TalkPet | null }[]>([]);
  // The introduction is for the Friends page as a crossing opens it, not
  // for the next time it is opened.
  useEffect(() => {
    if (screen !== "pets") setIntroduce(null);
  }, [screen]);
  const [chestOpening, setChestOpening] = useState<Promise<ChestOpened | null> | null>(null);
  // A talk the learner picked while Ella's lesson is overdue, held while she
  // asks them to talk to her first: what they picked, and how to open it.
  const [nudge, setNudge] = useState<{ instead: string; go: () => void } | null>(null);
  // Where a placement chat skipped part-way goes back to: the level map, or
  // the profile when Hello, Ella's sheet started it, or Home for the level
  // check.
  const [placementBack, setPlacementBack] = useState<"levels" | "profile" | "home">("levels");
  // The placement chat is the level check while one is owed: from Home's
  // invitation it opens at once, from anywhere else with Ella's invitation.
  const [levelCheck, setLevelCheck] = useState<{ startImmediately: boolean } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [update, setUpdate] = useState<UpdateProgress | null>(null);
  const [applyUpdate, setApplyUpdate] = useState<ApplyUpdate | null>(null);
  // This version's notes, once, after an update: see `whatsNewAfterUpdate`.
  const [whatsNew, setWhatsNew] = useState<WhatsNew | null>(null);
  // Bumped when My words is opened with the learner's words in it, which this
  // laptop keeps for each learner: Profile's card and the sidebar stop saying
  // it is new.
  const [, setWordsOpened] = useState(0);
  const wordsLearner = snapshot ? learnerKey(snapshot) : null;
  const handleWordsSeen = useCallback(() => {
    if (wordsLearner === null || wordsSeen(wordsLearner)) return;
    markWordsSeen(wordsLearner);
    setWordsOpened((times) => times + 1);
  }, [wordsLearner]);
  const setup = useSetup();
  // Set once the setup screen lets the learner in, and never unset: the gate
  // is for the start of a launch, and must never close again over a talk.
  const [opened, setOpened] = useState(false);
  const gated = !opened;
  // Bumped by every change this window makes to the learner (a save, an
  // avatar colour, a log in or out), so a background re-read that started
  // before one cannot put the older state back on screen.
  const learnerEdits = useRef(0);
  // Bumped by every log out, so an assessment still on its way from the
  // learner who left cannot celebrate on the next sign-in.
  const signIns = useRef(0);
  // The talk whose assessment was last asked for, and whether that ask
  // failed. A talk that closes itself is asked about as its last turn
  // arrives, and its recap opening must not ask again.
  const asked = useRef<{ sessionId: string; failed: boolean } | null>(null);
  // The talk whose finished step or level has gone to `movedOn`: its scores
  // and its whole assessment both say so, and it is celebrated once.
  const announced = useRef<string | null>(null);
  // The avatar colour the backend last confirmed, which is what a refused
  // save goes back to — not whatever an earlier, unsaved press showed.
  const savedAvatarColor = useRef<string | null>(null);
  // Set while a learner who never had an avatar is being given one, so the
  // snapshots that arrive meanwhile do not each pick another.
  const givingAvatar = useRef(false);

  // Once, at launch, and entirely in the background: the learner keeps using
  // Ella while it downloads, and nothing installs mid-conversation.
  useEffect(() => {
    void downloadUpdateInBackground(setUpdate).then((apply) => {
      if (apply) setApplyUpdate(() => apply);
    });
  }, []);

  // No Restart while the gate is up: a restart in the middle of the model
  // load is the one moment it costs the learner the most, and closing Ella
  // installs the update just the same.
  // A new version on its way comes first; what this one brought waits for
  // the gate, and for the learner to put the other card away.
  const updated: UpdateProgress | null =
    whatsNew && !gated
      ? { stage: "updated", version: whatsNew.version, downloadedBytes: 0, totalBytes: 0, notes: whatsNew.notes }
      : null;
  // Past the setup screen, setup only goes back from ready when Ella let go
  // of her model while hidden in the tray and is loading it again: the page
  // stays as it was, under a veil, rather than the setup screen taking it.
  const waking = !gated && setup.state !== null && setup.state.stage !== "ready";
  // Home is read as the window opens, before Ella has her engine. What only
  // the engine knows, such as the day's news, comes with a re-read once she
  // is ready: as the setup screen lets the learner in, and after she wakes.
  const ready = setup.state?.stage === "ready";
  useEffect(() => {
    if (opened && ready) void refreshSnapshot();
  }, [opened, ready]);
  // The story can come a little after she is ready, while the proxy makes the
  // day's: Home looks again a few times while it has no news card.
  const waitingForNews = opened && ready && Boolean(snapshot?.learner) && !snapshot?.news;
  useEffect(() => {
    if (!waitingForNews) return;
    const looks = NEWS_LOOKS_MS.map((after) => window.setTimeout(() => void refreshSnapshot(), after));
    return () => looks.forEach((look) => window.clearTimeout(look));
  }, [waitingForNews]);
  // Every screen shows this, so the veil rides along with it.
  const updateToast = (
    <>
      <UpdateToast
        progress={update ?? updated}
        onRestart={applyUpdate && !gated ? () => void applyUpdate() : undefined}
        onDismiss={() => {
          if (update) {
            setUpdate(null);
          } else if (whatsNew) {
            markWhatsNewSeen(whatsNew.version);
            setWhatsNew(null);
          }
        }}
      />
      {waking && setup.state && (
        <WakingVeil failed={setup.state.stage === "failed"} retrying={setup.retrying} onRetry={setup.retry} />
      )}
    </>
  );

  // Google Analytics (`lib/analytics.ts`): the round that sends it, the
  // learner's properties whenever the snapshot changes, and each screen.
  const build = useRef<string | null>(null);
  useEffect(() => {
    analytics.start();
    void import("@tauri-apps/api/app")
      .then(({ getVersion }) => getVersion())
      .then((version) => {
        build.current = version;
        analytics.setProperties({ build: version });
      })
      .catch(() => {});
  }, []);
  useEffect(() => {
    analytics.setProperties(learnerTraits(snapshot, build.current, osOf(navigator.userAgent)));
  }, [snapshot]);
  const shown = !gated && snapshot !== null;
  // Signed in without a PIN: the PIN gate is what shows, whatever screen is
  // set behind it, but for the screens drawn before it (onboarding, the mic
  // check and the PIN change). The render and the analytics both read this.
  const pinGated =
    screen !== "onboarding" &&
    screen !== "miccheck" &&
    screen !== "pin" &&
    Boolean(snapshot?.learner) &&
    !snapshot?.learner?.has_pin;
  const onScreen = pinGated ? "pin_gate" : screen;
  useEffect(() => {
    if (shown) analytics.screen(onScreen);
  }, [onScreen, shown]);

  // A window left open past midnight, as on a laptop closed overnight with
  // Ella open, moves on with the day: Home is read again, so yesterday's word
  // and story go (the backend holds back a story once India's day is not its
  // day), and the talks left open on it close, below.
  const [day, setDay] = useState(dayNow);
  useEffect(() => {
    const look = () => setDay(dayNow());
    const timer = window.setInterval(look, DAY_LOOK_MS);
    document.addEventListener("visibilitychange", look);
    window.addEventListener("focus", look);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", look);
      window.removeEventListener("focus", look);
    };
  }, []);
  const dayRead = useRef(day);
  useEffect(() => {
    if (day === dayRead.current) return;
    dayRead.current = day;
    if (shown) void refreshSnapshot();
  }, [day, shown]);

  // The map goes with its path, as when a re-read finds it switched off, and
  // the friends who live on its islands with it: Home then, rather than a
  // blank page until another screen is picked.
  const mapGone =
    (screen === "islands" || screen === "pets" || screen === "shop") && snapshot !== null && !snapshot.path;
  useEffect(() => {
    if (mapGone) setScreen("home");
  }, [mapGone]);

  // A word or news talk left open on an earlier day is closed when Home is
  // shown, or on Home as the day moves on, never on a snapshot read, which a
  // talk under way can cause: one open on screen is never closed under the
  // learner. Home then shows it closed.
  const homeShown = shown && screen === "home" && Boolean(snapshot?.learner);
  useEffect(() => {
    if (!homeShown) return;
    bridge
      .finishOwnTalksLeftOpen()
      .then((closed) => {
        if (closed > 0) void refreshSnapshot();
      })
      .catch(() => {});
  }, [homeShown, day]);

  /** The kind of the talk under way, for its end. */
  const talkKind = useRef<string>("talk");
  function talkStarted(kind: string, created: Session) {
    talkKind.current = kind;
    analytics.event("talk_start", { talk_type: kind, topic_id: created.topic_id });
  }

  useEffect(() => {
    let active = true;
    bridge
      .bootstrap()
      .then((data) => {
        if (!active) return;
        savedAvatarColor.current = data.learner?.avatar_color ?? null;
        setSnapshot(data);
        setScreen(data.learner ? "home" : "onboarding");
        // A laptop shared by several learners opens with nobody signed in
        // (`sign_out_on_shared_laptop`), on the picker.
        if (!data.learner && (data.profiles?.length ?? 0) > 1) setOnboardingStart("welcome-back");
        void giveAvatar(data);
        void whatsNewAfterUpdate(Boolean(data.learner)).then((shown) => {
          if (active && shown) setWhatsNew(shown);
        });
      })
      .catch((reason: unknown) => active && setError(errorMessage(reason)));
    return () => {
      active = false;
    };
  }, []);

  /**
   * A signed-in learner who has never had an avatar is given one at random,
   * as Ella Mobile starts each new learner on one of the six rather than
   * everyone on the same one, so learners sharing a laptop tell their tiles
   * apart. Their profile still lets them pick another.
   *
   * Earlier versions kept an avatar colour for the whole device, in the
   * webview's storage. The upgrade leaves their learner signed in, so the
   * first launch that finds the old colour gives them that instead, unless
   * they have picked one since. Either way it is then forgotten, and from then
   * on the colour lives on the learner. With nobody signed in it belonged to
   * nobody, because logging out of those versions deleted the learner and
   * cleared it. A save that fails changes nothing, and the next snapshot
   * without an avatar tries again.
   */
  async function giveAvatar(data: AppSnapshot) {
    const legacy = legacyAvatarColor();
    if (data.learner && !data.learner.avatar_color) {
      if (givingAvatar.current) return;
      givingAvatar.current = true;
      try {
        learnerEdits.current += 1;
        const learner = await bridge.saveAvatarColor(legacy ?? randomAvatar().color);
        savedAvatarColor.current = learner.avatar_color ?? null;
        // Drawn only on the learner it was given to: a switch in between
        // brings somebody else's snapshot.
        setSnapshot((current) =>
          current?.learner?.name === learner.name && current.learner.created_at === learner.created_at
            ? withAvatarColor(current, learner.avatar_color ?? null)
            : current,
        );
      } catch {
        return;
      } finally {
        givingAvatar.current = false;
      }
    }
    if (legacy) forgetLegacyAvatarColor();
  }

  /** Re-reads the snapshot in the background, so the streak, totals and
   * badges are the backend's own sums over the learner's whole history. If it
   * fails, the screen keeps what it has; if the learner was changed, or logged
   * out or in, while it was on its way, it is stale and dropped. */
  /** Reads Home again, and answers what it read: `null` when it could not. */
  async function refreshSnapshot(): Promise<AppSnapshot | null> {
    const edits = learnerEdits.current;
    try {
      const fresh = await bridge.bootstrap();
      if (learnerEdits.current === edits) adopt(fresh);
      return fresh;
    } catch {
      // The next re-read catches up.
      return null;
    }
  }

  async function run(action: () => Promise<void>) {
    setBusy(true);
    setError(null);
    try {
      await action();
    } catch (reason) {
      setError(errorMessage(reason));
    } finally {
      setBusy(false);
    }
  }

  /** Onboarding saves the learner before the placement talk, and reports back
   * whether it stuck so the flow only advances on a name the backend accepted.
   * `asNew` is somebody joining a laptop that already has learners: they get
   * a learner of their own first, so nobody already saved is renamed. */
  async function handleSaveLearner(name: string, age: number | null, asNew = false): Promise<boolean> {
    let saved = false;
    const joining = asNew || !snapshot?.learner;
    await run(async () => {
      learnerEdits.current += 1;
      if (asNew) await bridge.newProfile();
      await bridge.saveLearner(name, age);
      if (joining) analytics.event("sign_up", { method: "device", age_band: ageBand(age) });
      // Re-read rather than patching: the backend orders topics by age, so the
      // learner's answer changes what Ella offers from here on.
      adopt(await bridge.bootstrap());
      saved = true;
    });
    return saved;
  }

  /** "Take me in" on the welcome-back step signs the laptop's learner back in,
   * to every talk, the streak and the avatar colour as they left them, with
   * their PIN if they have one. Resolves false when that was refused, so the
   * step stays open. */
  async function handleLogIn(pin?: string): Promise<boolean> {
    let signedIn = false;
    await run(async () => {
      learnerEdits.current += 1;
      await bridge.logIn(pin);
      analytics.event("login", { method: pin ? "pin" : "device" });
      adopt(await bridge.bootstrap());
      signedIn = true;
    });
    return signedIn;
  }

  /** A tile on the learner picker: open that learner, signed in, to their own
   * talks, streak and level, with their PIN if they have one. Resolves false
   * when that was refused. */
  async function handleSwitchProfile(id: string, pin?: string): Promise<boolean> {
    let switched = false;
    await run(async () => {
      learnerEdits.current += 1;
      await bridge.switchProfile(id, pin);
      analytics.event("login", { method: pin ? "pin" : "device", switched: true });
      adopt(await bridge.bootstrap());
      switched = true;
    });
    return switched;
  }

  /** The signed-in learner's PIN, chosen or changed (`current` is the one it
   * replaces). Resolves false when it was refused. */
  async function handleSetPin(pin: string, current?: string): Promise<boolean> {
    let kept = false;
    await run(async () => {
      learnerEdits.current += 1;
      await bridge.setPin(pin, current);
      adopt(await bridge.bootstrap());
      kept = true;
    });
    return kept;
  }

  /**
   * Onboarding's placement chat is over: it read a level, or it was skipped.
   * Either way onboarding is over, and the tutorial is done, once per
   * learner, as Ella Mobile's `finishOnboarding` counts it. Home comes next,
   * and the backend's own figures come with it — the new level, and the
   * streak and totals with the chat in them if it counted. With the island
   * map on, the streak goal page comes first, as Mobile's does (#818), for a
   * learner it is for (`goalPageChoices`).
   */
  async function handlePlacementDone() {
    if (snapshot) analytics.tutorialComplete(learnerKey(snapshot));
    if (!bridge.setStreakGoal) {
      setScreen("home");
      void refreshSnapshot();
      return;
    }
    const fresh = await refreshSnapshot();
    const choices = goalPageChoices(fresh?.streak_goal);
    if (choices) {
      setGoalPage(choices);
      setScreen("goal");
      return;
    }
    setScreen("home");
  }

  /** The streak goal page is done, with `days` committed to or 0 for "Not
   * now": Home opens without waiting while the goal is kept. One that could
   * not be kept, as on a streak not yet begun, this laptop keeps until a
   * recap asks for a goal (`streakGoalPledge`). */
  function leaveGoalPage(days: number) {
    const learner = snapshot ? learnerKey(snapshot) : null;
    setGoalPage(null);
    setScreen("home");
    void setStreakGoal(days).catch(() => {
      if (learner) keepGoalPledge(learner, days);
    });
  }

  /** Onboarding is over without its placement chat: a learner logged in or
   * was picked, whose tutorial was done before. Home comes next. */
  function handleSignedIn() {
    setScreen("home");
    void refreshSnapshot();
  }

  /** Ella's lesson, the one she has ready: Home's Today's talk once she has
   * one, the mentor card's "Start the lesson", or "Talk with Ella" when she
   * asks for a chat first. */
  async function handleLesson(from: AppSnapshot | null = snapshot, begin: () => Promise<void> = startLessonNow) {
    if (checkFirst(from)) return;
    // Quick practice first, while its step is still to do: the lesson opens
    // from the step's end.
    const due = from?.lesson?.step;
    if (due) {
      setStep(due);
      setScreen("step");
      return;
    }
    await begin();
  }

  /** A lesson is being started: a second press, by Enter or a click, while
   * the first is still under way starts no second one. */
  const lessonStarting = useRef(false);

  /** Runs `start` unless a lesson is already being started. */
  async function startingOnce(start: () => Promise<void>) {
    if (lessonStarting.current) return;
    lessonStarting.current = true;
    try {
      await start();
    } finally {
      lessonStarting.current = false;
    }
  }

  /** Ella's lesson itself, with no step before it. */
  async function startLessonNow() {
    await startingOnce(beginLesson);
  }

  async function beginLesson() {
    await run(async () => {
      const created = await bridge.startLesson();
      talkStarted("lesson", created);
      setSession(created);
      setTopicPartner(null);
      setFinished(null);
      setScreen("talk");
    });
  }

  /** "Start the lesson" at Quick practice's end: through `handleLesson`, on
   * Home read again, as every lesson starts. The level check, should it have
   * fallen due, comes first; and should the lesson have moved to another
   * skill meanwhile, that skill's step comes before it. */
  async function lessonFromStep() {
    await startingOnce(async () => {
      const fresh = (await refreshSnapshot()) ?? snapshot;
      await handleLesson(fresh, beginLesson);
    });
  }

  /** Word of the day, from Home's daily card. Ella's lesson does not ask
   * first, as on Ella Mobile: it is practice of another kind, and does not
   * count among the talks she keeps her lessons by. */
  async function handleWord() {
    if (checkFirst()) return;
    await run(async () => {
      const created = await bridge.startWord();
      talkStarted("word", created);
      setSession(created);
      setTopicPartner(null);
      setFinished(null);
      setScreen("talk");
    });
  }

  /** News talk, from Home's news card: like Word of the day, practice of
   * another kind, which Ella's lesson does not ask first. */
  async function handleNews() {
    if (checkFirst()) return;
    await run(async () => {
      let created: Session;
      try {
        created = await bridge.startNews();
      } catch (reason) {
        // The card can be an earlier day's story, which the backend holds
        // back once India's day has moved on: Home is read again, so it goes
        // and Home looks for the day's.
        void refreshSnapshot();
        throw reason;
      }
      talkStarted("news", created);
      setSession(created);
      setTopicPartner(null);
      setFinished(null);
      setScreen("talk");
    });
  }

  /** Guess it, from its card on Home: practice of another kind, like Word
   * of the day, which Ella's lesson does not ask first. */
  async function handleGuess() {
    if (checkFirst()) return;
    await run(async () => {
      const created = await bridge.startGuess();
      talkStarted("guess", created);
      setSession(created);
      setTopicPartner(null);
      setFinished(null);
      setScreen("talk");
    });
  }

  /** Word chain, from its card on Home: a word game, like Guess it, which
   * Ella's lesson does not ask first. */
  async function handleChain() {
    if (checkFirst()) return;
    await run(async () => {
      const created = await bridge.startChain();
      talkStarted("chain", created);
      setSession(created);
      setTopicPartner(null);
      setFinished(null);
      setScreen("talk");
    });
  }

  /**
   * Opens a talk the learner picked, unless they have gone past Ella's
   * lesson: then she asks for a chat first, as on Ella Mobile, and the talk
   * waits on their answer. `instead` is what they picked, by the name they
   * know it by: a topic's title, or a partner's.
   */
  function throughEllaFirst(instead: string, go: () => void) {
    if (checkFirst()) return;
    if (snapshot?.lesson?.overdue) {
      setNudge({ instead, go });
      return;
    }
    go();
  }

  /** A partner's name, as the cast shows it. */
  function partnerName(partner: CastId | null): string | null {
    return CAST.find((member) => member.id === partner)?.name ?? null;
  }

  /** A talk on a topic: Ella's, or `partner`'s when their card started it. */
  async function handleStart(topic: Topic, partner: CastId | null = null) {
    if (checkFirst()) return;
    await run(async () => {
      const created = await bridge.startSession(topic.id);
      talkStarted(partner ? "partner" : "topic", created);
      setSession(created);
      setTopicPartner(partner ? { sessionId: created.id, partner } : null);
      setFinished(null);
      setScreen("talk");
    });
  }

  /** Starts a topic by id; a null id means "whatever Ella recommends". A badge
   * or a partner may name a topic written for another level than the
   * learner's, which is the same talk wherever they stand. */
  async function handleStartTopic(topicId: string | null, partner: CastId | null = null) {
    if (!snapshot) return;
    const wanted = topicId ?? recommendedTopicId(snapshot);
    const topic = snapshot.topics.find((candidate) => candidate.id === wanted) ?? catalogueTopic(wanted);
    if (topic) await handleStart(topic, partner);
  }

  /** A talk partner's goal: a chore the backend plays and scores, or the free
   * topic that stands in for one. Either way the partner is on the stage. */
  async function handleStartGoal(goal: CastGoal, partner: CastId) {
    const { start } = goal;
    if (start.kind === "topic") {
      await handleStartTopic(start.topicId, partner);
      return;
    }
    if (start.kind === "chore") await handleStartChore(start.choreId);
  }

  /** A chore: from its partner's card, or again from the recap of one missed. */
  async function handleStartChore(choreId: string) {
    if (checkFirst()) return;
    await run(async () => {
      const created = await bridge.startChore(choreId);
      talkStarted("chore", created);
      setSession(created);
      setFinished(null);
      setScreen("talk");
    });
  }

  /** A badge sheet's mic: the partner's scenes on Talk partners, the
   * placement chat, or the talk that earns it. */
  function handleBadgeStart(start: BadgeStart) {
    if (start.kind === "partners") setScreen("cast");
    else if (start.kind === "placement") openPlacement("profile");
    else {
      const { topicId } = start;
      throughEllaFirst(topicLabel(topicId), () => void handleStartTopic(topicId));
    }
  }

  /** What the learner knows a topic as; the recommended one for none. */
  /** Opens the day's chest over the whole window, once, as Mobile's
   * `openQuestChest` does; and says why should it not open. Home reads the
   * quests again after, with the chest open and the shells counted. */
  function openQuestChest() {
    const quests = snapshot?.quests;
    if (chestOpening || !quests || !bridge.openQuestChest) return;
    setQuestsOpen(false);
    const opening = bridge
      .openQuestChest(quests.day)
      .then(async (opened) => {
        await refreshSnapshot();
        return opened;
      })
      .catch((reason: unknown) => {
        setError(errorMessage(reason));
        return null;
      });
    setChestOpening(opening);
  }

  /** Sets the learner's streak goal, 0 being "Not now", and reads Home again
   * with it; counted each time it is tried, as Mobile counts it. */
  async function setStreakGoal(days: number) {
    analytics.event("streak_goal_set", { days });
    if (!bridge.setStreakGoal) throw new Error("No streak goals here.");
    const learner = snapshot ? learnerKey(snapshot) : null;
    const standing = await bridge.setStreakGoal(days);
    // A goal set drops one kept from the streak goal page, so a later ask is asked.
    if (learner) dropGoalPledge(learner);
    await refreshSnapshot();
    return standing;
  }

  /** A recap said to ask for a streak goal: what the learner answered on the
   * streak goal page, before it could be kept, answers it, so they are not
   * asked twice (Mobile's `goalAfterRecap`); else the sheet asks. */
  function askForGoal(ask: StreakGoalStanding) {
    const learner = snapshot ? learnerKey(snapshot) : null;
    const pledge = learner ? goalPledge(learner) : null;
    if (learner && pledge !== null) {
      dropGoalPledge(learner);
      if (!ask.goal?.reached && (pledge === 0 || (ask.choices ?? []).includes(pledge))) {
        void setStreakGoal(pledge).catch(() => setGoalSheet({ asked: true }));
        return;
      }
    }
    setGoalSheet({ asked: true });
  }

  /** A tap on the quests: opens the chest once it is ready, else the sheet
   * that lists them. */
  function tapQuests() {
    if (snapshot?.quests?.chest.state === "ready") openQuestChest();
    else setQuestsOpen(true);
  }

  /** What Home's own button starts, for the quests' "Start talking":
   * Ella's lesson once she has one ready, else today's talk. */
  function startTodaysTalk() {
    setQuestsOpen(false);
    if (snapshot?.lesson) void handleLesson();
    else throughEllaFirst(topicLabel(null), () => void handleStartTopic(null));
  }

  /** The mode that does a quest still to do, today's word or news, while Home
   * offers it, as Mobile's sheet leads to it. */
  function questMode(kind: QuestKind): (() => void) | undefined {
    const go = (start: () => Promise<void>) => () => {
      setQuestsOpen(false);
      void start();
    };
    if (kind === "word" && snapshot?.word) return go(handleWord);
    if (kind === "news" && snapshot?.news) return go(handleNews);
    return undefined;
  }

  function topicLabel(topicId: string | null): string {
    if (!snapshot) return "today’s talk";
    const wanted = topicId ?? recommendedTopicId(snapshot);
    return (
      snapshot.topics.find((candidate) => candidate.id === wanted)?.label ??
      catalogueTopic(wanted)?.label ??
      "today’s talk"
    );
  }

  function openPlacement(from: "levels" | "profile") {
    setPlacementBack(from);
    setLevelCheck(snapshot?.placement_recheck_due ? { startImmediately: false } : null);
    setScreen("placement");
  }

  /** The level check, which comes before every other talk while it is owed,
   * as on Ella Mobile's `offerPlacementRecheck`. */
  function openLevelCheck(startImmediately: boolean) {
    setPlacementBack("home");
    setLevelCheck({ startImmediately });
    setScreen("placement");
  }

  /** Opens the level check in place of a talk while one is owed. True when
   * it did, and the talk asked for waits. */
  function checkFirst(from: AppSnapshot | null = snapshot): boolean {
    if (!from?.placement_recheck_due) return false;
    openLevelCheck(false);
    return true;
  }

  /** Reopens a conversation the learner left running, messages and all. */
  async function handleResume(sessionId: string) {
    await run(async () => {
      const resumed = await bridge.getSession(sessionId);
      setSession(resumed);
      setFinished(null);
      setScreen("talk");
    });
  }

  function handleComplete(result: SessionSummary) {
    if (!snapshot) return;
    analytics.event("talk_end", {
      talk_type: talkKind.current,
      how: "done",
      turns: result.turns,
      short: result.short,
      seconds: session ? Math.round((Date.now() - Date.parse(session.started_at)) / 1000) : null,
    });
    // Taken before the re-read below, which already counts this talk.
    setFinished({
      result,
      before: snapshot.progress,
      beforeStanding: snapshot.standing ?? null,
      topicId: session?.topic_id ?? null,
    });
    // Drop the finished conversation. `session` is a frozen snapshot taken
    // before completion, so its status still reads "active" — leaving it set
    // let the sidebar's "Talk" reopen a session the backend had closed, and
    // every turn after that failed with "this conversation has already ended".
    setSession(null);
    // The summary shows at once, and the finished talk leaves the unfinished
    // card straight away; the streak, totals and badges follow a moment later,
    // from the backend.
    setSnapshot({
      ...snapshot,
      recent_sessions: [
        listItemFor(result, session?.topic_id ?? "", session?.started_at),
        ...snapshot.recent_sessions.filter((item) => item.id !== result.session_id),
      ].slice(0, 5),
    });
    setScreen("summary");
    void refreshSnapshot();
    assessOnce(result.session_id);
    askQuests(result.session_id);
  }

  /** Asks which of the day's quests the talk `sessionId` did, for its recap:
   * all it needs is kept as the talk ends, before it is scored. */
  function askQuests(sessionId: string) {
    const signIn = signIns.current;
    bridge
      .talkQuests?.(sessionId)
      .then((quests) => {
        if (!quests || signIns.current !== signIn) return;
        setAfterTalk({ sessionId, quests });
      })
      .catch(() => undefined);
  }

  /** Asks about a finished talk, unless that is already under way: a talk
   * that closes itself is asked about as its last turn arrives, while Ella
   * still says goodbye, and the model is not left idle until she is done. */
  function assessOnce(sessionId: string) {
    if (asked.current?.sessionId === sessionId && !asked.current.failed) return;
    assess(sessionId);
  }

  /**
   * Asks what a finished talk did: the skills it counted and any step or
   * level it finished, then its fixes. The first ask can take a while, as
   * the model reads the talk; the backend keeps the answer, so asking again
   * is instant and counts nothing twice. The skills come as soon as the talk
   * is scored, and the fixes after them. Each time the snapshot is read again,
   * wherever the learner is by then, and if they have left the summary a step
   * or level it finished is celebrated where they are.
   */
  function assess(sessionId: string) {
    const signIn = signIns.current;
    asked.current = { sessionId, failed: false };
    setAssessing({ sessionId, result: null, settled: false, error: null });
    const landed = (result: Assessment, settled: boolean) => {
      if (signIns.current !== signIn) return;
      setAssessing((current) =>
        current?.sessionId === sessionId && !current.settled ? { ...current, result, settled } : current,
      );
      // Kept until something shows it: the summary, if it is still up, or
      // else the toast wherever the learner has gone.
      // The island is crossed as soon as the talk is scored, before its fixes,
      // and its shells and the pet's growing kept with it.
      askCrossing(sessionId, signIn);
      askTalkPet(sessionId, signIn);
      if (settled) {
        analytics.event("talk_result", {
          talk_type: result.kind,
          level: levelCode(result.standing.level_number),
          step: result.standing.step,
          advanced: result.advanced ?? "none",
          scored: result.scored,
        });
        if (result.advanced === "level") {
          analytics.event("level_up", {
            level: levelCode(result.standing.level_number),
            character: "learner",
          });
        } else if (result.advanced === "step") {
          analytics.event("step_complete", {
            level: levelCode(result.standing.level_number),
            step: result.standing.step,
          });
        }
      }
      if (result.advanced && announced.current !== sessionId) {
        announced.current = sessionId;
        setMovedOn(result);
      }
      void refreshSnapshot();
    };
    bridge
      .assessSession(sessionId, (scored) => landed(scored, false))
      .then((result) => landed(result, true))
      .catch((reason: unknown) => {
        if (asked.current?.sessionId === sessionId) asked.current = { sessionId, failed: true };
        if (signIns.current !== signIn) return;
        setAssessing((current) =>
          current?.sessionId === sessionId ? { ...current, error: errorMessage(reason) } : current,
        );
      });
  }

  /** Asks whether the talk `sessionId` crossed an island, and keeps the
   * crossing to show, once, unless it is kept already. */
  function askCrossing(sessionId: string, signIn: number) {
    bridge
      .islandCrossing?.(sessionId)
      .then((crossing) => {
        if (!crossing || signIns.current !== signIn) return;
        setCrossed((current) => (current?.sessionId === sessionId ? current : { sessionId, crossing, seen: false }));
      })
      .catch(() => undefined);
  }

  /** Asks what the talk `sessionId` earned in shells and how it grew the
   * pet, for its recap: kept as the talk is scored, so asked again the same. */
  function askTalkPet(sessionId: string, signIn: number) {
    bridge
      .talkPet?.(sessionId)
      .then((answer) => {
        if (signIns.current !== signIn) return;
        // Nothing earned is an answer too: a celebration owed for the talk
        // goes on to its friend.
        const pet = answer ?? {};
        setOwed((list) => list.map((item) => (item.sessionId === sessionId ? { ...item, pet } : item)));
        if (!answer) return;
        setTalkPet({ sessionId, pet });
      })
      .catch(() => {
        // Nor is one that never comes: a celebration owed for the talk still
        // goes on to its friend.
        if (signIns.current !== signIn) return;
        setOwed((list) => list.map((item) => (item.sessionId === sessionId ? { ...item, pet: {} } : item)));
      });
  }

  /** Celebrates the pet the talk `sessionId` grew bigger, once, then runs
   * `then`; straight to `then` for a talk that grew it no bigger. */
  function celebrate(sessionId: string, pet: TalkPet | null, then: () => void) {
    const grew = pet?.pet_grew;
    if (!grew || !grewUp(grew) || celebrated.current === sessionId) {
      then();
      return;
    }
    celebrated.current = sessionId;
    setGrowing({ growing: grew, then });
  }

  /** The pet the talk `sessionId` grew bigger, then the friend waiting on
   * the island it crossed to, whom Ella introduces on the Friends page; and
   * otherwise `then`. */
  function celebrateTalk(sessionId: string, pet: TalkPet, then: () => void) {
    const friend = crossed?.sessionId === sessionId ? crossed.crossing.friend : undefined;
    celebrate(sessionId, pet, () => {
      if (friend && snapshot?.path && bridge.petPage && bridge.choosePet) {
        setIntroduce(friend.id);
        setScreen("pets");
      } else {
        then();
      }
    });
  }

  /** On the way out of the recap of the talk `sessionId` by Done or Try
   * again: celebrated there and then, if what it earned is in, before
   * `then`; else owed, for a page outside a talk. */
  function leaveRecap(sessionId: string, then: () => void) {
    // With no way to ask what a talk earned, there is nothing to wait for.
    const pet = talkPet?.sessionId === sessionId ? talkPet.pet : bridge.talkPet ? null : {};
    if (pet) {
      celebrateTalk(sessionId, pet, then);
    } else {
      owe(sessionId, null);
      then();
    }
  }

  /** Out of the recap of the talk `sessionId` to another page, Levels or the
   * map: `go` there, with what is still to celebrate shown on it. */
  function leaveRecapFor(sessionId: string, go: () => void) {
    owe(sessionId, talkPet?.sessionId === sessionId ? talkPet.pet : bridge.talkPet ? null : {});
    go();
  }

  function owe(sessionId: string, pet: TalkPet | null) {
    setOwed((list) => [...list.filter((item) => item.sessionId !== sessionId), { sessionId, pet }]);
  }

  // The oldest celebration owed whose talk's earnings are in, once the
  // learner is on a page outside a talk (the map once it has played the
  // arrival) and nothing is up over it: no other growing, the day's quests or
  // their chest, nor Ella asking for her lesson, as Mobile opens a late one
  // over nothing that is already up.
  const due = owed.find((item) => item.pet !== null) ?? null;
  const arriving = due !== null && screen === "islands" && crossed?.sessionId === due.sessionId && !crossed.landed;
  const covered = growing !== null || questsOpen || chestOpening !== null || nudge !== null;
  useEffect(() => {
    if (!due?.pet || covered || !AFTER_TALK.has(screen) || arriving) return;
    setOwed((list) => list.filter((item) => item.sessionId !== due.sessionId));
    celebrateTalk(due.sessionId, due.pet, () => undefined);
    // celebrateTalk reads the crossing and the snapshot as they are now: they
    // need not run it again.
  }, [due, covered, screen, arriving]);

  /**
   * "Log out" only signs out. Nothing is deleted: every talk, the streak and
   * the avatar colour stay saved on this laptop, and "Log in" brings them all
   * back. "Switch learner" is the same, opening on the learner picker.
   */
  async function handleLogOut(start: ObStep = "welcome") {
    await run(async () => {
      learnerEdits.current += 1;
      signIns.current += 1;
      analytics.event("logout");
      adopt(await bridge.logOut());
      setSession(null);
      setFinished(null);
      setAssessing(null);
      asked.current = null;
      setMovedOn(null);
      setCrossed(null);
      setAfterTalk(null);
      setTalkPet(null);
      setGrowing(null);
      setIntroduce(null);
      setOwed([]);
      setGoalSheet(null);
      setGoalPage(null);
      setOnboardingStart(start);
      setScreen("onboarding");
    });
  }

  /**
   * The avatar changes the moment a swatch is pressed, with no veil over the
   * profile, and the backend saves it behind that. If the save is refused,
   * the avatar goes back to the colour that is actually saved — unless a
   * newer press has already replaced it — and the toast says why.
   */
  function handleAvatarColor(color: string) {
    if (!snapshot?.learner) return;
    learnerEdits.current += 1;
    setSnapshot((current) => withAvatarColor(current, color));
    bridge
      .saveAvatarColor(color)
      .then((saved) => {
        savedAvatarColor.current = saved.avatar_color ?? null;
      })
      .catch((reason: unknown) => {
        setSnapshot((current) =>
          current?.learner?.avatar_color === color
            ? withAvatarColor(current, savedAvatarColor.current)
            : current,
        );
        setError(errorMessage(reason));
      });
  }

  /** A snapshot straight from the backend, which is also the last word on
   * which avatar colour is saved. A learner arriving without an avatar, new
   * or never given one, is given one. */
  function adopt(fresh: AppSnapshot) {
    savedAvatarColor.current = fresh.learner?.avatar_color ?? null;
    setSnapshot(fresh);
    void giveAvatar(fresh);
  }

  // Nobody gets in until Ella can talk: a name typed or a talk started before
  // then would only meet "Ella is still downloading". The screen stands in
  // front of everything, onboarding and home alike, from the first frame
  // until setup says ready — one element throughout, so nothing behind it
  // ever flashes and its Ella only arrives once.
  if (gated || !snapshot) {
    const saved = snapshot?.learner ?? snapshot?.saved_learner ?? null;
    return (
      <>
        <SetupScreen
          setup={setup.state}
          booted={snapshot !== null}
          bootError={snapshot ? null : error}
          learnerName={saved?.name ?? null}
          retrying={setup.retrying}
          onRetry={setup.retry}
          onOpen={() => setOpened(true)}
        />
        {updateToast}
      </>
    );
  }

  const avatar = avatarFor(snapshot.learner);

  if (screen === "miccheck") {
    return (
      <>
        <MicRecheck onExit={() => setScreen("profile")} />
        {updateToast}
      </>
    );
  }

  if (screen === "pin") {
    return (
      <>
        <PinChange
          busy={busy}
          error={error}
          onChosen={async (pin, current) => {
            const kept = await handleSetPin(pin, current);
            if (kept) setScreen("profile");
            return kept;
          }}
          onExit={() => {
            setError(null);
            setScreen("profile");
          }}
        />
        {updateToast}
        {busy && <BusyVeil />}
      </>
    );
  }

  if (screen === "onboarding") {
    return (
      <>
        <OnboardingFlow
          busy={busy}
          error={error}
          savedLearner={snapshot.saved_learner ?? null}
          profiles={snapshot.profiles ?? []}
          initialStep={onboardingStart}
          onSaveLearner={handleSaveLearner}
          onLogIn={handleLogIn}
          onSwitchProfile={handleSwitchProfile}
          onSetPin={handleSetPin}
          onPlacementRead={() => void refreshSnapshot()}
          onPlacementDone={handlePlacementDone}
          onDone={handleSignedIn}
          introAnswers={snapshot.onboarding_answers ?? null}
          onSpeakIntro={bridge.speakIntro?.bind(bridge)}
          onKeepIntroAnswer={bridge.keepOnboardingAnswer?.bind(bridge)}
        />
        {updateToast}
        {busy && <BusyVeil />}
      </>
    );
  }

  if (screen === "goal" && goalPage) {
    return (
      <>
        <StreakGoalPage choices={goalPage} onDone={leaveGoalPage} />
        {updateToast}
      </>
    );
  }

  // Signed in without a PIN: from before PINs, or an onboarding that stopped
  // before its PIN step. Nothing else opens until they choose one.
  if (pinGated && snapshot.learner) {
    return (
      <>
        <PinGate
          name={snapshot.learner.name}
          busy={busy}
          error={error}
          onChosen={(pin) => handleSetPin(pin)}
          onSwitch={() => void handleLogOut("welcome-back")}
        />
        {updateToast}
        {busy && <BusyVeil />}
      </>
    );
  }

  const nav = NAV_FOR[screen];
  const immersive = screen === "talk" || screen === "placement" || screen === "summary" || screen === "step";
  const openLevels = () => setScreen("levels");
  // My words has the learner's words and they have not opened it to see
  // them, on this laptop: Profile's card and the sidebar's row say so, as
  // Mobile's Home arrow and Profile card do.
  const wordsNew = hasWords(snapshot.words) && !wordsSeen(learnerKey(snapshot));

  return (
    <div className={`shell ${immersive ? "shell--immersive" : ""}`.trim()}>
      {nav !== undefined && (
        <Sidebar
          active={nav}
          profileActive={screen === "profile" || screen === "levels" || screen === "words"}
          wordsNew={wordsNew}
          learnerName={snapshot.learner?.name ?? "friend"}
          streakDays={streak(snapshot.progress).days}
          xp={snapshot.progress.xp}
          avatar={avatar}
          onNavigate={setScreen}
          onProfile={() => setScreen("profile")}
          islandMap={Boolean(snapshot.path)}
        />
      )}
      <main className="stage">
        {screen === "home" && (
          <HomeScreen
            snapshot={snapshot}
            busy={busy}
            mood={finished && finished.topicId !== "placement" ? "happy" : "eager"}
            onStart={(topic) => throughEllaFirst(topic.label, () => void handleStart(topic))}
            onLesson={() => void handleLesson()}
            onWord={() => void handleWord()}
            onNews={() => void handleNews()}
            onGuess={() => void handleGuess()}
            onChain={() => void handleChain()}
            onResume={(sessionId) => void handleResume(sessionId)}
            onLevels={openLevels}
            onAllTopics={() => setScreen("topics")}
            onLevelCheck={() => openLevelCheck(true)}
            onIslands={() => setScreen("islands")}
            onQuests={tapQuests}
            onFriends={bridge.petPage ? () => setScreen("pets") : undefined}
            onPickGoal={bridge.setStreakGoal ? () => setGoalSheet({ asked: false }) : undefined}
            onShells={
              // Mobile's `openShells`: the Shop, where shells are spent; or,
              // before the learner has a friend, Friends, to meet Taru.
              bridge.petPage && bridge.buyForPet && bridge.wearOnPet
                ? () => {
                    if (!snapshot.pet) return setScreen("pets");
                    setShopBack("home");
                    setScreen("shop");
                  }
                : undefined
            }
          />
        )}
        {screen === "pets" && snapshot.path && bridge.petPage && bridge.choosePet && (
          <PetScreen
            load={bridge.petPage}
            choose={bridge.choosePet}
            introduce={introduce ?? undefined}
            onBack={() => {
              setIntroduce(null);
              setScreen("home");
            }}
            onChanged={() => void refreshSnapshot()}
            onNextStep={() => {
              if (snapshot.lesson) void handleLesson();
              else setScreen("home");
            }}
            onShop={
              bridge.buyForPet && bridge.wearOnPet
                ? () => {
                    setShopBack("pets");
                    setScreen("shop");
                  }
                : undefined
            }
          />
        )}
        {screen === "shop" && snapshot.path && bridge.petPage && bridge.buyForPet && bridge.wearOnPet && (
          <ShopScreen
            load={bridge.petPage}
            buy={bridge.buyForPet}
            wear={bridge.wearOnPet}
            onBack={() => setScreen(shopBack)}
            onMeet={() => setScreen("pets")}
            onChanged={() => void refreshSnapshot()}
          />
        )}
        {screen === "islands" && snapshot.path && (
          <IslandMapScreen
            path={withStep(snapshot.path, snapshot.lesson)}
            busy={busy}
            onLesson={() => void handleLesson()}
            onTalk={() => throughEllaFirst(topicLabel(null), () => void handleStartTopic(null))}
            onWord={() => void handleWord()}
            wordToday={Boolean(snapshot.word)}
            onNews={() => void handleNews()}
            newsToday={Boolean(snapshot.news)}
            onGuess={() => void handleGuess()}
            onChain={() => void handleChain()}
            avatar={avatar}
            pet={snapshot.pet}
            arrival={crossed && !crossed.played ? crossed.crossing : null}
            onArrived={() => setCrossed((current) => current && { ...current, played: true })}
            onPlayed={() => setCrossed((current) => current && { ...current, landed: true })}
            quests={snapshot.quests}
            onQuests={tapQuests}
          />
        )}
        {screen === "topics" && (
          <TopicsScreen
            topics={snapshot.topics}
            busy={busy}
            onBack={() => setScreen("home")}
            onStart={(topic) => throughEllaFirst(topic.label, () => void handleStart(topic))}
          />
        )}
        {screen === "cast" && (
          <CastScreen
            learner={snapshot.learner}
            lesson={snapshot.lesson ?? null}
            talksToLesson={snapshot.talks_to_lesson ?? null}
            busy={busy}
            onStartGoal={(goal, partner) =>
              throughEllaFirst(partnerName(partner) ?? goal.title, () => void handleStartGoal(goal, partner))
            }
            onLesson={() => void handleLesson()}
          />
        )}
        {screen === "profile" && (
          <ProfileScreen
            snapshot={snapshot}
            avatar={avatar}
            busy={busy}
            onSave={handleSaveLearner}
            onAvatarColor={handleAvatarColor}
            onMicCheck={() => setScreen("miccheck")}
            onLevels={openLevels}
            onLogOut={() => void handleLogOut()}
            onSwitchLearner={() => void handleLogOut("welcome-back")}
            onChangePin={() => {
              setError(null);
              setScreen("pin");
            }}
            onBadgeStart={handleBadgeStart}
            wordsNew={wordsNew}
            onWords={() => setScreen("words")}
          />
        )}
        {screen === "words" && (
          <WordsScreen
            words={snapshot.words ?? null}
            builder={snapshot.word_builder ?? null}
            onBack={() => setScreen("profile")}
            onSeen={handleWordsSeen}
          />
        )}
        {screen === "levels" && (
          <LevelsScreen
            snapshot={snapshot}
            avatar={avatar}
            busy={busy}
            onBack={() => setScreen("profile")}
            // Today's talk, which is Ella's lesson once she has one ready.
            onPractise={() =>
              snapshot.lesson
                ? void handleLesson()
                : throughEllaFirst(topicLabel(null), () => void handleStartTopic(null))
            }
            onFindLevel={() => openPlacement("levels")}
            onBadgeStart={handleBadgeStart}
          />
        )}
        {screen === "placement" && (
          <PlacementTalk
            greetName={snapshot.learner?.name ?? "friend"}
            recheck={levelCheck !== null}
            startImmediately={levelCheck?.startImmediately ?? false}
            onRead={(sessionId) => {
              void refreshSnapshot();
              // A placement chat can cross an island too: its toast says so.
              askCrossing(sessionId, signIns.current);
            }}
            onDone={(placed) => {
              // Placed, the new level is the next thing to see; skipped, back
              // to where they asked for it.
              setScreen(placed ? "home" : placementBack);
              void refreshSnapshot();
            }}
          />
        )}
        {screen === "talk" && session && (
          <TalkScreen
            key={session.id}
            session={session}
            // A placement chat left open and picked up again from Home.
            variant={session.topic_id === "placement" ? "placement" : "talk"}
            partner={
              chorePartner(session.topic_id) ??
              (topicPartner?.sessionId === session.id ? topicPartner.partner : null)
            }
            onSessionChange={setSession}
            onClosing={(closing) => assessOnce(closing.session_id)}
            onComplete={handleComplete}
          />
        )}
        {screen === "step" && step && (
          <LessonStepScreen
            key={step.skill}
            step={step}
            // The step stays on screen until the lesson opens over it, so a
            // lesson that cannot start leaves its end, not an empty screen.
            onLesson={() => void lessonFromStep()}
            busy={busy}
            onLeave={() => {
              setStep(null);
              setScreen("home");
              void refreshSnapshot();
            }}
            onKept={() => void refreshSnapshot()}
          />
        )}
        {screen === "summary" && finished && summary && (
          <SummaryScreen
            key={summary.session_id}
            summary={summary}
            assessment={assessing?.sessionId === summary.session_id ? assessing.result : null}
            fixPending={assessing?.sessionId === summary.session_id && !assessing.settled}
            assessError={assessing?.sessionId === summary.session_id ? assessing.error : null}
            before={finished.before}
            badgesEarned={newlyEarned(
              { ...snapshot, progress: finished.before, standing: finished.beforeStanding },
              snapshot,
            )}
            learnerName={snapshot.learner?.name ?? "friend"}
            standing={snapshot.standing ?? null}
            nextTopic={nextTopicLabel(snapshot, finished.topicId)}
            onRetry={() => assess(summary.session_id)}
            onCelebrated={() =>
              setMovedOn((current) => (current?.session_id === summary.session_id ? null : current))
            }
            onDone={() => {
              // A recap that says to ask for a goal hands the ask to Home;
              // the pet's growing, and the friend after it, come first.
              if (snapshot.streak_goal?.ask) askForGoal(snapshot.streak_goal);
              leaveRecap(summary.session_id, () => setScreen("home"));
            }}
            onTryAgain={(choreId) =>
              leaveRecap(summary.session_id, () =>
                throughEllaFirst(partnerName(chorePartner(choreId)) ?? "this talk", () => void handleStartChore(choreId)),
              )
            }
            onLevels={() => leaveRecapFor(summary.session_id, openLevels)}
            crossing={crossed?.sessionId === summary.session_id ? crossed.crossing : null}
            quests={afterTalk?.sessionId === summary.session_id ? afterTalk.quests : null}
            talkPet={talkPet?.sessionId === summary.session_id ? talkPet.pet : null}
            streakGoal={snapshot.streak_goal}
            onIslands={snapshot.path ? () => leaveRecapFor(summary.session_id, () => setScreen("islands")) : undefined}
          />
        )}
      </main>
      {/* One talk can finish a step and cross an island: its toasts stand one
          over the other, so neither hides the other. */}
      <div className="moved-on-toasts">
        {movedOn && !(screen === "summary" && summary?.session_id === movedOn.session_id) && (
          <MovedOnToast
            assessment={movedOn}
            onLevels={() => {
              setMovedOn(null);
              openLevels();
            }}
            onClose={() => setMovedOn(null)}
          />
        )}
        {crossed && !crossed.seen && !crossingOnRecap && (
          <IslandCrossedToast
            crossing={crossed.crossing}
            onMap={
              snapshot.path
                ? () => {
                    setCrossed((current) => current && { ...current, seen: true });
                    setScreen("islands");
                  }
                : undefined
            }
            onClose={() => setCrossed((current) => current && { ...current, seen: true })}
          />
        )}
      </div>
      {questsOpen && snapshot.quests && (
        <QuestsSheet
          quests={snapshot.quests}
          onClose={() => setQuestsOpen(false)}
          onStart={startTodaysTalk}
          onOpenChest={openQuestChest}
          onMode={questMode}
        />
      )}
      {chestOpening && <ChestCelebration opening={chestOpening} onDone={() => setChestOpening(null)} />}
      {goalSheet &&
        snapshot.streak_goal &&
        (snapshot.streak_goal.choices?.length ?? 0) > 0 &&
        (screen === "home" || screen === "cast") &&
        !questsOpen &&
        !chestOpening &&
        !nudge &&
        !growing && (
          <StreakGoalSheet
            standing={snapshot.streak_goal}
            asked={goalSheet.asked}
            onSet={setStreakGoal}
            onNotNow={() => void setStreakGoal(0).catch(() => undefined)}
            onClose={() => setGoalSheet(null)}
          />
        )}
      {growing && (
        <PetGrew
          growing={growing.growing}
          wears={snapshot.pet?.wears}
          onDone={() => {
            const then = growing.then;
            setGrowing(null);
            then();
          }}
        />
      )}
      {nudge && snapshot.lesson && (
        <LessonNudge
          lesson={snapshot.lesson}
          instead={nudge.instead}
          busy={busy}
          onLesson={() => {
            setNudge(null);
            void handleLesson();
          }}
          onContinue={() => {
            setNudge(null);
            nudge.go();
          }}
          onClose={() => setNudge(null)}
        />
      )}
      {updateToast}
      {busy && <BusyVeil />}
      {error && <Toast message={error} onClose={() => setError(null)} />}
    </div>
  );
}

/** The snapshot with the signed-in learner's avatar colour changed, both
 * where it is drawn and on the welcome back and learner picker that greet
 * them after a log out. Signed out, there is nobody whose colour it could be. */
function withAvatarColor(current: AppSnapshot | null, color: string | null): AppSnapshot | null {
  if (!current?.learner) return current;
  return {
    ...current,
    learner: { ...current.learner, avatar_color: color },
    saved_learner: { name: current.learner.name, avatar_color: color },
    profiles: current.profiles?.map((entry) => (entry.active ? { ...entry, avatar_color: color } : entry)),
  };
}

/** The list entry a just-finished conversation leaves on the home screen. */
function listItemFor(result: SessionSummary, topicId: string, startedAt?: string) {
  return {
    id: result.session_id,
    topic_id: topicId,
    topic_label: result.topic_label,
    status: "complete" as const,
    started_at: startedAt ?? new Date().toISOString(),
    message_count: result.turns * 2 + 1,
  };
}

/**
 * A new version downloading behind the app, in the corner and out of the way,
 * and, once, what the version just installed brought. "What's new" opens the
 * version's notes, written for the learner (shared/whats-new.json).
 */
function UpdateToast({
  progress,
  onRestart,
  onDismiss,
}: {
  progress: UpdateProgress | null;
  onRestart?: () => void;
  onDismiss: () => void;
}) {
  const [notesOpen, setNotesOpen] = useState(false);
  if (!progress) return null;

  const ready = progress.stage === "ready";
  const updated = progress.stage === "updated";
  const notes = progress.notes ?? [];
  const percent =
    progress.totalBytes > 0
      ? Math.min(100, Math.round((progress.downloadedBytes / progress.totalBytes) * 100))
      : null;
  const detail = updated
    ? `Version ${progress.version}`
    : ready
      ? installExitsTheApp()
        ? "Installs when you close Ella"
        : "Starts next time you open Ella"
      : percent !== null
        ? `Version ${progress.version} — ${percent}%`
        : `Version ${progress.version}`;

  return (
    <div className="update-toast" aria-live="polite">
      {ready || updated ? (
        <CircleCheck className="update-toast__icon" size={20} aria-hidden="true" />
      ) : (
        <LoaderCircle className="update-toast__icon spin" size={20} aria-hidden="true" />
      )}
      <div className="setup-strip__text">
        <strong>{updated ? "Ella is updated" : ready ? "Update ready" : "Updating Ella"}</strong>
        <span>{detail}</span>
        {notes.length > 0 && (
          <button
            className="update-toast__whats-new"
            aria-expanded={notesOpen}
            onClick={() => setNotesOpen((open) => !open)}
          >
            {notesOpen ? "Hide what’s new" : "What’s new"}
          </button>
        )}
      </div>
      {ready || updated ? (
        <>
          {ready && onRestart && (
            <button className="update-toast__restart" onClick={onRestart}>
              Restart
            </button>
          )}
          <button className="update-toast__dismiss" onClick={onDismiss} aria-label="Dismiss">
            <X size={14} />
          </button>
        </>
      ) : (
        percent !== null && (
          <div className="setup-strip__bar" role="progressbar" aria-valuenow={percent}>
            <span style={{ width: `${percent}%` }} />
          </div>
        )
      )}
      {notesOpen && notes.length > 0 && (
        <ul className="update-toast__notes" aria-label={`What’s new in version ${progress.version}`}>
          {notes.map((note) => (
            <li key={note}>{note}</li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** Ella is loading her model again after resting in the tray. */
function WakingVeil({ failed, retrying, onRetry }: { failed: boolean; retrying: boolean; onRetry: () => void }) {
  return (
    <div className="veil" role="status" aria-live="polite">
      {failed ? (
        <>
          <span>Ella could not wake up.</span>
          <button className="veil__retry" onClick={onRetry} disabled={retrying}>
            Try again
          </button>
        </>
      ) : (
        <>
          <LoaderCircle className="spin" aria-hidden="true" />
          <span>Ella is waking up…</span>
        </>
      )}
    </div>
  );
}

function BusyVeil() {
  return (
    <div className="veil" aria-live="polite">
      <LoaderCircle className="spin" aria-hidden="true" />
      <span>One moment…</span>
    </div>
  );
}

/**
 * A talk finished a step or a level after the learner had already left its
 * summary — the model was still reading the talk. They hear about it anyway,
 * where they are, as Ella Mobile celebrates a late move on Home.
 */
function MovedOnToast({
  assessment,
  onLevels,
  onClose,
}: {
  assessment: Assessment;
  onLevels: () => void;
  onClose: () => void;
}) {
  const { standing } = assessment;
  const level = assessment.advanced === "level";
  return (
    <div className={`moved-on-toast ladder-${levelTone(standing.level_number)}`} role="status">
      <span className="moved-on__badge moved-on__badge--small" aria-hidden="true">
        {level ? standing.level_number : "✓"}
      </span>
      <span className="moved-on-toast__text">
        <strong className="display">{level ? "Level up!" : "Step complete!"}</strong>
        <span>
          {level
            ? `You’ve reached ${standing.level_name}.`
            : `On to Step ${standing.step} of ${standing.level_name}.`}
        </span>
      </span>
      <button className="btn btn--quiet btn--compact" onClick={onLevels}>
        See levels
      </button>
      <button className="moved-on-toast__close" onClick={onClose} aria-label="Dismiss">
        <X size={16} />
      </button>
    </div>
  );
}

/**
 * A talk crossed an island where its recap could not show it: the learner
 * had left the recap before the crossing came, or the talk was a placement
 * chat, which has none. They hear about it where they are, in the island's
 * own colours, as its pill in the recap has them.
 */
function IslandCrossedToast({
  crossing,
  onMap,
  onClose,
}: {
  crossing: IslandCrossing;
  onMap?: () => void;
  onClose: () => void;
}) {
  const look = lookOf(crossing.island, crossing.name);
  return (
    <div
      className="moved-on-toast"
      role="status"
      data-testid="island-crossed-toast"
      style={{ "--lv": look.color, "--lv-deep": look.deep, "--lv-tint": look.tile } as CSSProperties}
    >
      <span className="moved-on__badge moved-on__badge--small" aria-hidden="true">
        ✓
      </span>
      <span className="moved-on-toast__text">
        <strong className="display">{crossingTitle(crossing)}</strong>
        <span>{crossing.lap !== undefined ? `${crossing.name} · Lap ${crossing.lap}` : crossing.name}</span>
      </span>
      {onMap && (
        <button className="btn btn--quiet btn--compact" onClick={onMap}>
          See the map
        </button>
      )}
      <button className="moved-on-toast__close" onClick={onClose} aria-label="Dismiss">
        <X size={16} />
      </button>
    </div>
  );
}

function Toast({ message, onClose }: { message: string; onClose: () => void }) {
  return (
    <div className="toast" role="alert">
      <span>{message}</span>
      <button onClick={onClose} aria-label="Dismiss">
        <X size={16} />
      </button>
    </div>
  );
}

function errorMessage(reason: unknown): string {
  if (typeof reason === "string") return reason;
  if (reason instanceof Error) return reason.message;
  return "Something unexpected happened. Please try again.";
}
