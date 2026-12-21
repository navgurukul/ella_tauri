import { FormEvent, Fragment, useEffect, useRef, useState } from "react";
import { LoaderCircle, Send } from "lucide-react";
import {
  EllaMascot,
  SpeakingWave,
  ThinkingDots,
  type EllaState,
} from "./EllaMascot";
import { PartnerFigure } from "./CastScreen";
import { ChainControls, ChainEndCard, ChainRing, ChainTurnCard, useChainClock } from "./ChainTalk";
import { MicGlyph } from "./HomeScreen";
import {
  GUESS_FORGOT,
  GUESS_NO,
  GUESS_YES,
  GuessControls,
  GuessEnd,
  GuessProgress,
  GuessRole,
  GuessStarters,
  GuessWrite,
  guessButtons,
} from "./GuessTalk";
import { NewsCard } from "./NewsTalk";
import { wordFormsAt, WordCard } from "./WordOfTheDay";
import { bridge } from "../lib/bridge";
import { castName } from "../lib/presentation";
import {
  createSpeechQueue,
  createVoiceCapture,
  speakText,
  type SpeechQueue,
  type SpeechQueueCallbacks,
} from "../lib/speech";
import { llog, logServerTimings, markTurnStart, turnElapsed } from "../lib/latency";
import type {
  AudioPayload,
  CastId,
  Session,
  SessionSummary,
  SpokenLine,
  TurnResult,
  WordSpan,
} from "../types";

/** Anything that can be played with its timings: a turn, or the opening. */
type Playback = { audio?: AudioPayload | null; speech_words: WordSpan[] };

/** How the last turn went, for the screen reader's status line. */
type Reaction = "success" | "error" | null;

/** The line under the mic, naming whoever is talking with the learner. While
 * they are resting or listening, Space works the mic too, and a key cap
 * follows the line to say so. */
const MIC_HINT: Record<EllaState, (speaker: string) => string> = {
  resting: () => "Click or press",
  listening: () => "Listening… press again when you finish",
  thinking: (speaker) => `${speaker} is thinking…`,
  speaking: (speaker) => `${speaker} is speaking`,
};

// Below this, the microphone's level (0-1, an RMS meter over each block of
// audio) reads as room noise rather than someone talking. A starting point,
// not a measured threshold - worth tuning against real recordings if the
// badge fires during normal speech or never fires during real silence.
const SPEAK_UP_LEVEL_THRESHOLD = 0.05;
// How long the level can stay under that before the nudge appears. Long
// enough that an ordinary pause-before-speaking never triggers it; short
// enough that a learner who has gone quiet does not sit there wondering if
// anything is happening.
const SPEAK_UP_DELAY_MS = 4000;
// The mic has heard the learner once its level has stayed over that threshold
// for this long, with no gap longer than `HEARD_GAP_MS`: longer than a click,
// a knock or a breath, shorter than a word. Timed rather than counted in
// blocks, whose length follows the sound card's rate.
const HEARD_MS = 150;
const HEARD_GAP_MS = 250;
// After a press the mic held back, further presses are held back too for this
// long: a double-click, or a click and Space together, is one press.
const HELD_PRESS_MS = 800;
// After this long since the mic first heard the learner, a nudge asks them to
// finish. An answer keeps its first 800 characters (`ANSWER_CHARS` in
// application.rs), which a fast speaker fills in about a minute; past that,
// the rest is cut. On 2026-10-12 a B1 tester's 57-second answers ran over.
const WRAP_UP_AFTER_MS = 45_000;

export function TalkScreen({
  session,
  variant = "talk",
  partner = null,
  onSessionChange,
  onClosing,
  onComplete,
}: {
  session: Session;
  /** `placement` is the first talk, which finds the learner's level: it says
   * so in its chip, and its way out is Skip rather than End talk. */
  variant?: "talk" | "placement";
  /** The talk partner playing this talk, as on Ella Mobile: they stand on the
   * stage in Ella's place, and the lines under the mic name them. Null for
   * Ella's own talks. */
  partner?: CastId | null;
  onSessionChange: (session: Session) => void;
  /** The moment a turn arrives that closed the session, before Ella has said
   * it: a placement starts reading the level then, while she talks. */
  onClosing?: (summary: SessionSummary) => void;
  onComplete: (summary: SessionSummary) => void;
}) {
  const [state, setState] = useState<EllaState>("resting");
  const [input, setInput] = useState("");
  const [typing, setTyping] = useState(false);
  const [liveTranscript, setLiveTranscript] = useState("");
  // Shown while listening if the mic has picked up nothing but quiet for a
  // while - a nudge before the recording ever reaches the "no words" path.
  const [showSpeakUpHint, setShowSpeakUpHint] = useState(false);
  const [wrapUp, setWrapUp] = useState(false);
  const lastSoundAt = useRef(0);
  const [sending, setSending] = useState(false);
  const [micStarting, setMicStarting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [lastTurn, setLastTurn] = useState<TurnResult | null>(null);
  /** Held from the moment the last turn arrives until Ella has finished saying
   * it, so the summary does not replace the screen mid-sentence. */
  const [pendingSummary, setPendingSummary] = useState<SessionSummary | null>(null);
  const [reaction, setReaction] = useState<Reaction>(null);
  // Ella's words in speaking order, and which one she is on. Both arrive with
  // the audio, sentence by sentence, so the reply appears as it is spoken
  // instead of all at once when the turn returns.
  // Which word Ella is on, and whether there is a schedule to follow at all.
  // The reply itself is drawn from the conversation, never from the audio: it
  // arrives whole, so there is nothing to reveal.
  const [spokenIndex, setSpokenIndex] = useState(-1);
  const [following, setFollowing] = useState(false);
  // Ella's opening, kept so "Hear it again" can replay it with its timings
  // instead of dropping to the system voice.
  const [openingLine, setOpeningLine] = useState<SpokenLine | null>(null);
  // Guess it: what the learner wrote in Ella's game, which stays in the
  // window till she gives up; whether it has been sent since; and her line
  // as a button last moved the game, for "Hear it again".
  const [written, setWritten] = useState("");
  const [revealSent, setRevealSent] = useState(false);
  const [movedLine, setMovedLine] = useState<SpokenLine | null>(null);
  // Word of the day: the playback that is Ella saying the word on its card,
  // so its disc shows her wave while she does.
  const [wordPlayback, setWordPlayback] = useState<number | null>(null);
  /** The starter Ella is saying, by its place, and the playback saying it. */
  const [starterPlayback, setStarterPlayback] = useState<{ index: number; generation: number } | null>(null);
  // What Ella says when a recording had no words in it. Shown in place of the
  // last real reply while it is on screen, but never written into
  // `session.messages` - there is nothing to persist or replay, and the
  // "Hear it again" button should keep meaning the last thing Ella actually
  // said. Cleared the moment the learner tries again.
  const [retryPrompt, setRetryPrompt] = useState<string | null>(null);
  // The reply Ella has started saying, from its first sentence, which carries
  // all of it: the text is settled and the turn saved before any of it is
  // sent, so it is shown whole the moment she starts, and the turn that
  // arrives a moment later puts the same words in the conversation.
  const [incomingReply, setIncomingReply] = useState<string | null>(null);
  // Set when Ella has finished a line on her own, so the mic opens for the
  // answer without a click. Anything else that stops her - an interruption, a
  // playback error, the watchdog's guess - leaves the mic to the learner.
  const [answerDue, setAnswerDue] = useState(false);
  // Whether the open mic opened by itself, and whether it has heard the
  // learner yet. A learner used to pressing the mic to answer presses it just
  // as it opens on its own, which used to send a fraction of a second of
  // silence: on the Windows test laptop, 9 of 58 answers on 0.1.15 came back
  // "I couldn't hear any words" that way. So a press on a mic that opened by
  // itself and has heard nothing keeps it listening, and says so. It sends
  // once the learner has been heard, or at the next press after a moment, so
  // nobody the meter misses is ever stuck.
  const openedByItself = useRef(false);
  const heard = useRef(false);
  // When the mic first heard the learner this time it opened, for `WRAP_UP_AFTER_MS`.
  const heardAt = useRef<number | null>(null);
  const loudSince = useRef(0);
  const lastLoudAt = useRef(Number.NEGATIVE_INFINITY);
  /** When a press was held back, while the mic is still waiting to hear. */
  const heldPressAt = useRef<number | null>(null);
  const [holdingForAnswer, setHoldingForAnswer] = useState(false);
  /** The window is hidden in the tray: Word chain's clock waits. */
  const [away, setAway] = useState(false);

  const voice = useRef(createVoiceCapture());
  const voiceStreamId = useRef<string | null>(null);
  const stopSpeech = useRef<() => void>(() => undefined);
  const playbackWatchdog = useRef<number | null>(null);
  const playbackGeneration = useRef(0);
  /** Receives sentences while the reply is still being synthesized. Armed for
   * the duration of one line, and tied to the playback generation so a learner
   * who interrupts is not spoken over by the turn they cut off. `turn` is the
   * one its sentences belong to: 0 for the opening and the retry prompt, the
   * learner's turn for a reply, and -1 for a replay, which is sent none. */
  const speechQueue = useRef<{ queue: SpeechQueue; generation: number; turn: number } | null>(null);
  const reactionTimer = useRef<number | null>(null);
  const micOperation = useRef(0);
  const captureActive = useRef(false);
  const voicePushQueue = useRef<Promise<void>>(Promise.resolve());
  const voicePushFailed = useRef(false);
  const micButton = useRef<HTMLButtonElement>(null);
  const focusMicAfterModeSwitch = useRef(false);
  const mounted = useRef(true);
  /** What Space does right now; refreshed every render so the one key listener
   * never acts on a stale state. */
  const spaceAction = useRef<() => void>(() => undefined);

  const latestElla = [...session.messages].reverse().find((message) => message.speaker === "ella");
  // Word chain: the game as it stands, and its turn's clock, which runs only
  // while the mic is the learner's, and the window is in sight. Its answers
  // are spoken only, so it never shows the typing box.
  const chainShown = session.chain ?? null;
  const chainClock = useChainClock(
    chainShown,
    !away && !sending && (state === "resting" || state === "listening"),
  );
  const typed = typing && !chainShown;
  /** The step whose time up was sent by itself. */
  const chainLateSent = useRef<number | null>(null);
  // Who the learner is talking with, for every line that names them.
  const speaker = partner ? castName(partner) : "Ella";
  const playbackError = partner
    ? `This could not be played aloud. You can still read what ${speaker} said.`
    : "Ella could not play this aloud. You can still read her message.";

  async function cancelVoiceStream() {
    const streamId = voiceStreamId.current;
    voiceStreamId.current = null;
    if (streamId) {
      await voicePushQueue.current.catch(() => undefined);
      await bridge.cancelVoiceStream?.(streamId).catch(() => undefined);
    }
  }

  useEffect(() => {
    mounted.current = true;
    if (session.messages.length === 1 && latestElla) speakOpening(latestElla.content);
    return () => {
      mounted.current = false;
      micOperation.current += 1;
      stopPlayback();
      if (reactionTimer.current) window.clearTimeout(reactionTimer.current);
      void cancelVoiceStream();
      void voice.current.cancel();
    };
    // The opening should play once for a newly mounted conversation.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Sentences arrive here as Piper finishes them, well before the turn result
  // does. Subscribing on mount means nothing is missed between arming the queue
  // and the first segment landing.
  useEffect(() => {
    let unsubscribe: (() => void) | undefined;
    let dropped = false;
    void bridge
      .onSpeechSegment?.((segment) => {
        const armed = speechQueue.current;
        if (!armed || armed.generation !== playbackGeneration.current) return;
        if (segment.session_id !== session.id) return;
        // One queue plays one line: the opening, or one turn's reply.
        if (segment.turn !== armed.turn) return;
        // Segments arrive in order on one channel; an index already queued is a
        // repeat, and queueing it would say the sentence twice.
        if (segment.index < armed.queue.received) return;
        // The reply's text comes once, whole, on the first sentence sent after
        // it was settled. A sentence said before then clears the line shown
        // rather than leave the last one up under her new words; nothing is
        // ever shown a piece at a time.
        if (segment.reply) setIncomingReply(segment.reply);
        else if (segment.text_follows) setIncomingReply((shown) => shown ?? "");
        armed.queue.push(segment.audio, segment.words);
      })
      .then((stop) => {
        if (dropped) stop();
        else unsubscribe = stop;
      })
      .catch(() => undefined);
    return () => {
      dropped = true;
      unsubscribe?.();
    };
  }, [session.id]);

  // Closing the window leaves Ella running in the tray. A hidden window must
  // not go on listening or talking: the mic closes without sending, and she
  // stops mid-sentence. A reply still on its way when it hid is shown but not
  // said, and the mic does not open after it. The talk itself stays where it
  // was for when the window comes back.
  const pauseForHidden = useRef<() => void>(() => undefined);
  const hidden = useRef(false);
  useEffect(() => {
    const stops: (() => void)[] = [];
    let dropped = false;
    const keep = (subscribed: Promise<() => void> | undefined) =>
      void subscribed
        ?.then((stop) => {
          if (dropped) stop();
          else stops.push(stop);
        })
        .catch(() => undefined);
    keep(
      bridge.onWindowHidden?.(() => {
        hidden.current = true;
        setAway(true);
        pauseForHidden.current();
      }),
    );
    keep(
      bridge.onWindowShown?.(() => {
        hidden.current = false;
        setAway(false);
      }),
    );
    return () => {
      dropped = true;
      stops.forEach((stop) => stop());
    };
  }, []);

  useEffect(() => {
    if (!typed && focusMicAfterModeSwitch.current) {
      focusMicAfterModeSwitch.current = false;
      micButton.current?.focus();
    }
  }, [typed]);

  // Space works the mic from anywhere on the stage, as the hint under it says,
  // except where Space already means something: in a text field, or on a
  // focused button (which is already the mic, or should do its own thing).
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.code !== "Space" || event.repeat) return;
      const target = event.target instanceof Element ? event.target : null;
      if (target?.closest("input, textarea, button, [contenteditable='true']")) return;
      event.preventDefault();
      spaceAction.current();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  // Arms a "speak up" nudge for the whole time the mic is open, and disarms it
  // the moment listening ends - by finishing, cancelling, or unmounting.
  // `lastSoundAt` is updated from `handleLevel` on every block of audio that
  // clears the threshold, so this timer only has to check whether it has gone
  // stale.
  useEffect(() => {
    if (state !== "listening") {
      setShowSpeakUpHint(false);
      setWrapUp(false);
      return;
    }
    const id = window.setInterval(() => {
      const now = performance.now();
      setShowSpeakUpHint(now - lastSoundAt.current >= SPEAK_UP_DELAY_MS);
      setWrapUp(heardAt.current !== null && now - heardAt.current >= WRAP_UP_AFTER_MS);
    }, 500);
    return () => window.clearInterval(id);
  }, [state]);

  // Called for every block of audio, about 23 times a second, while Canary
  // transcribes the answer beside it. Nothing on screen shows the level, and a
  // render per block would cost the CPU the model and the speech recognizer
  // are both waiting on, so it touches state only once: when the mic first
  // hears the learner after a held press, to put the usual hint back.
  function handleLevel(level: number) {
    if (level < SPEAK_UP_LEVEL_THRESHOLD) return;
    const now = performance.now();
    lastSoundAt.current = now;
    if (now - lastLoudAt.current > HEARD_GAP_MS) loudSince.current = now;
    lastLoudAt.current = now;
    if (!heard.current && now - loudSince.current >= HEARD_MS) {
      heard.current = true;
      heardAt.current = now;
      if (heldPressAt.current !== null) setHoldingForAnswer(false);
    }
  }

  /** The mic button, or Space. */
  function pressMic() {
    // Once a Word chain turn's time is up, the mic tells Ella so, as when
    // that went wrong by itself; it opens no mic.
    if (chainShown?.phase === "turn" && chainClock.timeUp && state !== "listening") {
      void moveChain();
      return;
    }
    if (state !== "listening") {
      void beginListening();
      return;
    }
    const held = heldPressAt.current;
    const now = performance.now();
    if (held !== null && now - held < HELD_PRESS_MS) return;
    if (openedByItself.current && !heard.current && held === null) {
      llog("mic:still-listening", "pressed before anything was heard on a mic that opened by itself; still listening");
      heldPressAt.current = now;
      setHoldingForAnswer(true);
      return;
    }
    void finishListening();
  }

  function stopPlayback() {
    playbackGeneration.current += 1;
    stopSpeech.current();
    stopSpeech.current = () => undefined;
    speechQueue.current?.queue.cancel();
    speechQueue.current = null;
    setIncomingReply(null);
    setAnswerDue(false);
    setSpokenIndex(-1);
    setFollowing(false);
    if (playbackWatchdog.current !== null) window.clearTimeout(playbackWatchdog.current);
    playbackWatchdog.current = null;
  }

  /**
   * Say Ella's opening aloud.
   *
   * The text is already on screen, so unlike a reply there is nothing to
   * reveal — but it goes through the same queue so that it is spoken by Piper
   * rather than the system voice, and highlighted word by word like everything
   * after it. Falls back to `playElla` wherever the backend cannot speak.
   */
  function speakOpening(text: string) {
    if (!bridge.speakOpening || !bridge.onSpeechSegment) {
      playElla(text);
      return;
    }
    stopPlayback();
    setError(null);
    setState("speaking");
    const generation = playbackGeneration.current;
    const queue = createSpeechQueue(queueCallbacks(generation, "opening:first-sentence"));
    speechQueue.current = { generation, queue, turn: 0 };
    void bridge
      .speakOpening(session.id)
      .then((line) => {
        if (!mounted.current || playbackGeneration.current !== generation) return;
        // Keep it for the replay button, which otherwise has no audio for the
        // opening and would fall back to the system voice.
        setOpeningLine(line);
        if (line.streamed_segments > 0 && queue.received > 0) {
          queue.finish(line.streamed_segments);
          return;
        }
        // Nothing streamed: play the recording, or the system voice.
        playElla(text, line.audio ? line : undefined);
      })
      .catch(() => {
        if (!mounted.current || playbackGeneration.current !== generation) return;
        playElla(text);
      });
  }

  /**
   * Said aloud when a voice turn came back with no words at all: Ella should
   * miss the learner out loud, and the same words should be readable on
   * screen while she says them - not just a toast, and not silently stuck on
   * whatever she said last. Mirrors `speakOpening`, minus the replay
   * bookkeeping that only makes sense for a real turn's opening line.
   */
  function speakRetryPrompt() {
    const fallbackText = "I couldn't quite hear that, could you try again?";
    setRetryPrompt(fallbackText);
    if (!bridge.speakRetryPrompt || !bridge.onSpeechSegment) {
      playElla(fallbackText);
      return;
    }
    stopPlayback();
    setError(null);
    setState("speaking");
    const generation = playbackGeneration.current;
    const queue = createSpeechQueue(queueCallbacks(generation, "retry-prompt:first-sentence"));
    speechQueue.current = { generation, queue, turn: 0 };
    void bridge
      .speakRetryPrompt(session.id)
      .then((line) => {
        if (!mounted.current || playbackGeneration.current !== generation) return;
        if (line.streamed_segments > 0 && queue.received > 0) {
          queue.finish(line.streamed_segments);
          return;
        }
        playElla(fallbackText, line.audio ? line : undefined);
      })
      .catch(() => {
        if (!mounted.current || playbackGeneration.current !== generation) return;
        playElla(fallbackText);
      });
  }

  /**
   * Ella says today's word, from the disc on its card. As with "Hear it
   * again", an answer being given is put down unsent, and the mic opens again
   * once she has said it.
   */
  async function hearWord() {
    const word = session.word;
    if (!word) return;
    setReaction(null);
    setRetryPrompt(null);
    if (state === "listening") void dropCapture();
    stopPlayback();
    const generation = playbackGeneration.current;
    setWordPlayback(generation);
    const line = await bridge.speakWord?.(session.id).catch(() => undefined);
    if (!mounted.current || playbackGeneration.current !== generation) return;
    playElla(word.text, line?.audio ? line : undefined);
    // `playElla` starts a playback of its own; the disc follows that one.
    setWordPlayback(playbackGeneration.current);
  }

  /**
   * Ella says one of a beginner's starters in a Guess it game, as she says
   * today's word: an answer being given is put down unsent, and the mic opens
   * again once she has said it.
   */
  async function hearStarter(index: number) {
    const line = session.guess?.starters?.[index];
    if (!line) return;
    setReaction(null);
    setRetryPrompt(null);
    if (state === "listening") void dropCapture();
    stopPlayback();
    const generation = playbackGeneration.current;
    setStarterPlayback({ index, generation });
    const spoken = await bridge.speakGuessStarter?.(session.id, index).catch(() => undefined);
    if (!mounted.current || playbackGeneration.current !== generation) return;
    playElla(line, spoken?.audio ? spoken : undefined);
    setStarterPlayback({ index, generation: playbackGeneration.current });
  }

  /**
   * Open the queue this turn's reply will play through, before the turn is
   * sent. Its sentences are released as soon as the reply is written and
   * saved, while the last of them may still be being synthesized, so they
   * arrive before the turn itself does.
   */
  function armReplyQueue() {
    if (!bridge.onSpeechSegment) return;
    stopPlayback();
    const generation = playbackGeneration.current;
    speechQueue.current = {
      generation,
      queue: createSpeechQueue(queueCallbacks(generation, "turn:first-sentence")),
      turn: session.messages.filter((message) => message.speaker === "learner").length + 1,
    };
  }

  /** What every queue on this screen reports back, live turn or replay alike. */
  // A conversation that has reached its last turn ends itself. The session is
  // already closed in the database by the time the turn arrives, so all that is
  // left is to wait for Ella to stop speaking and show the summary — rather
  // than leave the microphone open and let her wish the learner well again on
  // every further turn, which is what the cab transcript did.
  useEffect(() => {
    if (!pendingSummary) return;
    if (state === "speaking" || state === "thinking") return;
    onComplete(pendingSummary);
  }, [pendingSummary, state, onComplete]);

  // Once Ella has finished a line, the mic opens for the answer, as in a real
  // conversation, where nobody presses anything to reply. Not in a talk that
  // has closed itself, not while the learner is typing, and not where there is
  // no microphone to open: that would only swap the screen for an error.
  useEffect(() => {
    if (!answerDue || sending || micStarting || state !== "resting") return;
    setAnswerDue(false);
    // In Guess it, writing, Ella's guess and a game's end are buttons, not
    // answers; once she has given up, what the learner wrote goes by itself.
    // This comes before the checks for the mic: typing, a hidden window or no
    // mic at all must not leave the game waiting for a send that never comes.
    if (guessButtons(session.guess)) {
      if (session.guess?.phase === "reveal" && !revealSent) void showThing();
      return;
    }
    // In Word chain, a game's end is buttons, and once a turn's time is up
    // the mic stays shut: the clock ends the turn.
    if (chainShown && (chainShown.phase === "end" || chainClock.timeUp)) return;
    if (typed || pendingSummary || hidden.current || !voice.current.supported) return;
    llog("mic:auto-open", `${speaker} finished speaking; opening the mic for the answer`);
    void beginListening(true);
    // beginListening is redeclared every render; the state it reads is fresh.
  }, [answerDue, sending, micStarting, state, typed, pendingSummary]);

  // A Word chain turn's time is up: a word being said goes as the turn's
  // answer, and with none, Ella is told the time ran out, once by itself.
  // Anything else waits for the mic: Ella's line, or a turn on its way.
  useEffect(() => {
    if (!chainShown || chainShown.phase !== "turn" || !chainClock.timeUp || sending || micStarting) return;
    if (state === "listening") {
      void finishListening();
    } else if (state === "resting" && chainLateSent.current !== chainShown.step) {
      chainLateSent.current = chainShown.step;
      void moveChain();
    }
    // finishListening and moveChain are redeclared every render; the state they read is fresh.
  }, [chainClock.timeUp, chainShown?.phase, chainShown?.step, state, sending, micStarting]);

  function queueCallbacks(generation: number, label: string): SpeechQueueCallbacks {
    const live = (): boolean => mounted.current && playbackGeneration.current === generation;
    const rest = () => {
      if (!live()) return;
      if (playbackWatchdog.current !== null) window.clearTimeout(playbackWatchdog.current);
      playbackWatchdog.current = null;
      setState("resting");
      setSpokenIndex(-1);
      setFollowing(false);
    };
    return {
      onWords: () => live() && setFollowing(true),
      onSpokenWord: (index) => live() && setSpokenIndex(index),
      onStart: () => {
        if (!live()) return;
        setState("speaking");
        llog(label, `END-TO-END -> Ella starts speaking: ${turnElapsed().toFixed(1)}ms`);
      },
      onEnd: () => {
        rest();
        if (live()) setAnswerDue(true);
      },
      onError: () => {
        rest();
        if (!live()) return;
        flashReaction("error", 1800);
        setError(playbackError);
      },
    };
  }

  function flashReaction(next: Exclude<Reaction, null>, duration = 1300) {
    if (reactionTimer.current !== null) window.clearTimeout(reactionTimer.current);
    setReaction(next);
    reactionTimer.current = window.setTimeout(() => {
      reactionTimer.current = null;
      if (mounted.current) setReaction(null);
    }, duration);
  }

  function playElla(text: string, result?: Playback) {
    stopPlayback();
    const generation = playbackGeneration.current;
    let playbackSettled = false;
    setError(null);
    setState("speaking");
    // Recorded audio goes through the same queue as a live turn, so hearing a
    // reply again highlights the words the same way saying it the first time
    // did. Only the browser-speech fallback below has no timings to follow.
    if (result?.audio) {
      const queue = createSpeechQueue(queueCallbacks(generation, "playback:replay"));
      speechQueue.current = { generation, queue, turn: -1 };
      queue.push(result.audio, result.speech_words);
      queue.finish(1);
      return;
    }
    try {
      const cancel = speakText(text, result?.audio, {
        onStart: () => {
          if (mounted.current && playbackGeneration.current === generation) setState("speaking");
        },
        onEnd: () => {
          playbackSettled = true;
          if (!mounted.current || playbackGeneration.current !== generation) return;
          if (playbackWatchdog.current !== null) window.clearTimeout(playbackWatchdog.current);
          playbackWatchdog.current = null;
          setState("resting");
          setAnswerDue(true);
        },
        onError: () => {
          playbackSettled = true;
          if (!mounted.current || playbackGeneration.current !== generation) return;
          if (playbackWatchdog.current !== null) window.clearTimeout(playbackWatchdog.current);
          playbackWatchdog.current = null;
          setState("resting");
          flashReaction("error", 1800);
          setError(playbackError);
        },
      });
      stopSpeech.current = playbackSettled ? () => undefined : cancel;
    } catch {
      playbackSettled = true;
      setState("resting");
      flashReaction("error", 1800);
      setError(playbackError);
    }
    if (playbackSettled) return;
    // Defensive fallback for platform speech engines that never dispatch `end`.
    playbackWatchdog.current = window.setTimeout(
      () => {
        if (mounted.current && playbackGeneration.current === generation) setState("resting");
      },
      Math.max(15_000, Math.min(45_000, text.length * 180)),
    );
  }

  /** Open the mic: `byItself` when Ella has just finished a line, rather than
   * because the learner pressed it. */
  async function beginListening(byItself = false) {
    if (micStarting || sending) return;
    const operation = ++micOperation.current;
    setMicStarting(true);
    setError(null);
    setReaction(null);
    setRetryPrompt(null);
    stopPlayback();
    setState("resting");
    openedByItself.current = byItself;
    heard.current = false;
    heardAt.current = null;
    loudSince.current = 0;
    lastLoudAt.current = Number.NEGATIVE_INFINITY;
    heldPressAt.current = null;
    setHoldingForAnswer(false);
    try {
      setLiveTranscript("");
      lastSoundAt.current = performance.now();
      voicePushQueue.current = Promise.resolve();
      voicePushFailed.current = false;
      // Live chunked STT: open a Rust-side stream so audio is transcribed while
      // the learner is still speaking. Falls back to the buffered one-shot turn
      // when streaming is unavailable.
      let onChunk: ((samples: number[], sampleRate: number) => void) | undefined;
      if (bridge.beginVoiceStream && bridge.pushVoiceStream && bridge.finishVoiceStreamTurn) {
        try {
          const streamId = await bridge.beginVoiceStream(session.id);
          voiceStreamId.current = streamId;
          if (!mounted.current || operation !== micOperation.current) {
            await cancelVoiceStream();
            return;
          }
          onChunk = (samples, sampleRate) => {
            if (!mounted.current || operation !== micOperation.current) return;
            voicePushQueue.current = voicePushQueue.current.then(async () => {
              if (voicePushFailed.current || !mounted.current || operation !== micOperation.current) return;
              try {
                await bridge.pushVoiceStream?.(streamId, samples, sampleRate);
              } catch (reason) {
                voicePushFailed.current = true;
                llog("stream:push-failed", `${errorMessage(reason)}; falling back to buffered audio`);
              }
            });
          };
        } catch (reason) {
          voiceStreamId.current = null;
          llog("stream:begin-failed", `${errorMessage(reason)}; using buffered voice turn`);
        }
      }
      await voice.current.start(setLiveTranscript, handleLevel, onChunk);
      if (!mounted.current || operation !== micOperation.current) {
        await cancelVoiceStream();
        await voice.current.cancel();
        return;
      }
      captureActive.current = true;
      setState("listening");
      llog("mic:listening", "microphone open, learner is speaking");
    } catch (reason) {
      await cancelVoiceStream();
      captureActive.current = false;
      await voice.current.cancel().catch(() => undefined);
      if (!mounted.current || operation !== micOperation.current) return;
      setTyping(true);
      setState("resting");
      flashReaction("error", 1800);
      // Word chain is spoken only, with no box to type in: it says so.
      const instead = chainShown ? "Word chain needs the microphone." : "Type your answer instead.";
      setError(`I could not open the microphone (${errorMessage(reason).toLowerCase().replace(/\.$/, "")}). ${instead}`);
    } finally {
      if (mounted.current && operation === micOperation.current) setMicStarting(false);
    }
  }

  async function finishListening() {
    const stoppedAt = markTurnStart("VOICE TURN");
    llog("mic:stop-pressed", "learner stopped speaking; turn clock starts now");
    setSending(true);
    setState("thinking");
    setError(null);
    armReplyQueue();
    try {
      const capture = await voice.current.stop();
      captureActive.current = false;
      const streamId = voiceStreamId.current;
      if (streamId) await voicePushQueue.current;
      const useVoiceStream = Boolean(streamId && !voicePushFailed.current && bridge.finishVoiceStreamTurn);
      if (streamId && !useVoiceStream) await cancelVoiceStream();
      llog(
        useVoiceStream ? "ipc:finish_voice_stream_turn" : "ipc:send_voice_turn",
        `invoking Rust with ${
          useVoiceStream ? capture.streamTailSamples.length : capture.samples.length
        } ${useVoiceStream ? "tail " : ""}samples @ ${capture.sampleRate} Hz` +
          (capture.transcript ? ` (browser transcript: "${capture.transcript}")` : ""),
      );
      const ipcStarted = performance.now();
      const result =
        useVoiceStream && streamId && bridge.finishVoiceStreamTurn
          ? await bridge.finishVoiceStreamTurn({
              streamId,
              tailSamples: capture.streamTailSamples,
              sampleRate: capture.sampleRate,
              browserTranscript: capture.transcript || liveTranscript,
            })
          : await bridge.sendVoiceTurn({
              sessionId: session.id,
              samples: capture.samples,
              sampleRate: capture.sampleRate,
              browserTranscript: capture.transcript || liveTranscript,
            });
      voiceStreamId.current = null;
      llog(
        "ipc:result",
        `Rust round-trip took ${(performance.now() - ipcStarted).toFixed(1)}ms ` +
          `(Rust reported total ${result.timings?.total_ms ?? "-"}ms; ` +
          `IPC serialization overhead ~${result.timings ? Math.max(0, Math.round(performance.now() - ipcStarted - result.timings.total_ms)) : "-"}ms)`,
      );
      llog("transcript", `"${result.learner_message.content}"`);
      llog("ella-reply", `"${result.ella_message.content}"`);
      logServerTimings(result.timings);
      applyResult(result);
      llog(
        "turn:playback-ready",
        `END-TO-END mic stop -> playback started: ${turnElapsed().toFixed(1)}ms`,
      );
      console.info(
        JSON.stringify({
          event: "ella_voice_playback_ready",
          schema_version: 1,
          interaction_id: result.timings?.interaction_id,
          stop_to_playback_ready_ms: Math.round(performance.now() - stoppedAt),
          server_total_ms: result.timings?.total_ms,
          stt_engine: result.timings?.stt_engine,
          stt_backend: result.timings?.stt_backend,
        }),
      );
      setLiveTranscript("");
    } catch (reason) {
      llog("turn:error", `voice turn failed after ${turnElapsed().toFixed(1)}ms: ${errorMessage(reason)}`);
      stopPlayback();
      await cancelVoiceStream();
      captureActive.current = false;
      await voice.current.cancel().catch(() => undefined);
      setState("resting");
      // A recording with no words at all is not a failure worth a text toast
      // or falling back to typing — Ella just says she missed it, and the
      // mic is ready to try again exactly as it was before this turn. Not
      // once a Word chain turn's time is up: the turn is over, and the
      // time-up effect tells Ella so by itself once the mic is resting.
      if (errorMessage(reason).includes("NO_SPEECH_DETECTED")) {
        if (!(chainShown?.phase === "turn" && chainClock.timeUp)) speakRetryPrompt();
      } else {
        flashReaction("error", 1800);
        setError(errorMessage(reason));
        if (liveTranscript) setInput(liveTranscript);
        setTyping(true);
      }
    } finally {
      setSending(false);
    }
  }

  async function submitText(event: FormEvent) {
    event.preventDefault();
    if (!input.trim() || sending) return;
    if (await sendTyped(input)) setInput("");
  }

  /** Sends `text` as a typed turn: what the learner typed, or one of Guess
   * it's buttons and the thing they wrote. Whether it got through. */
  /** `button`: the text is a button's, not the learner's words (Guess it). */
  async function sendTyped(text: string, button = false): Promise<boolean> {
    if (!text.trim() || sending) return false;
    markTurnStart("TEXT TURN");
    llog("ipc:send_text_turn", `invoking Rust with ${text.trim().length} chars`);
    setSending(true);
    setState("thinking");
    setError(null);
    armReplyQueue();
    try {
      const ipcStarted = performance.now();
      const result = await bridge.sendTextTurn(session.id, text, button);
      llog(
        "ipc:result",
        `Rust round-trip took ${(performance.now() - ipcStarted).toFixed(1)}ms ` +
          `(Rust reported total ${result.timings?.total_ms ?? "-"}ms)`,
      );
      llog("ella-reply", `"${result.ella_message.content}"`);
      logServerTimings(result.timings);
      applyResult(result);
      llog(
        "turn:playback-ready",
        `END-TO-END submit -> playback started: ${turnElapsed().toFixed(1)}ms`,
      );
      return true;
    } catch (reason) {
      llog("turn:error", `text turn failed after ${turnElapsed().toFixed(1)}ms: ${errorMessage(reason)}`);
      stopPlayback();
      setState("resting");
      flashReaction("error", 1800);
      setError(errorMessage(reason));
      return false;
    } finally {
      setSending(false);
    }
  }

  /** Guess it moved on by a button: "I've got one", "Now you guess" or "Play
   * again". Ella's line joins the talk and she says it. */
  async function moveGuess() {
    const shown = session.guess;
    if (!shown || sending || !bridge.guessNext) return;
    setSending(true);
    setError(null);
    setReaction(null);
    try {
      const moved = await bridge.guessNext(session.id, shown.step);
      if (!mounted.current) return;
      onSessionChange({ ...session, messages: [...session.messages, moved.ella_message], guess: moved.guess });
      setLastTurn(null);
      setMovedLine(moved.spoken);
      // A new game of Ella's has a new card to write on, empty.
      if (moved.guess.phase === "write") setWritten("");
      setRevealSent(false);
      playElla(moved.ella_message.content, moved.spoken);
    } catch (reason) {
      flashReaction("error", 1800);
      setError(errorMessage(reason));
    } finally {
      setSending(false);
    }
  }

  /** Word chain moved on with no word: the turn's time ran out, or Try
   * again or Play again. Ella's line joins the talk and she says it. A
   * request the game had already moved past gets it as it is, unsaid. */
  async function moveChain() {
    const shown = session.chain;
    if (!shown || sending) return;
    setSending(true);
    setError(null);
    setReaction(null);
    setRetryPrompt(null);
    try {
      const moved = await bridge.chainNext(session.id, shown.step);
      if (!mounted.current) return;
      const known = session.messages.some((message) => message.id === moved.ella_message.id);
      onSessionChange({
        ...session,
        messages: known ? session.messages : [...session.messages, moved.ella_message],
        chain: moved.chain,
      });
      if (known) return;
      setLastTurn(null);
      setMovedLine(moved.spoken);
      playElla(moved.ella_message.content, moved.spoken);
    } catch (reason) {
      flashReaction("error", 1800);
      setError(errorMessage(reason));
    } finally {
      setSending(false);
    }
  }

  /** Once Ella has given up, what the learner wrote goes by itself, or that
   * they forgot should nothing be written. */
  async function showThing() {
    setRevealSent(true);
    await sendTyped(written.trim() || GUESS_FORGOT, true);
  }

  function applyResult(result: TurnResult) {
    onSessionChange({
      ...session,
      messages: [...session.messages, result.learner_message, result.ella_message],
      // A word talk's card moves on with it: to the next word revised.
      ...(result.word ? { word: result.word } : {}),
      ...(result.guess ? { guess: result.guess } : {}),
      ...(result.chain ? { chain: result.chain } : {}),
    });
    setRetryPrompt(null);
    setMovedLine(null);
    setLastTurn(result);
    flashReaction("success");
    // The backend has already closed the session, but Ella's last line has not
    // been heard yet. Hold the summary until she has finished saying it — see
    // the effect below.
    if (result.session_summary) {
      onClosing?.(result.session_summary);
      setPendingSummary(result.session_summary);
    }
    const streaming = speechQueue.current;
    // The reply has been playing since before this result arrived. `audio` is
    // the same recording, kept for the replay button — playing it now would say
    // the whole turn a second time. If nothing reached the queue, the stream
    // did not get through and the ordinary one-shot playback still applies.
    if (
      streaming &&
      streaming.generation === playbackGeneration.current &&
      result.streamed_segments > 0 &&
      streaming.queue.received > 0
    ) {
      // Every sentence was said before the reply's text was settled, so none
      // brought it: it is the turn's own message, shown now, whole.
      setIncomingReply((shown) => (shown === "" ? null : shown));
      llog(
        "playback:streamed",
        `${streaming.queue.received}/${result.streamed_segments} sentence(s) already playing`,
      );
      streaming.queue.finish(result.streamed_segments);
      // Defensive fallback for a queue that never reports it finished.
      playbackWatchdog.current = window.setTimeout(
        () => {
          if (mounted.current && playbackGeneration.current === streaming.generation) {
            setState("resting");
          }
        },
        Math.max(15_000, Math.min(45_000, result.ella_message.content.length * 180)),
      );
      return;
    }
    // The window hid while she was thinking: the reply is on screen for when
    // it comes back, and the replay button says it then.
    if (hidden.current) {
      stopPlayback();
      setState("resting");
      return;
    }
    playElla(result.ella_message.content, result);
  }

  /** Close the mic without sending anything it heard. */
  async function dropCapture() {
    micOperation.current += 1;
    setMicStarting(false);
    setLiveTranscript("");
    await cancelVoiceStream();
    if (captureActive.current || state === "listening") {
      captureActive.current = false;
      await voice.current.cancel().catch(() => undefined);
    }
  }

  async function switchToTyping() {
    stopPlayback();
    setState("resting");
    setTyping(true);
    await dropCapture();
  }

  function switchToMicrophone() {
    focusMicAfterModeSwitch.current = true;
    setTyping(false);
  }

  async function endConversation() {
    setSending(true);
    setError(null);
    micOperation.current += 1;
    setMicStarting(false);
    stopPlayback();
    setState("resting");
    setLiveTranscript("");
    await cancelVoiceStream();
    captureActive.current = false;
    try {
      await voice.current.cancel().catch(() => undefined);
      const result = await bridge.completeSession(session.id);
      onComplete(result);
    } catch (reason) {
      flashReaction("error", 1800);
      setError(errorMessage(reason));
      setSending(false);
    }
  }

  // A showing retry prompt takes over the screen the same way it took over
  // the speaker: `latestElla` (and the replay button below, which reads it
  // directly) stays pointed at the last real reply throughout.
  const prompt = retryPrompt ?? incomingReply ?? latestElla?.content ?? "";
  // While a reply is streaming, the words come from the audio, because the
  // turn's text has not arrived yet. Afterwards the two are the same sentence,
  // so which one renders is invisible.
  const promptWords = prompt.split(/\s+/).filter(Boolean);
  const todaysWords = session.word ? wordFormsAt(promptWords, session.word) : new Set<number>();
  // Words are only dimmed while a clip with timings is actually playing. There
  // is a beat of silence before Piper's first word, and treating that as "not
  // playing" would show the reply at full contrast and then dim it the instant
  // she starts, which reads as a flicker.
  const followingWords = following && state === "speaking";
  const sayingWord = state === "speaking" && wordPlayback === playbackGeneration.current;
  const sayingStarter =
    state === "speaking" && starterPlayback?.generation === playbackGeneration.current
      ? starterPlayback.index
      : null;
  const interactionLocked = sending || micStarting || state === "thinking";
  const guessShown = session.guess ?? null;
  const starters = guessShown?.starters ?? [];
  // Ella now starts talking while the turn is still committing, so for a moment
  // she is speaking and the microphone is not yet available. Promising an
  // interrupt the button will not accept reads as a broken control.
  const micHint = micStarting
    ? "Opening the microphone…"
    : state === "speaking" && sending
      ? `${speaker} is answering…`
      : state === "listening" && holdingForAnswer
        ? "Still listening… say your answer, then press again"
        : MIC_HINT[state](speaker);
  const spaceWorks = !micStarting && !sending && (state === "resting" || state === "listening");
  const announcedStatus = `${micHint}${spaceWorks && state === "resting" ? " Space" : ""}${
    reaction === "success" ? " Nice work." : ""
  }`;

  useEffect(() => {
    spaceAction.current = () => {
      if (typed || interactionLocked) return;
      // At a Word chain game's end its buttons are next, not the mic.
      if (chainShown?.phase === "end") return;
      // While Guess it shows its buttons there is no mic to press: Space
      // would start a stray recording, and once Ella has given up it would
      // stop her line before what was written could be sent.
      if (guessButtons(session.guess)) return;
      pressMic();
    };
    pauseForHidden.current = () => {
      stopPlayback();
      if (!sending) setState("resting");
      void dropCapture();
    };
  });

  return (
    <div className={`screen screen--talk${partner ? " has-partner" : ""}`} data-screen="talk">
      {partner ? (
        // Partners share Ella's centered stage and follow the live conversation.
        <div className="talk-partner" data-character={partner} aria-hidden="true">
          <PartnerFigure id={partner} variant="conversation" state={state} />
        </div>
      ) : (
        // Ella stands behind the whole stage rather than in a dock. As on Ella
        // Mobile she holds her place there when the mic opens, her ears up to
        // listen; in the first talk her face keeps its smile and her ears stay
        // down.
        <div className="talk-entry-frame" aria-hidden="true">
          <div className="talk-entry">
            <EllaMascot
              variant="conversation"
              className="ella--stage-talk"
              state={state}
              ears={state === "listening" && variant !== "placement" ? "listen" : "rest"}
              faceFollowsState={variant !== "placement"}
              decorative
            />
          </div>
        </div>
      )}

      <header className="talk-head">
        <span className="pill pill--white">
          {session.topic_label}
          {variant === "placement" && <span className="talk-head__tag">Your level</span>}
          {session.guess && <GuessRole shown={session.guess} />}
          {chainShown && <span className="talk-head__tag chain-role">Playing</span>}
        </span>
        {/* Once the talk has closed itself there is nothing left to end: it
            only waits for Ella to finish her last line. */}
        <button
          type="button"
          className="btn btn--quiet"
          onClick={() => void endConversation()}
          disabled={sending || micStarting || pendingSummary !== null}
        >
          {variant === "placement" ? "Skip" : "End talk"}
        </button>
      </header>

      <div className="talk-stage">
        {/* A game puts a card above Ella's line: while someone asks or
            guesses, and more so at its end, where the card is tall, the stage
            closes up round it, so "Hear it again" stays clear of Ella's ears. */}
        <div
          className={`talk-copy${
            guessShown?.phase === "end"
              ? " is-guess-end"
              : guessShown?.phase === "ask" || guessShown?.phase === "guess"
                ? " is-guess-play"
                : chainShown
                  ? " is-chain"
                  : ""
          }`}
        >
          {session.word && (
            <WordCard
              word={session.word}
              saying={sayingWord}
              disabled={interactionLocked}
              onSay={() => void hearWord()}
            />
          )}
          {session.news && <NewsCard news={session.news} />}
          {guessShown && guessShown.phase !== "write" && guessShown.phase !== "end" && (
            <GuessProgress shown={guessShown} written={written} />
          )}
          {guessShown?.phase === "end" && <GuessEnd shown={guessShown} line={latestElla?.content ?? ""} />}
          {chainShown?.phase === "turn" && <ChainTurnCard shown={chainShown} />}
          {chainShown?.phase === "end" && <ChainEndCard shown={chainShown} />}

          <div className="talk-cue" aria-hidden="true">
            {micStarting ? (
              <LoaderCircle className="spin" size={20} />
            ) : state === "speaking" ? (
              <SpeakingWave />
            ) : state === "thinking" ? (
              <ThinkingDots />
            ) : null}
          </div>

          {/* While she says what she said before her reply was settled, the
              line is empty but keeps its room, so the stage does not move
              until the reply comes, whole. */}
          {/* At a game's end, her line is on its card. */}
          <p
            className={`talk-prompt${incomingReply === "" ? " is-awaiting" : ""}`}
            hidden={guessShown?.phase === "end"}
          >
            {promptWords.map((word, index) => (
              <Fragment key={`${index}-${word}`}>
                <span
                  className={`${wordClass(index, spokenIndex, followingWords)}${
                    todaysWords.has(index) ? " is-todays-word" : ""
                  }`}
                >
                  {word}
                </span>
                {index < promptWords.length - 1 ? " " : ""}
              </Fragment>
            ))}
          </p>

          {guessShown?.phase === "write" && (
            <GuessWrite
              key={`guess-write-${guessShown.step}`}
              value={written}
              disabled={sending}
              onChange={setWritten}
              onReady={() => void moveGuess()}
            />
          )}

          {/* Only Ella's side of the talk is on screen: the learner's own words
              are never echoed back, so a misheard transcript cannot become the
              thing they read. */}
          {lastTurn?.correction && (
            <div className="talk-feedback">
              <div className="talk-feedback__item talk-feedback__item--coach">
                <span className="talk-feedback__label">Try this</span>
                <p>{lastTurn.correction}</p>
              </div>
            </div>
          )}

          {/* A beginner's starters sit beside "Hear it again", as Mobile's
              hints do, so the stage is no taller for them and stays clear of
              Ella's ears. Without them the row is no box at all. */}
          <div className={`talk-hints${starters.length > 0 ? " has-starters" : ""}`}>
            {latestElla && (
              <button
                type="button"
                className="btn btn--replay"
                disabled={interactionLocked}
                onClick={() => {
                  setReaction(null);
                  // The audio here has always been the real last question - only
                  // the screen could still be showing a retry prompt on top of
                  // it, from before this button was pressed.
                  setRetryPrompt(null);
                  // The mic opens by itself after every line, so it is usually
                  // open here. Hearing the line again puts the answer down
                  // unsent, and the mic opens again once Ella has said it.
                  if (state === "listening") void dropCapture();
                  playElla(latestElla.content, movedLine ?? lastTurn ?? openingLine ?? undefined);
                }}
              >
                <svg viewBox="0 0 24 24" width="15" height="15" aria-hidden="true">
                  <path d="M3 12a9 9 0 109-9" />
                  <path d="M3 4v5h5" />
                </svg>
                Hear it again
              </button>
            )}

            {starters.length > 0 && (
              <GuessStarters
                starters={starters}
                saying={sayingStarter}
                disabled={interactionLocked}
                onHear={(index) => void hearStarter(index)}
              />
            )}
          </div>

          {error && (
            <p className="inline-error talk-error" role="alert">
              {error}
            </p>
          )}
        </div>

        <p className="sr-only" role="status" aria-live="polite" aria-atomic="true">
          {announcedStatus}
        </p>
      </div>

      <div className="talk-controls">
        {chainShown?.phase === "end" ? (
          <ChainControls
            shown={chainShown}
            busy={interactionLocked}
            onNext={() => void moveChain()}
            onDone={() => void endConversation()}
          />
        ) : guessShown && guessButtons(guessShown) ? (
          <GuessControls
            shown={guessShown}
            written={written}
            busy={interactionLocked}
            showAgain={!sending && state !== "speaking"}
            onReady={() => void moveGuess()}
            onAnswer={(yes) => void sendTyped(yes ? GUESS_YES : GUESS_NO, true)}
            onShow={() => void showThing()}
            onNext={() => void moveGuess()}
            onDone={() => void endConversation()}
          />
        ) : typed ? (
          <form className="composer" onSubmit={submitText}>
            <label className="sr-only" htmlFor="talk-text-input">
              Your answer
            </label>
            <input
              id="talk-text-input"
              autoFocus
              value={input}
              maxLength={800}
              disabled={sending}
              placeholder="Type what you want to say…"
              onChange={(event) => setInput(event.target.value)}
            />
            <button
              type="submit"
              className="composer__send"
              disabled={!input.trim() || sending}
              aria-label="Send answer"
            >
              {sending ? <LoaderCircle className="spin" size={20} /> : <Send size={20} />}
            </button>
            <button
              type="button"
              className="link-button"
              disabled={sending}
              onClick={switchToMicrophone}
            >
              Use the microphone
            </button>
          </form>
        ) : (
          <div className="mic-stack">
            {/* The hint under the mic already asks for the answer after a
                held press; two prompts at once would talk over each other. */}
            {showSpeakUpHint && !holdingForAnswer && (
              <span className="pill pill--nudge" role="status" aria-live="polite">
                Speak up to continue the conversation
              </span>
            )}
            {wrapUp && !showSpeakUpHint && (
              <span className="pill pill--nudge" role="status" aria-live="polite">
                Time to wrap up. Finish your sentence, then press the mic.
              </span>
            )}
            <div className="mic-wrap">
              {chainClock.clock && <ChainRing clock={chainClock.clock} />}
              <button
                ref={micButton}
                className="mic"
                type="button"
                disabled={interactionLocked}
                aria-pressed={state === "listening"}
                aria-label={
                  micStarting
                    ? "Opening the microphone"
                    : state === "listening"
                      ? "Stop and send"
                      : state === "speaking"
                        ? `Interrupt ${speaker} and start speaking`
                        : "Start speaking"
                }
                onClick={pressMic}
              >
                {micStarting ? <LoaderCircle className="spin" size={30} /> : <MicGlyph />}
              </button>
            </div>
            <p className="mic-hint" aria-hidden="true">
              {micHint}
              {spaceWorks && <kbd className="key">Space</kbd>}
            </p>
            {!chainShown && (
              <button
                type="button"
                className="link-button"
                disabled={sending || state === "thinking"}
                onClick={() => void switchToTyping()}
              >
                Type instead
              </button>
            )}
          </div>
        )}
      </div>
    </div>
  );
}

/**
 * How one word of the reply is drawn.
 *
 * Three states while Ella is talking: said, saying, and not yet said. The words
 * ahead are dimmed rather than hidden — they hold their place, so the line
 * never re-wraps as she speaks, they can be read ahead of the voice, and a
 * sentence arriving mid-reply fades in faint instead of appearing at full
 * contrast. When she is not talking, or is talking without timings to follow,
 * the whole reply is drawn plainly.
 */
function wordClass(index: number, spoken: number, following: boolean): string {
  if (!following) return "talk-word";
  if (index === spoken) return "talk-word is-spoken";
  return index < spoken ? "talk-word is-said" : "talk-word is-ahead";
}

function errorMessage(reason: unknown): string {
  if (typeof reason === "string") return reason;
  if (reason instanceof Error) return reason.message;
  return "Something unexpected happened. Please try again.";
}
