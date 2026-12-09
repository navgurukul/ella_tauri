import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TalkScreen } from "./TalkScreen";
import { bridge } from "../lib/bridge";
import * as speech from "../lib/speech";
import type { SessionSummary } from "../types";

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

