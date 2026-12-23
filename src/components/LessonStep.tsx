import { Check, LoaderCircle, Mic, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { bridge } from "../lib/bridge";
import { speakText } from "../lib/speech";
import type { LessonStep, StepQuestion } from "../types";
import { EllaMascot } from "./EllaMascot";

/** The blank in a question's text. */
const BLANK = "___";

/** What Ella says before the first question. */
export const STEP_INTRO = "Let's get ready for our lesson.";
/** What she says before a question missed earlier comes back. */
export const STEP_AGAIN = "Let's try this one again.";
/** What she says at the end. */
export const STEP_OUTRO = "Well done! Now you are ready for our lesson.";

/** Where the step is with the question it shows. */
type Phase =
  /** The answers are there to pick from. */
  | "asking"
  /** One is picked: Ella says whether it is right, and why. */
  | "marked"
  /** The last is picked, and the step's end is being kept. */
  | "keeping"
  /** It could not be kept: "Try again". */
  | "failed"
  /** The step is done. */
  | "done";

/** What Ella reads out once a question is answered right, as the backend's
 * `lesson_steps::spoken` has it: the sentence with the right answer in its
 * blank; with none, the answer where the question asks something, else the
 * sentence. Said by the browser's voice only where the app cannot speak. */
export function spokenOf(question: StepQuestion): string {
  const right = question.options[question.answer];
  if (question.text.includes(BLANK)) return question.text.replace(BLANK, right);
  return question.text.trimEnd().endsWith("?") ? right : question.text;
}

interface LessonStepProps {
  step: LessonStep;
  /** "Start the lesson", at the step's end. */
  onLesson: () => void;
  /** "Later" at the step's end, or "End" before it: Home, where the lesson
   * waits. Left before its end, nothing of the step is kept. */
  onLeave: () => void;
  /** The step is kept as done: Home's lesson now comes without it. */
  onKept: () => void;
  /** The app is busy, as while the lesson is being started: Enter and the
   * end's buttons do nothing, so a second press starts no second lesson. */
  busy?: boolean;
}

/**
 * Quick practice: the written step before one of Ella's lessons, Ella
 * Mobile's `LessonStepScreen` (#490). Its questions come one after another,
 * each answered by picking one of three answers on Ella. She says at once
 * whether it is right, and why either way; a right answer she reads out, the
 * sentence with it in its blank. A missed question comes back after the
 * others, again and again until it is answered right.
 *
 * Nothing is scored. Once every question has been answered right, the app is
 * told what was picked for each the first time, and the step is done; left
 * before that, by End, nothing is kept and it is theirs to do again. Its end
 * leads on to the lesson, or, by "Later", back to Home, where it waits.
 *
 * On a laptop the answers can be picked with 1, 2 and 3, and Enter moves on.
 */
export function LessonStepScreen({ step, onLesson, onLeave, onKept, busy = false }: LessonStepProps) {
  const count = step.questions.length;
  /** What was picked for each question the first time it was asked: what is
   * kept, and what the end counts. */
  const [picks, setPicks] = useState<(number | null)[]>(() => step.questions.map(() => null));
  /** The questions in the order they are asked, by their place in the step:
   * each once, and after them, each missed one again. */
  const [order, setOrder] = useState<number[]>(() => step.questions.map((_, index) => index));
  const [at, setAt] = useState(0);
  const [picked, setPicked] = useState<number | null>(null);
  const [phase, setPhase] = useState<Phase>("asking");
  const [speaking, setSpeaking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const stopSpeaking = useRef<(() => void) | null>(null);
  const reading = useRef(0);

  const index = order[at];
  const question = step.questions[index];
  const again = at >= count;
  const marked = phase !== "asking" && picked !== null;
  const right = picked === question.answer;
  const done = phase === "done";

  function hush() {
    reading.current += 1;
    stopSpeaking.current?.();
    stopSpeaking.current = null;
    setSpeaking(false);
  }

  useEffect(() => () => {
    reading.current += 1;
    stopSpeaking.current?.();
  }, []);

  /** Ella reads question `which` out with its right answer in it. Unread, the
   * answer is still on the card. */
  function readOut(which: number) {
    hush();
    const turn = reading.current;
    const line = spokenOf(step.questions[which]);
    setSpeaking(true);
    const play = (audio?: Parameters<typeof speakText>[1]) => {
      if (reading.current !== turn) return;
      const settle = () => {
        if (reading.current === turn) setSpeaking(false);
      };
      try {
        stopSpeaking.current = speakText(line, audio, { onEnd: settle, onError: settle });
      } catch {
        settle();
      }
    };
    if (!bridge.speakLessonStep) {
      play(null);
      return;
    }
    bridge
      .speakLessonStep(step.skill, which)
      .then((spoken) => play(spoken.audio ?? null))
      .catch(() => {
        if (reading.current === turn) setSpeaking(false);
      });
  }

  function pick(place: number) {
    if (phase !== "asking") return;
    const isRight = place === question.answer;
    setPicks((before) => before.map((each, i) => (i === index && each === null ? place : each)));
    setPicked(place);
    setPhase("marked");
    // Missed, it comes back after the others.
    if (!isRight) setOrder((before) => [...before, index]);
    if (isRight) readOut(index);
  }

  function next() {
    if (phase !== "marked") return;
    hush();
    if (at + 1 < order.length) {
      setAt(at + 1);
      setPicked(null);
      setPhase("asking");
    } else {
      void keep();
    }
  }

  /** The last answer is in: the step is done once the app has kept it. */
  async function keep() {
    setPhase("keeping");
    setError(null);
    const answers = picks.map((each) => (each === null ? "-" : String(each))).join("");
    try {
      const kept = bridge.keepLessonStep ? await bridge.keepLessonStep(step.skill, answers) : { done: true };
      if (!kept.done) throw new Error("Ella could not keep every answer.");
      setPhase("done");
      onKept();
    } catch (reason) {
      setPhase("failed");
      setError(reason instanceof Error ? reason.message : String(reason));
    }
  }

  function leave() {
    hush();
    onLeave();
  }

  function startLesson() {
    hush();
    onLesson();
  }

  // 1, 2 and 3 pick an answer; Enter moves on, and at the end starts the
  // lesson.
  const keys = useRef<(event: KeyboardEvent) => void>(() => {});
  keys.current = (event: KeyboardEvent) => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.repeat) return;
    if (phase === "asking" && /^[1-9]$/.test(event.key)) {
      const place = Number(event.key) - 1;
      if (place < question.options.length) {
        event.preventDefault();
        pick(place);
      }
      return;
    }
    if (event.key !== "Enter") return;
    // A focused button answers Enter by itself.
    if (document.activeElement instanceof HTMLButtonElement) return;
    if (phase === "marked") {
      event.preventDefault();
      next();
    } else if (phase === "done") {
      event.preventDefault();
      if (!busy) startLesson();
    }
  };
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => keys.current(event);
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const line = done
    ? STEP_OUTRO
    : marked
      ? `${right ? "Yes!" : "Not yet."} ${question.why}`.trim()
      : again
        ? `${STEP_AGAIN} ${step.ask}`
        : at === 0
          ? `${STEP_INTRO} ${step.ask}`
          : step.ask;

  return (
    <div className={`screen screen--talk screen--step${done ? " is-done" : ""}`} data-screen="step">
      <div className="talk-entry-frame" aria-hidden="true">
        <div className="talk-entry">
          <EllaMascot
            variant="conversation"
            className="ella--stage-talk"
            state={speaking ? "speaking" : "resting"}
            mood={done || (marked && right) ? "cheer" : "calm"}
            decorative
          />
        </div>
      </div>

      <header className="talk-head">
        <span className="pill pill--white step-chip">
          {step.title}
          <span className="talk-head__tag">{done ? "Done" : again ? "Again" : `${at + 1} of ${count}`}</span>
        </span>
        <button type="button" className="btn btn--quiet" onClick={leave}>
          End
        </button>
      </header>

      <div className="talk-stage step-stage">
        <div className="talk-copy step-copy">
          <p className="talk-prompt step-says" role="status" aria-live="polite">
            {line}
          </p>
          {done ? (
            <StepEnd step={step} picks={picks} />
          ) : (
            <QuestionCard question={question} picked={marked ? picked : null} />
          )}
        </div>
      </div>

      <div className="talk-controls step-controls">
        {phase === "asking" ? (
          <div className="step-answers" role="group" aria-label="Answers">
            {question.options.map((option, place) => (
              <button
                key={`${index}-${place}`}
                type="button"
                className="step-answer"
                onClick={() => pick(place)}
              >
                <span className="step-answer__key" aria-hidden="true">
                  {place + 1}
                </span>
                {option}
              </button>
            ))}
          </div>
        ) : phase === "done" ? (
          <div className="step-end-actions">
            <button type="button" className="btn btn--step" disabled={busy} onClick={startLesson}>
              <Mic size={18} aria-hidden="true" />
              Start the lesson
            </button>
            <button type="button" className="link-button step-later" disabled={busy} onClick={leave}>
              Later
            </button>
          </div>
        ) : (
          <div className="step-end-actions">
            {error && (
              <p className="step-caption" role="alert">
                {error}
              </p>
            )}
            <button
              type="button"
              className="btn btn--step"
              disabled={phase === "keeping"}
              onClick={() => (phase === "failed" ? void keep() : next())}
            >
              {phase === "keeping" && <LoaderCircle className="spin" size={18} aria-hidden="true" />}
              {phase === "failed" ? "Try again" : "Next"}
            </button>
          </div>
        )}
      </div>
    </div>
  );
}

/** A tick on green for a right answer, a cross on grey for one that was not. */
function Mark({ right }: { right: boolean }) {
  return (
    <span className={`step-mark ${right ? "is-right" : "is-missed"}`} aria-hidden="true">
      {right ? <Check size={14} strokeWidth={3} /> : <X size={13} strokeWidth={3} />}
    </span>
  );
}

/** A question's sentence: its blank drawn as one to fill, or, with `answer`,
 * holding the answer in green. */
function Sentence({ question, answer }: { question: StepQuestion; answer: string | null }) {
  const at = question.text.indexOf(BLANK);
  if (at < 0) return <>{question.text}</>;
  return (
    <>
      {question.text.slice(0, at)}
      {answer === null ? (
        <span className="step-blank" aria-label="blank" />
      ) : (
        <span className="step-filled">{answer}</span>
      )}
      {question.text.slice(at + BLANK.length)}
    </>
  );
}

/** A question's card. Once an answer is picked, the right one stands in the
 * blank, or under a question with none; a right pick gets a tick, and a
 * wrong one is named under it. */
function QuestionCard({ question, picked }: { question: StepQuestion; picked: number | null }) {
  const marked = picked !== null;
  const right = picked === question.answer;
  const answer = question.options[question.answer];
  const hasBlank = question.text.includes(BLANK);
  return (
    <div className="step-card">
      {marked && right && (
        <span className="step-card__tick">
          <Mark right />
        </span>
      )}
      <p className="step-card__sentence">
        <Sentence question={question} answer={marked ? answer : null} />
      </p>
      {marked && !hasBlank && <p className="step-card__answer">{answer}</p>}
      {marked && !right && (
        <p className="step-card__tapped">
          <Mark right={false} />
          You tapped: {question.options[picked]}
        </p>
      )}
    </div>
  );
}

/** The step's end: how many were right the first time, a mark for each
 * question, and each one missed again, with what was right in it. */
function StepEnd({ step, picks }: { step: LessonStep; picks: (number | null)[] }) {
  const rightAt = (i: number) => picks[i] === step.questions[i].answer;
  const right = step.questions.filter((_, i) => rightAt(i)).length;
  const missed = step.questions.filter((_, i) => !rightAt(i));
  return (
    <div className="step-card step-end">
      <div className="step-end__head">
        <span className="step-end__count">
          {right} of {step.questions.length}
        </span>
        <span className="step-end__marks" aria-hidden="true">
          {step.questions.map((question, i) => (
            <Mark key={question.text} right={rightAt(i)} />
          ))}
        </span>
      </div>
      {missed.length > 0 && (
        <>
          <hr className="step-end__rule" />
          <p className="step-end__label">Look again</p>
          {missed.map((question) => (
            <p key={question.text} className="step-end__solved">
              {question.text.includes(BLANK) ? (
                <Sentence question={question} answer={question.options[question.answer]} />
              ) : (
                <>
                  {question.text}{" "}
                  <span className="step-filled">{question.options[question.answer]}</span>
                </>
              )}
            </p>
          ))}
        </>
      )}
    </div>
  );
}
