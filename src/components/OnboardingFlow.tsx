import { useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import { LoaderCircle } from "lucide-react";
import { EllaMascot, VoiceMeter } from "./EllaMascot";
import { AvatarRising } from "./LearnerAvatar";
import { MicGlyph } from "./HomeScreen";
import { OnboardingIntro } from "./OnboardingIntro";
import { PinPad } from "./PinPad";
import { PlacementTalk } from "./PlacementTalk";
import { avatarFor } from "../lib/avatar";
import { createVoiceCapture } from "../lib/speech";
import type { IntroField, LearnerProfile, OnboardingAnswers, ProfileEntry, SpokenLine } from "../types";

/** `welcome-back` is Log in's own step, off to the side of the six in order:
 * the learner picker, or with one learner saved, Ella greeting them. From
 * there, `unlock` asks a learner with a PIN for it. In order, `pin` is where
 * a new learner chooses theirs. `intro`, Ella's introduction, is off to the
 * side too: with the island map on, between the PIN and the mic check, once. */
export type ObStep =
  | "welcome"
  | "welcome-back"
  | "unlock"
  | "name"
  | "age"
  | "pin"
  | "intro"
  | "miccheck"
  | "placement";

const ORDER: ObStep[] = ["welcome", "name", "age", "pin", "miccheck", "placement"];
/** The dots track the five steps after the welcome screen. */
const DOT_COUNT = ORDER.length - 1;

type MicState = "idle" | "requesting" | "listening" | "done" | "error";

export function OnboardingFlow({
  busy,
  error,
  savedLearner,
  profiles,
  initialStep = "welcome",
  onSaveLearner,
  onLogIn,
  onSwitchProfile,
  onSetPin,
  onPlacementRead,
  onPlacementDone,
  onDone,
  introAnswers,
  onSpeakIntro,
  onKeepIntroAnswer,
}: {
  busy: boolean;
  error: string | null;
  /** The learner open now, or null while nobody has been saved in it. */
  savedLearner: LearnerProfile | null;
  /** Every learner saved on this laptop, for the learner picker. */
  profiles: ProfileEntry[];
  /** Where the flow opens: Profile's "Switch learner" opens the picker. */
  initialStep?: ObStep;
  /** Persists the learner; resolves false when the backend rejected the name.
   * `asNew` saves them as a new learner beside those already saved, rather
   * than renaming the one open now. */
  onSaveLearner: (name: string, age: number | null, asNew: boolean) => Promise<boolean>;
  /** Signs the saved learner back in, with their PIN if they have one;
   * resolves false when that was refused. */
  onLogIn: (pin?: string) => Promise<boolean>;
  /** The learner picker: opens that learner and signs them in, with their
   * PIN if they have one; resolves false when that was refused. */
  onSwitchProfile: (id: string, pin?: string) => Promise<boolean>;
  /** Keeps the PIN the new learner chose; resolves false when refused. */
  onSetPin: (pin: string) => Promise<boolean>;
  /** The placement's level has been read — possibly after the learner
   * skipped past the wait for it. */
  onPlacementRead: () => void;
  /** Onboarding's own placement chat is over: it found a level or was
   * skipped. Onboarding is over with it. */
  onPlacementDone: () => void;
  /** Onboarding is over without its placement chat: a returning learner
   * logged in, or was picked. */
  onDone: () => void;
  /** What the new learner has answered in Ella's introduction; its being
   * there, with the island map on, is what shows the introduction. */
  introAnswers?: OnboardingAnswers | null;
  onSpeakIntro?: (page: number) => Promise<SpokenLine>;
  onKeepIntroAnswer?: (field: IntroField, value: string | null) => Promise<unknown>;
}) {
  const [step, setStep] = useState<ObStep>(
    initialStep === "welcome-back" && profiles.length === 0 ? "welcome" : initialStep,
  );
  const [name, setName] = useState("");
  const [age, setAge] = useState("");
  // "Log in" is for someone who has met Ella before: it collects the name and
  // goes straight in, skipping the age, mic check and placement talk.
  const [returning, setReturning] = useState(false);
  // Someone new is joining a laptop that already has learners: their first
  // save makes them a learner of their own, and later saves in this run (the
  // age step again, after going back) update that new learner.
  const [adding, setAdding] = useState(false);
  // The learner whose PIN the unlock step asks for, and whether Log in signs
  // them in (the learner open now) or the picker does.
  const [unlocking, setUnlocking] = useState<{ learner: ProfileEntry; logIn: boolean } | null>(null);
  // A PIN chosen in this run is only changed from the profile, with the old
  // one; going back past its step skips it.
  const [pinChosen, setPinChosen] = useState(false);
  // Ella's introduction is seen once: once through, both ways pass it by.
  const [introDone, setIntroDone] = useState(false);
  const introDue = Boolean(introAnswers && onKeepIntroAnswer) && !introDone;

  const index = Math.max(0, ORDER.indexOf(step));
  const next = () => setStep(ORDER[Math.min(index + 1, ORDER.length - 1)]);
  const back = () => {
    const previous = Math.max(index - 1, 0);
    setStep(ORDER[ORDER[previous] === "pin" && pinChosen ? previous - 1 : previous]);
  };

  const greetName = name.trim() || "dost";
  const isForm = step === "name" || step === "age" || step === "pin" || step === "miccheck";

  async function submitName() {
    if (!returning) {
      next();
      return;
    }
    if (await onSaveLearner(name, null, false)) onDone();
  }

  async function enter(learner: ProfileEntry, logIn: boolean, pin?: string) {
    if (await (logIn ? onLogIn(pin) : onSwitchProfile(learner.id, pin))) onDone();
  }

  /** A learner picked on the picker, or greeted on the welcome back: their
   * PIN first. A learner saved before PINs has none, goes straight in and
   * chooses one there. */
  function open(learner: ProfileEntry, logIn: boolean) {
    if (!learner.has_pin) {
      void enter(learner, logIn);
      return;
    }
    setUnlocking({ learner, logIn });
    setStep("unlock");
  }

  /**
   * The learner is saved here rather than at the end, because the placement
   * talk that follows is a real conversation and the backend will not start a
   * session for someone it does not know yet.
   */
  async function submitAge() {
    if (await onSaveLearner(name, age ? Number(age) : null, adding)) {
      setAdding(false);
      // A PIN chosen in this run is passed by, as going back passes it.
      if (pinChosen) setStep(introDue ? "intro" : "miccheck");
      else next();
    }
  }

  /** "Let's start", and "Add a learner" on the picker: onboarding for
   * somebody new, who must not take over a learner already saved. */
  function startNew(step: ObStep) {
    setReturning(false);
    setAdding(profiles.length > 0);
    setName("");
    setAge("");
    setStep(step);
  }

  return (
    <div className="ob" data-step={step}>
      {step === "welcome" && (
        <Welcome
          onStart={() => startNew("name")}
          onLogIn={() => {
            // Once anybody is saved, Log in is choosing who: the picker, or
            // with one learner, Ella greeting them with nothing to type. On a
            // laptop nobody has used yet it asks for a name and goes in.
            if (profiles.length > 0) {
              setStep("welcome-back");
              return;
            }
            setReturning(true);
            setStep("name");
          }}
        />
      )}

      {step === "welcome-back" && profiles.length === 1 && (
        <>
          <BackButton onClick={() => setStep("welcome")} />
          <CornerElla />
          <WelcomeBackStep
            learner={profiles[0]}
            busy={busy}
            onLogIn={() => open(profiles[0], profiles[0].active && Boolean(savedLearner))}
            onAdd={() => startNew("name")}
          />
        </>
      )}
      {step === "welcome-back" && profiles.length > 1 && (
        <>
          <BackButton onClick={() => setStep("welcome")} />
          <LearnerPicker
            profiles={profiles}
            busy={busy}
            onPick={(learner) => open(learner, false)}
            onAdd={() => startNew("name")}
          />
        </>
      )}
      {step === "unlock" && unlocking && (
        <>
          <BackButton onClick={() => setStep("welcome-back")} />
          <UnlockStep
            learner={unlocking.learner}
            busy={busy}
            onPin={(pin) => enter(unlocking.learner, unlocking.logIn, pin)}
          />
        </>
      )}

      {isForm && (
        <>
          <BackButton onClick={back} />
          <ol className="ob__dots" aria-label={`Step ${index} of ${DOT_COUNT}`}>
            {Array.from({ length: DOT_COUNT }, (_, dot) => (
              <li key={dot} className={dot === index - 1 ? "is-current" : dot < index - 1 ? "is-done" : ""} />
            ))}
          </ol>
        </>
      )}
      {/* The age step has its own, bigger Ella; the other two keep her in the
          corner, where she peeks up to say hello once there is a name. */}
      {(step === "name" || step === "pin" || step === "miccheck") && (
        <CornerElla greeting={step === "name" && name.trim() ? `Hi, ${greetName}!` : null} />
      )}

      {step === "name" && (
        <NameStep
          value={name}
          returning={returning}
          busy={busy}
          onChange={setName}
          onNext={() => void submitName()}
        />
      )}
      {step === "age" && (
        <AgeStep
          greetName={greetName}
          value={age}
          busy={busy}
          onChange={setAge}
          onNext={() => void submitAge()}
        />
      )}
      {step === "pin" && (
        <ChoosePin
          title="Choose your PIN"
          busy={busy}
          onChosen={async (pin) => {
            if (!(await onSetPin(pin))) return false;
            setPinChosen(true);
            if (introDue) setStep("intro");
            else next();
            return true;
          }}
        />
      )}
      {step === "intro" && onKeepIntroAnswer && (
        <OnboardingIntro
          name={name}
          answers={introAnswers}
          onSpeak={onSpeakIntro}
          onAnswer={onKeepIntroAnswer}
          // Back from her hello is the age step: the PIN, once chosen, is
          // changed only from the profile.
          onBack={() => setStep("age")}
          onDone={() => {
            setIntroDone(true);
            setStep("miccheck");
          }}
        />
      )}
      {step === "miccheck" && <MicCheckStep onNext={next} />}
      {step === "placement" && (
        <PlacementTalk greetName={greetName} onRead={onPlacementRead} onDone={onPlacementDone} />
      )}

      {error && <p className="ob__error inline-error">{error}</p>}
    </div>
  );
}

/**
 * The mic check again, opened from the profile's settings rather than as a
 * step of onboarding: same check, but it leads back to the profile.
 */
export function MicRecheck({ onExit }: { onExit: () => void }) {
  return (
    <div className="ob" data-step="miccheck">
      <BackButton onClick={onExit} />
      <CornerElla />
      <MicCheckStep onNext={onExit} doneLabel="Back to my profile" skipLabel="Not now" />
    </div>
  );
}

/**
 * A learner signed in without a PIN chooses one before anything else: one
 * saved before PINs, or one whose onboarding stopped before its PIN step.
 * Somebody else at the laptop can switch to themselves instead.
 */
export function PinGate({
  name,
  busy,
  error,
  onChosen,
  onSwitch,
}: {
  name: string;
  busy: boolean;
  error: string | null;
  onChosen: (pin: string) => Promise<boolean>;
  onSwitch: () => void;
}) {
  return (
    <div className="ob" data-step="pin">
      <CornerElla />
      <ChoosePin
        title={`Choose your PIN, ${name}`}
        sub="Every learner has a PIN now, so nobody else can open their talks. Choose 4 numbers that only you know."
        busy={busy}
        onChosen={onChosen}
      >
        <p className="ob-step__other">
          Not {name}?{" "}
          <button className="link-button" onClick={onSwitch} disabled={busy}>
            Switch learner
          </button>
        </p>
      </ChoosePin>
      {error && <p className="ob__error inline-error">{error}</p>}
    </div>
  );
}

/** "Change PIN", opened from the profile's settings: the PIN now, then the
 * new one twice. It leads back to the profile. */
export function PinChange({
  busy,
  error,
  onChosen,
  onExit,
}: {
  busy: boolean;
  error: string | null;
  onChosen: (pin: string, current?: string) => Promise<boolean>;
  onExit: () => void;
}) {
  return (
    <div className="ob" data-step="pin">
      <BackButton onClick={onExit} />
      <CornerElla />
      <ChoosePin change title="Choose a new PIN" busy={busy} onChosen={onChosen} />
      {error && <p className="ob__error inline-error">{error}</p>}
    </div>
  );
}

/**
 * Choosing a PIN: four numbers, then the same four again, so a slip of a
 * finger cannot lock a learner out. Changing one asks for the PIN it
 * replaces first. A PIN the backend refuses starts it over.
 */
function ChoosePin({
  title,
  sub = "4 numbers that only you know. Ella asks for them each time you come back, so nobody else can open your talks.",
  change = false,
  busy,
  onChosen,
  children,
}: {
  title: string;
  sub?: string;
  /** Changing a PIN: the one it replaces comes first. */
  change?: boolean;
  busy: boolean;
  /** Resolves false when the backend refused it. */
  onChosen: (pin: string, current?: string) => Promise<boolean>;
  children?: ReactNode;
}) {
  const [stage, setStage] = useState<"current" | "new" | "again">(change ? "current" : "new");
  const [current, setCurrent] = useState<string>();
  const [chosen, setChosen] = useState("");
  const [note, setNote] = useState<string | null>(null);

  async function take(pin: string) {
    setNote(null);
    if (stage === "current") {
      setCurrent(pin);
      setStage("new");
    } else if (stage === "new") {
      setChosen(pin);
      setStage("again");
    } else if (pin !== chosen) {
      setNote("Those two PINs were not the same. Choose one again.");
      setStage("new");
    } else if (!(await onChosen(pin, current))) {
      setStage(change ? "current" : "new");
    }
  }

  const heading = stage === "current" ? "Type the PIN you have now" : stage === "again" ? "Type it once more" : title;
  const hint =
    stage === "current" ? "Then you can choose a new one." : stage === "again" ? "So you know it is the one you meant." : sub;

  return (
    <div className="ob-step" data-screen="onboarding-choose-pin">
      <div className="ob-step__column">
        <h1 className="display ob-step__title">{heading}</h1>
        {note ? (
          <p className="ob-step__sub ob-step__sub--note" role="alert">
            {note}
          </p>
        ) : (
          <p className="ob-step__sub">{hint}</p>
        )}
        <PinPad key={stage} label={heading} busy={busy} onComplete={take} />
        {children}
      </div>
    </div>
  );
}

function BackButton({ onClick }: { onClick: () => void }) {
  return (
    <button className="ob__back" onClick={onClick} aria-label="Go back">
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path d="M15 5l-7 7 7 7" />
      </svg>
    </button>
  );
}

function CornerElla({ greeting = null }: { greeting?: string | null }) {
  return (
    <>
      {greeting && (
        <p className="ob-bubble" aria-hidden="true">
          {greeting}
        </p>
      )}
      <EllaMascot
        variant="corner"
        className={`ella--corner-ob ${greeting ? "is-peeking" : ""}`.trim()}
        decorative
      />
    </>
  );
}

function Welcome({ onStart, onLogIn }: { onStart: () => void; onLogIn: () => void }) {
  return (
    <div className="ob-welcome" data-screen="onboarding-welcome">
      <h1 className="display ob-welcome__title">Hi buddy!</h1>
      <EllaMascot className="ella--ob-welcome" variant="welcome" />
      <div className="ob-welcome__foot">
        <button className="btn btn--light ob-welcome__cta" onClick={onStart}>
          Let&rsquo;s start
        </button>
        <p className="ob-welcome__login">
          Already met Ella?{" "}
          <button className="link-button" onClick={onLogIn}>
            Log in
          </button>
        </p>
      </div>
    </div>
  );
}

function NameStep({
  value,
  returning,
  busy,
  onChange,
  onNext,
}: {
  value: string;
  returning: boolean;
  busy: boolean;
  onChange: (value: string) => void;
  onNext: () => void;
}) {
  const ready = value.trim().length >= 2 && !busy;
  return (
    <form
      className="ob-step"
      data-screen="onboarding-name"
      onSubmit={(event) => {
        event.preventDefault();
        if (ready) onNext();
      }}
    >
      <div className="ob-step__column">
        <h1 className="display ob-step__title">
          <label htmlFor="ob-name">
            {returning ? "Welcome back! What is your name?" : "What should Ella call you?"}
          </label>
        </h1>
        <input
          id="ob-name"
          className="ob-step__field"
          value={value}
          maxLength={40}
          autoFocus
          placeholder="Your name"
          onChange={(event) => onChange(event.target.value)}
        />
        <p className="ob-step__hint">
          {returning
            ? "Use the same name as before and Ella picks up where you left off."
            : "A nickname works too. This stays between you two."}
        </p>
        <button className="btn btn--violet btn--block ob-step__cta" disabled={!ready}>
          {returning ? "Take me in" : "Continue"}
        </button>
        <p className="ob-step__enter">or press Enter</p>
      </div>
    </form>
  );
}

/**
 * Log in on a laptop that knows one learner: there is no name to type or
 * pick. Their own avatar greets them, and one press, then their PIN, takes
 * them back to everything they left. Somebody else can add themselves from
 * here.
 */
function WelcomeBackStep({
  learner,
  busy,
  onLogIn,
  onAdd,
}: {
  learner: LearnerProfile;
  busy: boolean;
  onLogIn: () => void;
  onAdd: () => void;
}) {
  return (
    <div className="ob-step" data-screen="onboarding-welcome-back">
      <div className="ob-step__column">
        <AvatarRising avatar={avatarFor(learner)} size={92} />
        <h1 className="display ob-step__title ob-step__title--greeting">Welcome back, {learner.name}!</h1>
        <p className="ob-step__sub">Your talks and your streak are just as you left them.</p>
        {/* Focused, so Enter takes them in as it does on the other steps. */}
        <button className="btn btn--violet btn--block ob-step__cta" disabled={busy} autoFocus onClick={onLogIn}>
          Take me in
        </button>
        <p className="ob-step__other">
          Not {learner.name}?{" "}
          <button className="link-button" onClick={onAdd} disabled={busy}>
            Add a new learner
          </button>
        </p>
      </div>
    </div>
  );
}

/** A learner with a PIN, picked on the picker or greeted on the welcome
 * back: their own avatar, and their PIN to come in. */
function UnlockStep({
  learner,
  busy,
  onPin,
}: {
  learner: ProfileEntry;
  busy: boolean;
  onPin: (pin: string) => Promise<void>;
}) {
  return (
    <div className="ob-step" data-screen="onboarding-unlock">
      <div className="ob-step__column">
        <AvatarRising avatar={avatarFor(learner)} size={92} />
        <h1 className="display ob-step__title ob-step__title--greeting">Hi, {learner.name}!</h1>
        <p className="ob-step__sub">Type your PIN to open your talks.</p>
        <PinPad label={`${learner.name}’s PIN`} busy={busy} onComplete={onPin} />
      </div>
    </div>
  );
}

/**
 * Log in on a laptop shared by several learners: each one's own avatar, and
 * a press takes that learner back to their own talks, streak and level, once
 * they have typed their PIN. The last tile adds somebody new.
 */
function LearnerPicker({
  profiles,
  busy,
  onPick,
  onAdd,
}: {
  profiles: ProfileEntry[];
  busy: boolean;
  onPick: (learner: ProfileEntry) => void;
  onAdd: () => void;
}) {
  return (
    <div className="ob-step" data-screen="onboarding-pick-learner">
      <div className="ob-step__column learner-picker__column">
        <h1 className="display ob-step__title">Who&rsquo;s talking today?</h1>
        <p className="ob-step__sub">Everyone keeps their own talks, streak and level.</p>
        <ul className="learner-picker" aria-label="Learners on this laptop">
          {profiles.map((profile) => (
            <li key={profile.id}>
              <button className="learner-picker__card" disabled={busy} onClick={() => onPick(profile)}>
                <AvatarRising avatar={avatarFor(profile)} size={92} />
                <span className="learner-picker__name">{profile.name}</span>
              </button>
            </li>
          ))}
          <li>
            <button className="learner-picker__card learner-picker__card--add" disabled={busy} onClick={onAdd}>
              <span className="learner-picker__plus" aria-hidden="true">
                +
              </span>
              <span className="learner-picker__name">Add a learner</span>
            </button>
          </li>
        </ul>
      </div>
    </div>
  );
}

function AgeStep({
  greetName,
  value,
  busy,
  onChange,
  onNext,
}: {
  greetName: string;
  value: string;
  busy: boolean;
  onChange: (value: string) => void;
  onNext: () => void;
}) {
  const parsed = Number(value);
  const ready = value !== "" && parsed >= 3 && parsed <= 120 && !busy;
  return (
    <>
      {/* She stands up from the corner as soon as there is an age to react to. */}
      <EllaMascot
        variant="age"
        className={`ella--ob-age ${value ? "is-up" : ""}`.trim()}
        decorative
      />
      <form
        className="ob-step ob-step--top"
        data-screen="onboarding-age"
        onSubmit={(event) => {
          event.preventDefault();
          if (ready) onNext();
        }}
      >
        <div className="ob-step__column">
          <h1 className="display ob-step__title">
            <label htmlFor="ob-age">And how old are you, {greetName}?</label>
          </h1>
          <p className="ob-step__sub">Ella picks topics that fit your age.</p>
          <div className="ob-step__inline">
            <input
              id="ob-age"
              className="ob-step__field ob-step__field--short"
              value={value}
              inputMode="numeric"
              maxLength={3}
              autoFocus
              placeholder="Age"
              onChange={(event) => onChange(event.target.value.replace(/[^0-9]/g, ""))}
            />
            <button className="btn btn--violet ob-step__cta" disabled={!ready}>
              Continue
            </button>
          </div>
        </div>
      </form>
    </>
  );
}

const MIC_HINT: Record<MicState, string> = {
  idle: "Click, then say anything",
  requesting: "Opening your microphone…",
  listening: "Listening…",
  done: "All good! Ella hears you.",
  error: "Let’s try that once more",
};

/**
 * A real check, not a mimed one: it opens the microphone and watches the input
 * level, so "Ella hears you" only appears once she actually has.
 */
function MicCheckStep({
  onNext,
  doneLabel = "Start my first talk",
  skipLabel = "Skip this check",
}: {
  onNext: () => void;
  doneLabel?: string;
  skipLabel?: string;
}) {
  const [mic, setMic] = useState<MicState>("idle");
  const [level, setLevel] = useState(0);
  const [failed, setFailed] = useState<string | null>(null);
  const voice = useRef(createVoiceCapture());
  const heard = useRef(false);
  const active = useRef(false);
  const autoFinishTimer = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      active.current = false;
      if (autoFinishTimer.current !== null) window.clearTimeout(autoFinishTimer.current);
      void voice.current.cancel();
    };
  }, []);

  async function finishCheck(didHear = heard.current) {
    if (!active.current) return;
    active.current = false;
    if (autoFinishTimer.current !== null) window.clearTimeout(autoFinishTimer.current);
    autoFinishTimer.current = null;
    await voice.current.cancel().catch(() => undefined);
    setLevel(0);
    if (didHear) {
      setFailed(null);
      setMic("done");
      return;
    }
    setFailed("I didn’t hear anything. Check your input and click the mic to try again.");
    setMic("error");
  }

  async function tap() {
    if (mic === "done" || mic === "requesting") return;
    if (mic === "listening") {
      await finishCheck();
      return;
    }
    setFailed(null);
    heard.current = false;
    active.current = true;
    setMic("requesting");
    try {
      await voice.current.start(
        () => undefined,
        (value) => {
          setLevel(value);
          if (value > 0.06 && !heard.current) {
            heard.current = true;
            autoFinishTimer.current = window.setTimeout(() => void finishCheck(true), 1100);
          }
        },
      );
      if (active.current) setMic("listening");
    } catch (reason) {
      active.current = false;
      setLevel(0);
      setMic("error");
      setFailed(
        `I could not open the microphone (${message(reason).toLowerCase().replace(/\.$/, "")}). You can still talk to Ella by typing.`,
      );
    }
  }

  return (
    <div className="ob-step" data-screen="onboarding-miccheck">
      <div className="ob-step__column ob-step__column--wide">
        <h1 className="display ob-step__title">Quick mic check first.</h1>
        <p className="ob-step__sub">
          Ella wants to hear you loud and clear before your first talk. Say anything!
        </p>

        <div className={`ob-mic-wrap is-${mic}`} data-mic-state={mic}>
          <button
            className={`ob-mic is-${mic}`}
            onClick={() => void tap()}
            disabled={mic === "requesting" || mic === "done"}
            aria-pressed={mic === "listening"}
            aria-label={
              mic === "requesting"
                ? "Opening the microphone"
                : mic === "listening"
                  ? "Stop the mic check"
                  : mic === "done"
                    ? "Microphone check complete"
                    : mic === "error"
                      ? "Try the mic check again"
                      : "Start the mic check"
            }
          >
            {mic === "requesting" ? (
              <LoaderCircle className="spin ob-mic__loader" aria-hidden="true" />
            ) : mic === "done" ? (
              <svg className="ob-mic__check" viewBox="0 0 24 24" aria-hidden="true">
                <path d="M20 6L9 17L4 12" />
              </svg>
            ) : (
              <MicGlyph size={40} />
            )}
          </button>
        </div>

        <p className="ob-mic-hint" aria-live="polite">
          {MIC_HINT[mic]}
        </p>
        {mic === "listening" && <VoiceMeter level={level} />}
        {failed && <p className="inline-error ob-mic-error" role="alert">{failed}</p>}

        {mic === "done" ? (
          <button className="btn btn--green ob-mic-cta" onClick={onNext}>
            {doneLabel}
          </button>
        ) : (
          <button className="link-button link-button--muted ob-step__skip" onClick={onNext}>
            {skipLabel}
          </button>
        )}
      </div>
    </div>
  );
}

function message(reason: unknown): string {
  if (typeof reason === "string") return reason;
  if (reason instanceof Error) return reason.message;
  return "something went wrong";
}
