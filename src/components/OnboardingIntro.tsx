// Ella's introduction in onboarding (Ella Mobile #747, `onboarding_intro.dart`
// and `_IntroStep`): after the PIN and before the mic check, Ella says who she
// is, four cards say what she does and how to use her, and three questions ask
// about the learner. None tests their English, and none repeats what the
// placement chat asks. Every line, choice and timing is Mobile's.
//
// What differs from Mobile: no Hindi under the lines, as the desktop has no
// Hindi to choose; and a laptop's window has room, so Ella steps aside only
// for the long list of languages, never for a card that would not fit.
import { useEffect, useRef, useState } from "react";
import { Clock3, MessageCircle, Mic, PenLine } from "lucide-react";
import type { ComponentType } from "react";
import { EllaMascot } from "./EllaMascot";
import { speakText } from "../lib/speech";
import type { IntroField, OnboardingAnswers, SpokenLine } from "../types";

/** The pages, in order: her hello, the four cards, the three questions. */
export const INTRO_PAGES = 8;

/** How long a card shows before the next comes by itself, unless tapped. */
export const INTRO_CARD_MS = 6500;
/** How long Ella's hello shows before the cards. */
export const INTRO_HELLO_MS = 5000;
/** The pause after a choice is tapped, so it is seen picked, before the next. */
export const INTRO_PICK_MS = 450;

/** What Ella says as she rises into view (`introHello`). */
export function introHello(name: string): string {
  const first = name.trim();
  return first ? `Hi ${first}! I'm Ella.` : "Hi! I'm Ella.";
}

export const INTRO_HELLO_LINE = "I'll help you speak English.";

type Card = { title: string; line: string; icon: ComponentType<{ size?: number; strokeWidth?: number }> };

/** The cards, pages 1 to 4 (`introCards`), each with Mobile's icon. */
export const INTRO_CARDS: Card[] = [
  { title: "I'm your English friend.", line: "We talk, just you and me. No class, no marks.", icon: MessageCircle },
  { title: "Tap the mic and speak.", line: "Say it your way. Mistakes are okay.", icon: Mic },
  {
    title: "Stuck somewhere? I'm here to help.",
    line: "You can type instead, or tap my line to see it in Hindi.",
    icon: PenLine,
  },
  { title: "A few minutes a day.", line: "Talk with me every day to keep your streak going.", icon: Clock3 },
];

type Question = { field: IntroField; question: string; choices: [string, string][] };

/** The questions, pages 5 to 7 (`introQuestions`), each choice's value and
 * label; the languages each in their own script too. */
export const INTRO_QUESTIONS: Question[] = [
  {
    field: "mother_tongue",
    question: "What is your mother tongue?",
    choices: [
      ["hindi", "Hindi · हिन्दी"],
      ["marathi", "Marathi · मराठी"],
      ["bengali", "Bengali · বাংলা"],
      ["gujarati", "Gujarati · ગુજરાતી"],
      ["punjabi", "Punjabi · ਪੰਜਾਬੀ"],
      ["tamil", "Tamil · தமிழ்"],
      ["telugu", "Telugu · తెలుగు"],
      ["kannada", "Kannada · ಕನ್ನಡ"],
      ["malayalam", "Malayalam · മലയാളം"],
      ["odia", "Odia · ଓଡ଼ିଆ"],
      ["other", "Another language"],
    ],
  },
  {
    field: "practice_time",
    question: "When do you want to practise English?",
    choices: [
      ["morning", "Morning"],
      ["afternoon", "Afternoon"],
      ["evening", "Evening"],
      ["night", "Night"],
    ],
  },
  {
    field: "daily_minutes",
    question: "How many minutes a day do you want to talk?",
    choices: [
      ["5", "5 minutes"],
      ["10", "10 minutes"],
      ["15", "15 minutes"],
      ["20", "20 minutes"],
    ],
  },
];

/** A list longer than this is laid out in two columns, with Ella aside (`_gridFrom`). */
const GRID_FROM = 6;

function lessMotion(): boolean {
  return typeof window !== "undefined" && window.matchMedia?.("(prefers-reduced-motion: reduce)").matches === true;
}

function picksOf(answers: OnboardingAnswers | null | undefined): Partial<Record<IntroField, string>> {
  const picks: Partial<Record<IntroField, string>> = {};
  if (answers?.mother_tongue) picks.mother_tongue = answers.mother_tongue;
  if (answers?.practice_time) picks.practice_time = answers.practice_time;
  if (answers?.daily_minutes != null) picks.daily_minutes = String(answers.daily_minutes);
  return picks;
}

/**
 * Words lighting up as Ella says them (`_SaidText`): the one she is on in
 * purple, those still to come faded. `from` is where this text's words start
 * in what she says; `at` the word she is on, or -1 when she is not saying it.
 */
function SaidText({ text, from = 0, at }: { text: string; from?: number; at: number }) {
  if (at < 0) return <>{text}</>;
  const words = text.split(" ");
  return (
    <>
      {words.map((word, index) => {
        const place = from + index;
        const state = place === at ? "is-now" : place > at ? "is-ahead" : "is-said";
        return (
          <span key={index} className={`intro-word ${state}`}>
            {word}
            {index < words.length - 1 ? " " : ""}
          </span>
        );
      })}
    </>
  );
}

/**
 * The introduction. `onBack` is Back from her hello; `onDone`, the last page
 * left. Each answer is kept as it is tapped, and Skip drops one given before.
 */
export function OnboardingIntro({
  name,
  answers,
  onSpeak,
  onAnswer,
  onBack,
  onDone,
}: {
  name: string;
  answers: OnboardingAnswers | null | undefined;
  onSpeak?: (page: number) => Promise<SpokenLine>;
  onAnswer: (field: IntroField, value: string | null) => Promise<unknown>;
  onBack: () => void;
  onDone: () => void;
}) {
  const [page, setPage] = useState(0);
  const [picks, setPicks] = useState(() => picksOf(answers));
  const [saying, setSaying] = useState(false);
  const [spoken, setSpoken] = useState(-1);
  const [timeUp, setTimeUp] = useState(false);
  const left = useRef(false);
  const still = lessMotion();
  // Read as each page shows, so a new function each render says nothing again.
  const speak = useRef(onSpeak);
  speak.current = onSpeak;

  const card = page >= 1 && page <= 4 ? INTRO_CARDS[page - 1] : null;
  const question = page >= 5 ? INTRO_QUESTIONS[page - 5] : null;
  const timed = page === 0 || card !== null;
  const pageMs = page === 0 ? INTRO_HELLO_MS : INTRO_CARD_MS;
  const long = (question?.choices.length ?? 0) > GRID_FROM;

  const next = () => {
    if (left.current) return;
    if (page + 1 < INTRO_PAGES) {
      setPage(page + 1);
      return;
    }
    left.current = true;
    onDone();
  };
  const nextNow = useRef(next);
  nextNow.current = next;

  const back = () => {
    if (left.current) return;
    if (page > 0) setPage(page - 1);
    else onBack();
  };

  // Each page: Ella says its line once, as it shows, the words lighting up as
  // she goes; a page left stops her. A line not begun by the time the page is
  // up is not waited for (Mobile's `speakIfReady`).
  useEffect(() => {
    setTimeUp(false);
    setSpoken(-1);
    const onSpeak = speak.current;
    if (!onSpeak) {
      setSaying(false);
      return undefined;
    }
    let current = true;
    let stop: (() => void) | null = null;
    let frame = 0;
    setSaying(false);
    const done = () => {
      if (!current) return;
      cancelAnimationFrame(frame);
      setSaying(false);
      setSpoken(-1);
    };
    onSpeak(page)
      .then((line) => {
        // No voice to say it with: the page shows, silent.
        if (!current || !line.audio) return;
        const words = line.speech_words ?? [];
        let started = 0;
        const follow = () => {
          const elapsed = performance.now() - started;
          let at = -1;
          for (let index = 0; index < words.length; index += 1) {
            if (words[index].start_ms <= elapsed) at = index;
          }
          setSpoken(at);
          frame = requestAnimationFrame(follow);
        };
        stop = speakText("", line.audio ?? null, {
          onStart: () => {
            // Only a line she has begun holds the page past its time.
            if (!current) return;
            setSaying(true);
            if (words.length === 0) return;
            started = performance.now();
            frame = requestAnimationFrame(follow);
          },
          onEnd: done,
          onError: done,
        });
      })
      .catch(done);
    return () => {
      current = false;
      cancelAnimationFrame(frame);
      stop?.();
    };
  }, [page]);

  // Her hello and each card go on by themselves once their time is up and
  // she has finished saying them.
  useEffect(() => {
    if (!timed) return undefined;
    const timer = window.setTimeout(() => setTimeUp(true), pageMs);
    return () => window.clearTimeout(timer);
  }, [page, timed, pageMs]);
  useEffect(() => {
    if (timed && timeUp && !saying) nextNow.current();
  }, [timed, timeUp, saying]);

  const pick = (field: IntroField, value: string) => {
    if (left.current) return;
    setPicks((before) => ({ ...before, [field]: value }));
    void onAnswer(field, value).catch(() => undefined);
    const shown = page;
    window.setTimeout(() => {
      if (shown === pageRef.current) nextNow.current();
    }, INTRO_PICK_MS);
  };
  const pageRef = useRef(page);
  pageRef.current = page;

  const skip = (field: IntroField) => {
    if (left.current) return;
    setPicks((before) => {
      const after = { ...before };
      delete after[field];
      return after;
    });
    void onAnswer(field, null).catch(() => undefined);
    next();
  };

  const titleWords = card ? card.title.split(" ").length : introHello(name).split(" ").length;
  return (
    <div className={`intro${still ? " is-still" : ""}`} data-screen="onboarding-intro" data-page={page}>
      <EllaMascot
        variant="age"
        className={`ella--ob-age ella--intro${long ? "" : " is-up"}${page === 0 && !still ? " is-hopping" : ""}`}
        state={saying ? "speaking" : "resting"}
        decorative
      />
      <div className="intro__top">
        <button className="ob__back intro__back" onClick={back} aria-label="Go back">
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M15 5l-7 7 7 7" />
          </svg>
        </button>
        <ol className="intro__bar" aria-label={`Page ${page + 1} of ${INTRO_PAGES}`}>
          {Array.from({ length: INTRO_PAGES }, (_, index) => (
            <li key={index} className={index < page ? "is-done" : index === page ? "is-current" : ""}>
              {index === page && timed && (
                <i key={page} style={{ animationDuration: `${pageMs}ms` }} data-testid="intro-clock" />
              )}
            </li>
          ))}
        </ol>
      </div>

      {page === 0 && (
        <button type="button" className="intro__page intro__tap" onClick={next} aria-label="Next">
          <span className="intro__hello">
            <span className="display intro__hello-title">
              <SaidText text={introHello(name)} at={spoken} />
            </span>
            <span className="intro__hello-line">
              <SaidText text={INTRO_HELLO_LINE} from={titleWords} at={spoken} />
            </span>
          </span>
        </button>
      )}

      {card && (
        <button type="button" key={page} className="intro__page intro__tap intro__card" onClick={next}>
          <span className="intro__icon" aria-hidden="true">
            <card.icon size={44} strokeWidth={2.2} />
          </span>
          <span className="display intro__title">
            <SaidText text={card.title} at={spoken} />
          </span>
          <span className="intro__line">
            <SaidText text={card.line} from={titleWords} at={spoken} />
          </span>
          <span className="intro__hint">Tap to go on</span>
        </button>
      )}

      {question && (
        <div key={page} className={`intro__page intro__question${long ? " is-long" : ""}`}>
          <h1 className="display intro__asked">
            <SaidText text={question.question} at={spoken} />
          </h1>
          <div className="intro__choices" role="group" aria-label={question.question}>
            {question.choices.map(([value, label]) => {
              const on = picks[question.field] === value;
              return (
                <button
                  key={value}
                  type="button"
                  className={`intro__choice${on ? " is-picked" : ""}`}
                  aria-pressed={on}
                  onClick={() => pick(question.field, value)}
                >
                  {label}
                </button>
              );
            })}
          </div>
          <button type="button" className="link-button intro__skip" onClick={() => skip(question.field)}>
            Skip
          </button>
        </div>
      )}
    </div>
  );
}
