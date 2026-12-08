import { useEffect, useRef, useState } from "react";
import { LoaderCircle } from "lucide-react";
import { EllaMascot, LearnerAvatar, VoiceMeter } from "./EllaMascot";
import { MicGlyph } from "./HomeScreen";
import { PlacementTalk } from "./PlacementTalk";
import { avatarColorFor } from "../lib/avatar";
import { createVoiceCapture } from "../lib/speech";
import type { LearnerProfile, ProfileEntry } from "../types";

/** `welcome-back` is Log in's own step, off to the side of the five in order:
 * the learner picker, or with one learner saved, Ella greeting them. */
export type ObStep = "welcome" | "welcome-back" | "name" | "age" | "miccheck" | "placement";

const ORDER: ObStep[] = ["welcome", "name", "age", "miccheck", "placement"];
/** The dots track the four steps after the welcome screen. */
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
  onPlacementRead,
  onDone,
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
  /** Signs the saved learner back in; resolves false when that was refused. */
  onLogIn: () => Promise<boolean>;
  /** The learner picker: opens that learner and signs them in; resolves
   * false when that was refused. */
  onSwitchProfile: (id: string) => Promise<boolean>;
  /** The placement's level has been read — possibly after the learner
   * skipped past the wait for it. */
  onPlacementRead: () => void;
  /** Onboarding is over: the placement found a level or was skipped, or a
   * returning learner logged in. */
  onDone: () => void;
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

  const index = Math.max(0, ORDER.indexOf(step));
  const next = () => setStep(ORDER[Math.min(index + 1, ORDER.length - 1)]);
  const back = () => setStep(ORDER[Math.max(index - 1, 0)]);

  const greetName = name.trim() || "dost";
  const isForm = step === "name" || step === "age" || step === "miccheck";

  async function submitName() {
    if (!returning) {
      next();
      return;
    }
    if (await onSaveLearner(name, null, false)) onDone();
  }

  async function comeBack() {
    if (await onLogIn()) onDone();
  }

  /**
   * The learner is saved here rather than at the end, because the placement
   * talk that follows is a real conversation and the backend will not start a
   * session for someone it does not know yet.
   */
  async function submitAge() {
    if (await onSaveLearner(name, age ? Number(age) : null, adding)) {
      setAdding(false);
      next();
    }
  }

  async function pick(id: string) {
    if (await onSwitchProfile(id)) onDone();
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
            onLogIn={() => void (profiles[0].active && savedLearner ? comeBack() : pick(profiles[0].id))}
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
            onPick={(id) => void pick(id)}
            onAdd={() => startNew("name")}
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
      {(step === "name" || step === "miccheck") && (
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
      {step === "miccheck" && <MicCheckStep onNext={next} />}
      {step === "placement" && (
        <PlacementTalk greetName={greetName} onRead={onPlacementRead} onDone={onDone} />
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
 * pick. Ella greets them in their own colour, and one press takes them back
 * to everything they left. Somebody else can add themselves from here.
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
        <LearnerAvatar color={avatarColorFor(learner)} size="lg" />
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

/**
 * Log in on a laptop shared by several learners: each one's blob in their own
 * colour, and a press takes that learner back to their own talks, streak and
 * level. The last tile adds somebody new.
 */
function LearnerPicker({
  profiles,
  busy,
  onPick,
  onAdd,
}: {
  profiles: ProfileEntry[];
  busy: boolean;
  onPick: (id: string) => void;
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
              <button className="learner-picker__card" disabled={busy} onClick={() => onPick(profile.id)}>
                <LearnerAvatar color={avatarColorFor(profile)} size="lg" />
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
