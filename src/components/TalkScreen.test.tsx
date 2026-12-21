import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TalkScreen } from "./TalkScreen";
import { bridge } from "../lib/bridge";
import * as speech from "../lib/speech";
import type { ChainMoved, ChainShown, GuessShown, Session, SessionSummary, TurnResult } from "../types";

function fakeMic(supported = true): speech.VoiceCapture {
  const capture: speech.VoiceCapture = {
    supported,
    start: vi.fn().mockResolvedValue(undefined),
    stop: vi.fn().mockResolvedValue({
      samples: [1],
      streamTailSamples: [1],
      sampleRate: 16000,
      transcript: "Two samosas, please.",
    }),
    cancel: vi.fn().mockResolvedValue(undefined),
  };
  vi.spyOn(speech, "createVoiceCapture").mockReturnValue(capture);
  return capture;
}

/** Every line Ella starts, in order. The browser bridge has no Piper, so each
 * is said by the system voice, and the test decides when it ends. */
function linesSaid(): SpeechSynthesisUtterance[] {
  const said: SpeechSynthesisUtterance[] = [];
  vi.spyOn(window.speechSynthesis, "speak").mockImplementation((utterance) => {
    said.push(utterance);
  });
  return said;
}

async function openTalk(onComplete = vi.fn()) {
  const session = await bridge.startSession("street-food");
  render(<TalkScreen session={session} onSessionChange={vi.fn()} onComplete={onComplete} />);
  return session;
}

const finish = (line: SpeechSynthesisUtterance) => act(() => line.onend?.({} as SpeechSynthesisEvent));

/** The clock the screen reads through `performance.now`, moved by hand. */
function handClock(start = 10_000) {
  let now = start;
  vi.spyOn(performance, "now").mockImplementation(() => now);
  return {
    advance(ms: number) {
      now += ms;
    },
  };
}

/** The learner says something: the mic's level stays up for half a second,
 * a block every 43 ms as at 48 kHz. */
function speakInto(mic: speech.VoiceCapture, clock: ReturnType<typeof handClock>) {
  const onLevel = vi.mocked(mic.start).mock.calls.at(-1)?.[1];
  act(() => {
    for (let block = 0; block < 12; block += 1) {
      clock.advance(43);
      onLevel?.(0.4);
    }
  });
}

beforeEach(async () => {
  window.localStorage.clear();
  await bridge.saveLearner("Meera", 15);
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("a long answer", () => {
  it("is asked to wrap up 45 seconds after the mic first heard it", async () => {
    const clock = handClock();
    const mic = fakeMic();
    const said = linesSaid();
    await openTalk();
    finish(said[0]);
    await screen.findByRole("button", { name: "Stop and send" });

    speakInto(mic, clock);
    clock.advance(44_000);
    speakInto(mic, clock);
    // The screen looks twice a second.
    await act(() => new Promise((resolve) => setTimeout(resolve, 600)));
    expect(screen.queryByText(/time to wrap up/i)).not.toBeInTheDocument();

    clock.advance(1_000);
    speakInto(mic, clock);
    expect(await screen.findByText(/time to wrap up/i)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Stop and send" }));
    await waitFor(() => expect(screen.queryByText(/time to wrap up/i)).not.toBeInTheDocument());
  });
});

describe("the mic after Ella speaks", () => {
  it("opens by itself once Ella has finished her line", async () => {
    const mic = fakeMic();
    const said = linesSaid();
    await openTalk();
    expect(said).toHaveLength(1);
    expect(screen.getByRole("button", { name: "Interrupt Ella and start speaking" })).toBeInTheDocument();
    expect(mic.start).not.toHaveBeenCalled();

    finish(said[0]);
    expect(await screen.findByRole("button", { name: "Stop and send" })).toBeInTheDocument();
    expect(mic.start).toHaveBeenCalledOnce();
  });

  it("stays closed when her line could not be played", async () => {
    const mic = fakeMic();
    const said = linesSaid();
    await openTalk();

    act(() => said[0].onerror?.({} as SpeechSynthesisErrorEvent));
    expect(await screen.findByRole("alert")).toHaveTextContent(/could not play this aloud/i);
    expect(screen.getByRole("button", { name: "Start speaking" })).toBeInTheDocument();
    expect(mic.start).not.toHaveBeenCalled();
  });

  it("stays closed where there is no microphone, rather than switching to typing", async () => {
    const mic = fakeMic(false);
    const said = linesSaid();
    await openTalk();

    finish(said[0]);
    expect(screen.getByRole("button", { name: "Start speaking" })).toBeInTheDocument();
    expect(screen.queryByLabelText("Your answer")).not.toBeInTheDocument();
    expect(mic.start).not.toHaveBeenCalled();
  });

  it("stays closed for a learner who is typing", async () => {
    const mic = fakeMic();
    const said = linesSaid();
    await openTalk();
    finish(said[0]);
    await screen.findByRole("button", { name: "Stop and send" });

    fireEvent.click(screen.getByRole("button", { name: "Type instead" }));
    await waitFor(() => expect(mic.cancel).toHaveBeenCalled());
    fireEvent.change(screen.getByLabelText("Your answer"), { target: { value: "Two samosas, please." } });
    fireEvent.click(screen.getByRole("button", { name: "Send answer" }));
    await waitFor(() => expect(said).toHaveLength(2));

    finish(said[1]);
    expect(screen.getByLabelText("Your answer")).toBeInTheDocument();
    expect(mic.start).toHaveBeenCalledOnce();
  });

  it("stays closed after the line that closes the talk, which goes on to the summary", async () => {
    const clock = handClock();
    const mic = fakeMic();
    const said = linesSaid();
    const onComplete = vi.fn();
    const session = await openTalk(onComplete);
    const reply = await bridge.sendTextTurn(session.id, "Two samosas, please.");
    const summary: SessionSummary = {
      session_id: session.id,
      topic_label: session.topic_label,
      turns: 1,
      headline: "Ordered street food",
      encouragement: "Well done.",
      short: true,
    };
    vi.spyOn(bridge, "sendVoiceTurn").mockResolvedValue({ ...reply, session_summary: summary });
    finish(said[0]);
    await screen.findByRole("button", { name: "Stop and send" });
    speakInto(mic, clock);

    fireEvent.click(screen.getByRole("button", { name: "Stop and send" }));
    await waitFor(() => expect(said).toHaveLength(2));
    expect(onComplete).not.toHaveBeenCalled();

    finish(said[1]);
    expect(onComplete).toHaveBeenCalledWith(summary);
    expect(mic.start).toHaveBeenCalledOnce();
  });

  it("puts down an open answer to hear the line again, then opens once more", async () => {
    const mic = fakeMic();
    const said = linesSaid();
    await openTalk();
    finish(said[0]);
    await screen.findByRole("button", { name: "Stop and send" });

    fireEvent.click(screen.getByRole("button", { name: "Hear it again" }));
    expect(said).toHaveLength(2);
    expect(said[1].text).toBe(said[0].text);
    expect(screen.getByRole("button", { name: "Interrupt Ella and start speaking" })).toBeInTheDocument();
    await waitFor(() => expect(mic.cancel).toHaveBeenCalled());
    expect(mic.stop).not.toHaveBeenCalled();

    finish(said[1]);
    expect(await screen.findByRole("button", { name: "Stop and send" })).toBeInTheDocument();
    expect(mic.start).toHaveBeenCalledTimes(2);
  });
});

describe("pressing the mic once it has opened by itself", () => {
  // A learner used to pressing to answer presses as it opens: on the Windows
  // test laptop that sent a fraction of a second of silence, and Ella said she
  // could not hear them, 9 times in 58 answers.
  async function openedByItself() {
    const clock = handClock();
    const mic = fakeMic();
    const said = linesSaid();
    await openTalk();
    finish(said[0]);
    await screen.findByRole("button", { name: "Stop and send" });
    return { clock, mic, said };
  }

  const press = () => fireEvent.click(screen.getByRole("button", { name: "Stop and send" }));

  it("keeps listening when pressed before it has heard anything, and sends at a later press", async () => {
    const { clock, mic, said } = await openedByItself();
    press();
    expect(screen.getByRole("status")).toHaveTextContent(/still listening/i);
    expect(screen.getByRole("button", { name: "Stop and send" })).toBeInTheDocument();
    expect(mic.stop).not.toHaveBeenCalled();

    clock.advance(1_000);
    press();
    await waitFor(() => expect(mic.stop).toHaveBeenCalledOnce());
    await waitFor(() => expect(said).toHaveLength(2));
  });

  it("takes a double press, or a click and Space together, as one press", async () => {
    const { clock, mic } = await openedByItself();
    press();
    clock.advance(150);
    press();
    clock.advance(150);
    fireEvent.keyDown(window, { code: "Space" });
    expect(mic.stop).not.toHaveBeenCalled();
    expect(screen.getByRole("status")).toHaveTextContent(/still listening/i);
  });

  it("sends at the first press once it has heard the learner", async () => {
    const { clock, mic } = await openedByItself();
    speakInto(mic, clock);
    press();
    await waitFor(() => expect(mic.stop).toHaveBeenCalledOnce());
  });

  it("does not take a click or a knock for the learner", async () => {
    const { clock, mic } = await openedByItself();
    const onLevel = vi.mocked(mic.start).mock.calls.at(-1)?.[1];
    for (let knock = 0; knock < 6; knock += 1) {
      clock.advance(400);
      onLevel?.(0.9);
    }
    press();
    expect(mic.stop).not.toHaveBeenCalled();
    expect(screen.getByRole("status")).toHaveTextContent(/still listening/i);
  });

  it("puts the usual hint back once it hears the answer begin", async () => {
    const { clock, mic } = await openedByItself();
    press();
    expect(screen.getByRole("status")).toHaveTextContent(/still listening/i);

    speakInto(mic, clock);
    expect(screen.getByRole("status")).toHaveTextContent("Listening… press again when you finish");
  });

  it("sends at the first press when the learner opened it", async () => {
    const mic = fakeMic();
    linesSaid();
    await openTalk();

    fireEvent.click(screen.getByRole("button", { name: "Interrupt Ella and start speaking" }));
    fireEvent.click(await screen.findByRole("button", { name: "Stop and send" }));
    await waitFor(() => expect(mic.stop).toHaveBeenCalledOnce());
  });
});

describe("Word of the day's card", () => {
  const BRAVE = { text: "brave", meaning: "Brave means not afraid.", forms: ["brave", "bravely"] };

  it("has Ella say the word, with her wave on its disc while she does", async () => {
    const said = linesSaid();
    const opened = await bridge.startSession("street-food");
    const session = {
      ...opened,
      topic_id: "word-of-the-day",
      topic_label: "Word of the day",
      word: BRAVE,
      messages: [{ ...opened.messages[0], content: "Hi Meera! Today's word is brave. Do you know what it means?" }],
    };
    const speakWord = vi.fn().mockResolvedValue({ audio: null, speech_words: [], streamed_segments: 0 });
    (bridge as { speakWord?: unknown }).speakWord = speakWord;
    try {
      render(<TalkScreen session={session} onSessionChange={vi.fn()} onComplete={vi.fn()} />);
      await finish(said[0]);
      const disc = screen.getByRole("button", { name: "Hear “brave”" });
      fireEvent.click(disc);
      await waitFor(() => expect(said).toHaveLength(2));
      expect(speakWord).toHaveBeenCalledWith(session.id);
      expect(said[1].text).toBe("brave");
      expect(disc).toHaveClass("is-saying");
      await finish(said[1]);
      expect(disc).not.toHaveClass("is-saying");
    } finally {
      delete (bridge as { speakWord?: unknown }).speakWord;
    }
  });

  it("is not on any other talk", async () => {
    await openTalk();
    expect(screen.queryByRole("region", { name: /today’s word/i })).not.toBeInTheDocument();
    expect(document.querySelector(".is-todays-word")).toBeNull();
  });
});

describe("a window closed to the tray", () => {
  type TrayBridge = {
    onWindowHidden?: (handler: () => void) => Promise<() => void>;
    onWindowShown?: (handler: () => void) => Promise<() => void>;
  };

  afterEach(() => {
    delete (bridge as TrayBridge).onWindowHidden;
    delete (bridge as TrayBridge).onWindowShown;
  });

  it("does not say a reply that arrives after it hid, nor open the mic for it", async () => {
    const clock = handClock();
    const mic = fakeMic();
    const said = linesSaid();
    let hide = () => {};
    Object.assign(bridge as TrayBridge, {
      onWindowHidden: async (handler: () => void) => {
        hide = handler;
        return () => {};
      },
      onWindowShown: async () => () => {},
    });
    const session = await openTalk();
    const reply = await bridge.sendTextTurn(session.id, "Two samosas, please.");
    let answer: (result: typeof reply) => void = () => {};
    vi.spyOn(bridge, "sendVoiceTurn").mockReturnValue(new Promise((resolve) => (answer = resolve)));
    finish(said[0]);
    await screen.findByRole("button", { name: "Stop and send" });
    speakInto(mic, clock);
    fireEvent.click(screen.getByRole("button", { name: "Stop and send" }));
    await waitFor(() => expect(bridge.sendVoiceTurn).toHaveBeenCalled());

    act(() => hide());
    await act(async () => answer(reply));

    // Let the turn settle: without the window hidden, it would be said now.
    await act(async () => new Promise((settled) => setTimeout(settled, 50)));
    expect(said).toHaveLength(1);
    expect(mic.start).toHaveBeenCalledOnce();
  });
});


describe("Guess it on the talk screen", () => {
  const SHOWN: GuessShown = {
    game: "ella",
    phase: "write",
    scene: "animal",
    island: false,
    step: 0,
    asked: 0,
    max: 12,
    guess: null,
    word: null,
    result: null,
    fit: null,
    note: "",
    score: { you: 0, ella: 0 },
    next: null,
  };

  /** A Guess it talk, its game at `shown`, Ella's last line `line`, kept in
   * step with what the screen makes of it. */
  async function openGuess(shown: Partial<GuessShown>, line = "Let's play! Think of an animal and write it down.") {
    const opened = await bridge.startSession("street-food");
    const session: Session = {
      ...opened,
      topic_id: "guess-it",
      topic_label: "Guess it",
      guess: { ...SHOWN, ...shown },
      messages: [{ ...opened.messages[0], content: line }],
    };
    function Harness() {
      const [now, setNow] = useState(session);
      return <TalkScreen session={now} onSessionChange={setNow} onComplete={vi.fn()} />;
    }
    render(<Harness />);
    return session;
  }

  function turn(session: Session, said: string, line: string, guess: Partial<GuessShown>): TurnResult {
    const message = (speaker: "learner" | "ella", content: string) => ({
      id: `${speaker}-${content}`,
      speaker,
      content,
      turn: 1,
      created_at: "2026-12-17T10:00:00Z",
    });
    return {
      learner_message: message("learner", said),
      ella_message: message("ella", line),
      suggested_complete: false,
      streamed_segments: 0,
      speech_words: [],
      guess: { ...SHOWN, ...guess },
    };
  }

  it("keeps the mic closed while the learner writes, and moves the game on I've got one", async () => {
    const mic = fakeMic();
    const said = linesSaid();
    const guessNext = vi.fn().mockResolvedValue({
      ella_message: { id: "q1", speaker: "ella", content: "Okay! Does it live in water?", turn: 0, created_at: "now" },
      guess: { ...SHOWN, phase: "ask", step: 1, asked: 1 },
      spoken: { audio: null, speech_words: [], streamed_segments: 0 },
    });
    vi.spyOn(bridge, "guessNext").mockImplementation(guessNext);
    const session = await openGuess({});
    finish(said[0]);
    expect(mic.start).not.toHaveBeenCalled();
    expect(screen.getByText("Guessing")).toBeInTheDocument();
    const ready = screen.getByRole("button", { name: "I've got one" });
    expect(ready).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Your thing"), { target: { value: "tiger" } });
    fireEvent.click(ready);
    await waitFor(() => expect(guessNext).toHaveBeenCalledWith(session.id, 0));
    // Her first question, said; the card shows the learner's thing to them alone.
    await waitFor(() => expect(said).toHaveLength(2));
    expect(said[1].text).toBe("Okay! Does it live in water?");
    expect(screen.getByTestId("guess-progress")).toHaveTextContent("tiger");
    expect(screen.getByTestId("guess-progress")).toHaveTextContent("Question 1 of 12");
    expect(document.querySelector(".talk-copy")).not.toHaveClass("is-guess-end");
    // While she asks, the stage closes up round the game's card.
    expect(document.querySelector(".talk-copy")).toHaveClass("is-guess-play");
    finish(said[1]);
    // Now an answer is asked for: the mic opens.
    await waitFor(() => expect(mic.start).toHaveBeenCalledOnce());
  });

  it("lets a beginner hear the starters Ella's question may be answered with", async () => {
    const said = linesSaid();
    const session = await openGuess(
      { phase: "ask", step: 1, asked: 1, starters: ["Yes, it is.", "No, it isn't."] },
      "Does it live in water?",
    );
    const speak = vi.fn().mockResolvedValue({ audio: null, speech_words: [], streamed_segments: 0 });
    (bridge as { speakGuessStarter?: unknown }).speakGuessStarter = speak;
    try {
      await finish(said[0]);
      // Beside "Hear it again", in one row.
      const row = screen.getByRole("button", { name: /hear it again/i }).parentElement!;
      expect(row).toHaveClass("talk-hints", "has-starters");
      expect(row).toContainElement(screen.getByRole("group", { name: "You could start with" }));
      const no = screen.getByRole("button", { name: "Hear “No, it isn't.”" });
      fireEvent.click(no);
      await waitFor(() => expect(said).toHaveLength(2));
      // The backend is asked for it by its place, and says only that.
      expect(speak).toHaveBeenCalledWith(session.id, 1);
      expect(said[1].text).toBe("No, it isn't.");
      expect(no).toHaveClass("is-saying");
      expect(screen.getByRole("button", { name: "Hear “Yes, it is.”" })).not.toHaveClass("is-saying");
      await finish(said[1]);
      expect(no).not.toHaveClass("is-saying");
    } finally {
      delete (bridge as { speakGuessStarter?: unknown }).speakGuessStarter;
    }
  });

  it("shows no starters to anyone the game offers none", async () => {
    await openGuess({ phase: "ask", step: 1, asked: 1 }, "Does it live in water?");
    expect(screen.queryByRole("group", { name: "You could start with" })).not.toBeInTheDocument();
    expect(document.querySelector(".talk-hints")).not.toHaveClass("has-starters");
  });

  it("never opens the mic on Space while the game's buttons show", async () => {
    const mic = fakeMic();
    const said = linesSaid();
    await openGuess({ phase: "guess", step: 1, asked: 4, guess: "cat" }, "Is it a cat?");
    await finish(said[0]);
    fireEvent.keyDown(window, { code: "Space" });
    expect(mic.start).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Yes, that's it!" })).toBeInTheDocument();
  });

  it("answers Ella's guess with Yes and No, never the mic", async () => {
    const mic = fakeMic();
    const said = linesSaid();
    const session = await openGuess({ phase: "guess", step: 1, asked: 4, guess: "cat" }, "Is it a cat?");
    const send = vi
      .spyOn(bridge, "sendTextTurn")
      .mockResolvedValue(turn(session, "Yes, that's it!", "Yes! A cat! I knew it.", { phase: "end", step: 1, asked: 4, result: "got", word: "cat", score: { you: 0, ella: 1 }, next: "you" }));
    finish(said[0]);
    expect(mic.start).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Yes, that's it!" }));
    await waitFor(() => expect(send).toHaveBeenCalledWith(session.id, "Yes, that's it!", true));
    // The game's end: her line on its card, and the score.
    const end = await screen.findByTestId("guess-end");
    expect(end).toHaveTextContent("Ella got it in 4");
    expect(end).toHaveTextContent("Yes! A cat! I knew it.");
    expect(screen.getByLabelText("Score: you 0, Ella 1")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Now you guess" })).toBeInTheDocument();
    // The stage closes up round the tall card, but only at a game's end.
    expect(document.querySelector(".talk-copy")).toHaveClass("is-guess-end");
    expect(document.querySelector(".talk-copy")).not.toHaveClass("is-guess-play");
  });

  // On a laptop with no mic too: the game must not wait there for a send
  // that never comes, with only "End talk" left to press.
  it.each([
    ["with a mic", true],
    ["with no mic", false],
  ])("sends what was written by itself once Ella has given up, %s", async (_, mic) => {
    fakeMic(mic);
    const said = linesSaid();
    const session = await openGuess({ phase: "write" });
    finish(said[0]);
    fireEvent.change(screen.getByLabelText("Your thing"), { target: { value: "tiger" } });
    // As though "I've got one" had taken the game to her last guess.
    vi.spyOn(bridge, "guessNext").mockResolvedValue({
      ella_message: { id: "q12", speaker: "ella", content: "Is it a lion?", turn: 11, created_at: "now" },
      guess: { ...SHOWN, phase: "guess", step: 1, asked: 12, guess: "lion" },
      spoken: { audio: null, speech_words: [], streamed_segments: 0 },
    });
    fireEvent.click(screen.getByRole("button", { name: "I've got one" }));
    await waitFor(() => expect(said).toHaveLength(2));
    finish(said[1]);
    const send = vi
      .spyOn(bridge, "sendTextTurn")
      .mockResolvedValueOnce(turn(session, "No, it isn't.", "I give up! What was it?", { phase: "reveal", step: 1, asked: 12 }))
      .mockResolvedValueOnce(
        turn(session, "tiger", "A tiger? I didn't think of that!", {
          phase: "end",
          step: 1,
          asked: 12,
          result: "stumped",
          word: "tiger",
          fit: true,
          note: "A tiger is an animal. Good pick!",
          score: { you: 1, ella: 0 },
        }),
      );
    fireEvent.click(screen.getByRole("button", { name: "No" }));
    await waitFor(() => expect(send).toHaveBeenCalledWith(session.id, "No, it isn't.", true));
    // "I give up! What was it?", said; once she has said it, the thing goes.
    await waitFor(() => expect(said).toHaveLength(3));
    expect(said[2].text).toBe("I give up! What was it?");
    expect(send).toHaveBeenCalledTimes(1);
    finish(said[2]);
    await waitFor(() => expect(send).toHaveBeenLastCalledWith(session.id, "tiger", true));
    const end = await screen.findByTestId("guess-end");
    expect(end).toHaveTextContent("You stumped Ella!");
    expect(end).toHaveTextContent("A tiger is an animal. Good pick!");
  });

  // Hidden while she says "I give up!", her line never plays to its end, so
  // nothing sends the thing by itself: "Show my thing" must be there to press.
  it("offers Show my thing when the window hid while Ella gave up", async () => {
    type TrayBridge = {
      onWindowHidden?: (handler: () => void) => Promise<() => void>;
      onWindowShown?: (handler: () => void) => Promise<() => void>;
    };
    let hide = () => {};
    Object.assign(bridge as TrayBridge, {
      onWindowHidden: async (handler: () => void) => {
        hide = handler;
        return () => {};
      },
      onWindowShown: async () => () => {},
    });
    try {
      fakeMic(true);
      const said = linesSaid();
      const session = await openGuess({ phase: "write" });
      finish(said[0]);
      fireEvent.change(screen.getByLabelText("Your thing"), { target: { value: "tiger" } });
      vi.spyOn(bridge, "guessNext").mockResolvedValue({
        ella_message: { id: "q12", speaker: "ella", content: "Is it a lion?", turn: 11, created_at: "now" },
        guess: { ...SHOWN, phase: "guess", step: 1, asked: 12, guess: "lion" },
        spoken: { audio: null, speech_words: [], streamed_segments: 0 },
      });
      fireEvent.click(screen.getByRole("button", { name: "I've got one" }));
      await waitFor(() => expect(said).toHaveLength(2));
      finish(said[1]);
      const send = vi
        .spyOn(bridge, "sendTextTurn")
        .mockResolvedValueOnce(turn(session, "No, it isn't.", "I give up! What was it?", { phase: "reveal", step: 1, asked: 12 }))
        .mockResolvedValueOnce(
          turn(session, "tiger", "A tiger? I didn't think of that!", {
            phase: "end",
            step: 1,
            asked: 12,
            result: "stumped",
            word: "tiger",
            fit: true,
            score: { you: 1, ella: 0 },
          }),
        );
      fireEvent.click(screen.getByRole("button", { name: "No" }));
      await waitFor(() => expect(said).toHaveLength(3));
      // The window hides before her line ends.
      act(() => hide());
      await act(async () => new Promise((settled) => setTimeout(settled, 50)));
      expect(send).toHaveBeenCalledTimes(1);
      fireEvent.click(await screen.findByRole("button", { name: "Show my thing" }));
      await waitFor(() => expect(send).toHaveBeenLastCalledWith(session.id, "tiger", true));
      expect(await screen.findByTestId("guess-end")).toHaveTextContent("You stumped Ella!");
    } finally {
      delete (bridge as TrayBridge).onWindowHidden;
      delete (bridge as TrayBridge).onWindowShown;
    }
  });

  it("ends the talk on Done at a game's end", async () => {
    linesSaid();
    const onComplete = vi.fn();
    const opened = await bridge.startSession("street-food");
    const session: Session = { ...opened, guess: { ...SHOWN, phase: "end", result: "found", word: "mango", next: "ella" } };
    const complete = vi.spyOn(bridge, "completeSession").mockResolvedValue({ session_id: session.id } as SessionSummary);
    render(<TalkScreen session={session} onSessionChange={vi.fn()} onComplete={onComplete} />);
    expect(screen.getByRole("button", { name: "Play again" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    await waitFor(() => expect(complete).toHaveBeenCalledWith(session.id));
    expect(onComplete).toHaveBeenCalled();
  });
});

describe("Word chain on the talk screen", () => {
  // A turn of a fifth of a second, so the clock runs out in the test.
  const SHOWN: ChainShown = {
    phase: "turn",
    step: 0,
    round: 1,
    rounds: 5,
    seconds: 0.2,
    letter: "t",
    links: [{ by: "ella", word: "cat", meaning: "a small animal" }],
    heard: null,
    result: null,
    missed: null,
    could: null,
  };
  const wait = (ms: number) => act(() => new Promise((resolve) => setTimeout(resolve, ms)));

  /** A Word chain talk, its game at `shown`, kept in step with what the screen makes of it. */
  async function openChain(shown: Partial<ChainShown>, line = "My word: cat.") {
    const opened = await bridge.startSession("street-food");
    const session: Session = {
      ...opened,
      topic_id: "word-chain",
      topic_label: "Word chain",
      chain: { ...SHOWN, ...shown },
      messages: [{ ...opened.messages[0], content: line }],
    };
    const onComplete = vi.fn();
    function Harness() {
      const [now, setNow] = useState(session);
      return <TalkScreen session={now} onSessionChange={setNow} onComplete={onComplete} />;
    }
    render(<Harness />);
    return { session, onComplete };
  }

  function moved(id: string, content: string, chain: Partial<ChainShown>): ChainMoved {
    return {
      ella_message: { id, speaker: "ella" as const, content, turn: 1, created_at: "now" },
      chain: { ...SHOWN, ...chain },
      spoken: { audio: null, speech_words: [], streamed_segments: 0 },
    };
  }

  it("spells Ella's word out with its last letter lit, and never offers typing", async () => {
    fakeMic();
    const said = linesSaid();
    await openChain({ links: [...SHOWN.links, { by: "you", word: "tiger" }, { by: "ella", word: "rabbit", meaning: "a small animal" }], letter: "t", round: 2 });
    const card = screen.getByTestId("chain-card");
    expect(screen.getByText("Playing")).toBeInTheDocument();
    expect(screen.getByRole("img", { name: "rabbit" })).toBeInTheDocument();
    expect([...card.querySelectorAll(".chain-tiles .chain-tile")].map((tile) => tile.className)).toEqual([
      ...Array(5).fill("chain-tile is-plain"),
      "chain-tile is-lit",
    ]);
    expect(card).toHaveTextContent("Your word starts with");
    expect(screen.getByRole("img", { name: "1 of 5" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Type instead" })).not.toBeInTheDocument();
    finish(said[0]);
    expect(await screen.findByRole("button", { name: "Stop and send" })).toBeInTheDocument();
    expect(screen.getByTestId("chain-ring")).toBeInTheDocument();
  });

  it("shows the word heard that was no word, to be said again", async () => {
    await openChain({ heard: "tigr" });
    expect(screen.getByText("Ella heard")).toBeInTheDocument();
    expect(screen.getByRole("img", { name: "tigr" })).toBeInTheDocument();
  });

  it("waits while Ella speaks, then sends the word being said once the time is up", async () => {
    const mic = fakeMic();
    const said = linesSaid();
    const chainNext = vi.spyOn(bridge, "chainNext");
    const send = vi.spyOn(bridge, "sendVoiceTurn").mockResolvedValue({
      learner_message: { id: "l1", speaker: "learner", content: "tiger", turn: 1, created_at: "now" },
      ella_message: { id: "e1", speaker: "ella", content: "Nice! My word: rabbit.", turn: 1, created_at: "now" },
      suggested_complete: false,
      streamed_segments: 0,
      speech_words: [],
      chain: { ...SHOWN, step: 1, round: 2, links: [...SHOWN.links, { by: "you", word: "tiger" }, { by: "ella", word: "rabbit" }] },
    } as TurnResult);
    const { session } = await openChain({});
    // Her line takes longer than the turn: the clock waits for it.
    await wait(400);
    expect(chainNext).not.toHaveBeenCalled();
    finish(said[0]);
    await screen.findByRole("button", { name: "Stop and send" });
    await waitFor(() => expect(send).toHaveBeenCalledWith(expect.objectContaining({ sessionId: session.id })));
    expect(mic.stop).toHaveBeenCalled();
    expect(chainNext).not.toHaveBeenCalled();
  });

  it("tells Ella the time ran out once, with the mic shut, and the new turn has the whole time", async () => {
    fakeMic(false);
    const said = linesSaid();
    const chainNext = vi
      .spyOn(bridge, "chainNext")
      .mockResolvedValue(moved("late", "Time's up! You could say tiger.", { phase: "end", step: 1, result: "late", letter: null, round: 0, could: "tiger" }));
    const { session } = await openChain({});
    finish(said[0]);
    await waitFor(() => expect(chainNext).toHaveBeenCalledWith(session.id, 0));
    await waitFor(() => expect(said).toHaveLength(2));
    expect(said[1].text).toBe("Time's up! You could say tiger.");
    expect(chainNext).toHaveBeenCalledOnce();
    expect(await screen.findByTestId("chain-end")).toBeInTheDocument();
  });

  it("says nothing of a silent mic once the time is up: the time-up line follows, on screen alone", async () => {
    fakeMic();
    const said = linesSaid();
    const send = vi.spyOn(bridge, "sendVoiceTurn").mockRejectedValue(new Error("NO_SPEECH_DETECTED"));
    const chainNext = vi
      .spyOn(bridge, "chainNext")
      .mockResolvedValue(moved("late", "Time's up! You could say tiger.", { phase: "end", step: 1, result: "late", letter: null, round: 0, could: "tiger" }));
    const { session } = await openChain({});
    finish(said[0]);
    await screen.findByRole("button", { name: "Stop and send" });
    await waitFor(() => expect(send).toHaveBeenCalledWith(expect.objectContaining({ sessionId: session.id })));
    await waitFor(() => expect(chainNext).toHaveBeenCalledWith(session.id, 0));
    await waitFor(() => expect(said.map((line) => line.text)).toContain("Time's up! You could say tiger."));
    expect(said.map((line) => line.text)).not.toContain("I couldn't quite hear that, could you try again?");
    expect(screen.queryByText(/couldn't quite hear/)).not.toBeInTheDocument();
    expect(chainNext).toHaveBeenCalledOnce();
  });

  it("says the game needs the microphone when it cannot open, not to type", async () => {
    const mic = fakeMic();
    vi.mocked(mic.start).mockRejectedValue(new Error("Permission denied."));
    const said = linesSaid();
    await openChain({});
    finish(said[0]);
    expect(await screen.findByText("I could not open the microphone (permission denied). Word chain needs the microphone.")).toBeInTheDocument();
    expect(screen.queryByText(/Type your answer instead/)).not.toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
  });

  it("ends a game on its chain, Ella's words a click from what they mean, then Try again or Done", async () => {
    const mic = fakeMic();
    const said = linesSaid();
    const complete = vi.spyOn(bridge, "completeSession");
    const chainNext = vi
      .spyOn(bridge, "chainNext")
      .mockResolvedValue(moved("again", "Here we go! My word: sun.", { step: 2, links: [{ by: "ella", word: "sun", meaning: "the star" }], letter: "n" }));
    const { session } = await openChain(
      {
        phase: "end",
        step: 1,
        round: 1,
        letter: null,
        result: "letter",
        missed: "apple",
        links: [...SHOWN.links, { by: "you", word: "tiger" }, { by: "ella", word: "rabbit", meaning: "a small animal with long ears" }],
      },
      "Apple starts with A, not T.",
    );
    finish(said[0]);
    const end = screen.getByTestId("chain-end");
    expect(end).toHaveTextContent("Click Ella's words to see what they mean.");
    expect(end.querySelector(".chain-chip.is-missed")).toHaveTextContent("apple");
    // What one of Ella's words means opens in a bubble under it, the note
    // staying as it was, and closes on a click anywhere else, or Esc.
    const rabbit = screen.getByRole("button", { name: "rabbit: what it means" });
    fireEvent.click(rabbit);
    expect(rabbit).toHaveAttribute("aria-expanded", "true");
    expect(rabbit.parentElement?.querySelector(".chain-meaning")).toHaveTextContent("rabbita small animal with long ears");
    expect(end).toHaveTextContent("Click Ella's words to see what they mean.");
    fireEvent.mouseDown(document.body);
    expect(end.querySelector(".chain-meaning")).toBeNull();
    fireEvent.click(rabbit);
    fireEvent.keyDown(window, { key: "Escape" });
    expect(end.querySelector(".chain-meaning")).toBeNull();
    fireEvent.click(rabbit);
    fireEvent.mouseDown(rabbit);
    fireEvent.click(rabbit);
    expect(end.querySelector(".chain-meaning")).toBeNull();
    // Neither the mic nor Space: the game's buttons are next.
    fireEvent.keyDown(window, { code: "Space" });
    expect(mic.start).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(chainNext).toHaveBeenCalledWith(session.id, 1));
    expect(await screen.findByTestId("chain-card")).toBeInTheDocument();
    expect(complete).not.toHaveBeenCalled();
  });

  it("offers Play again after a win, and Done ends the talk", async () => {
    const complete = vi.spyOn(bridge, "completeSession");
    const { session } = await openChain({ phase: "end", step: 5, letter: null, result: "won" }, "You won!");
    expect(screen.getByRole("button", { name: "Play again" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    await waitFor(() => expect(complete).toHaveBeenCalledWith(session.id));
  });
});
