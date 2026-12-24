import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SpeechPlaybackCallbacks } from "../lib/speech";

const playing = vi.hoisted(() => ({ callbacks: null as SpeechPlaybackCallbacks | null, stopped: 0 }));
vi.mock("../lib/speech", async (actual) => ({
  ...(await actual<typeof import("../lib/speech")>()),
  speakText: (_text: string, _audio: unknown, callbacks: SpeechPlaybackCallbacks = {}) => {
    playing.callbacks = callbacks;
    callbacks.onStart?.();
    return () => {
      playing.stopped += 1;
    };
  },
}));

import { INTRO_CARD_MS, INTRO_HELLO_MS, INTRO_PICK_MS, INTRO_QUESTIONS, OnboardingIntro } from "./OnboardingIntro";
import type { SpokenLine } from "../types";

beforeEach(() => {
  vi.useFakeTimers();
  playing.callbacks = null;
  playing.stopped = 0;
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

function intro(props: Partial<Parameters<typeof OnboardingIntro>[0]> = {}) {
  const answer = vi.fn(async () => ({}));
  const back = vi.fn();
  const done = vi.fn();
  render(<OnboardingIntro name="Asha" answers={{}} onAnswer={answer} onBack={back} onDone={done} {...props} />);
  return { answer, back, done };
}

const page = () => Number(document.querySelector("[data-screen='onboarding-intro']")?.getAttribute("data-page"));

async function wait(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

describe("Ella's introduction, as Mobile's", () => {
  it("says hello by name, then shows each card in turn, each going on by itself when its time is up", async () => {
    intro();
    expect(screen.getByText("Hi Asha! I'm Ella.")).toBeInTheDocument();
    expect(screen.getByText("I'll help you speak English.")).toBeInTheDocument();
    expect(screen.getByRole("list", { name: "Page 1 of 8" })).toBeInTheDocument();
    await wait(INTRO_HELLO_MS - 10);
    expect(page()).toBe(0);
    await wait(20);
    expect(screen.getByText("I'm your English friend.")).toBeInTheDocument();
    expect(screen.getByText("Tap to go on")).toBeInTheDocument();
    await wait(INTRO_CARD_MS);
    expect(screen.getByText("Tap to go on").previousSibling).toHaveTextContent("Say it your way. Mistakes are okay.");
    // A tap goes on sooner.
    fireEvent.click(screen.getByText("Tap the mic and speak."));
    expect(screen.getByText("Stuck somewhere? I'm here to help.")).toBeInTheDocument();
  });

  it("waits for Ella to finish saying a card, and lights up each word as she says it", async () => {
    const line: SpokenLine = {
      audio: { base64: "AAAA", mime_type: "audio/wav" } as SpokenLine["audio"],
      speech_words: [
        { text: "Hi", start_ms: 0, end_ms: 200 },
        { text: "Asha!", start_ms: 200, end_ms: 600 },
        { text: "I'm", start_ms: 600, end_ms: 800 },
      ],
      speech_phonemes: [],
      streamed_segments: 1,
    };
    const speak = vi.fn(async () => line);
    intro({ onSpeak: speak });
    await wait(0);
    expect(speak).toHaveBeenCalledWith(0);
    await wait(300);
    const words = document.querySelectorAll(".intro__hello-title .intro-word");
    expect(words[1]).toHaveClass("is-now");
    expect(words[0]).toHaveClass("is-said");
    expect(words[2]).toHaveClass("is-ahead");

    await wait(INTRO_HELLO_MS);
    expect(page()).toBe(0);
    act(() => playing.callbacks?.onEnd?.());
    await wait(0);
    expect(page()).toBe(1);
    expect(speak).toHaveBeenLastCalledWith(1);
  });

  it("keeps a choice as it is tapped, shows it picked, then goes on; Skip drops an answer and goes on", async () => {
    const { answer } = intro();
    for (let card = 0; card < 5; card += 1) fireEvent.click(document.querySelector(".intro__tap")!);
    expect(screen.getByRole("heading", { name: "What is your mother tongue?" })).toBeInTheDocument();
    expect(screen.getAllByRole("button", { pressed: false })).toHaveLength(11);
    fireEvent.click(screen.getByRole("button", { name: "Tamil · தமிழ்" }));
    expect(answer).toHaveBeenCalledWith("mother_tongue", "tamil");
    expect(screen.getByRole("button", { name: "Tamil · தமிழ்" })).toHaveAttribute("aria-pressed", "true");
    await wait(INTRO_PICK_MS);
    expect(screen.getByRole("heading", { name: "When do you want to practise English?" })).toBeInTheDocument();

    // Back shows it still picked; Skip then drops it.
    fireEvent.click(screen.getByRole("button", { name: "Go back" }));
    expect(screen.getByRole("button", { name: "Tamil · தமிழ்" })).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    expect(answer).toHaveBeenLastCalledWith("mother_tongue", null);
    fireEvent.click(screen.getByRole("button", { name: "Go back" }));
    expect(screen.getByRole("button", { name: "Tamil · தமிழ்" })).toHaveAttribute("aria-pressed", "false");
  });

  it("goes from her hello back to the age step, and on from the last question to the mic check", async () => {
    const { back, done, answer } = intro({ answers: { daily_minutes: 10 } });
    fireEvent.click(screen.getByRole("button", { name: "Go back" }));
    expect(back).toHaveBeenCalledTimes(1);
    for (let tap = 0; tap < 5; tap += 1) fireEvent.click(document.querySelector(".intro__tap")!);
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    expect(screen.getByRole("button", { name: "10 minutes" })).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(screen.getByRole("button", { name: "20 minutes" }));
    await wait(INTRO_PICK_MS);
    expect(answer).toHaveBeenLastCalledWith("daily_minutes", "20");
    expect(done).toHaveBeenCalledTimes(1);
  });

  it("asks only Mobile's three questions, with their choices", () => {
    expect(INTRO_QUESTIONS.map((question) => [question.field, question.choices.length])).toEqual([
      ["mother_tongue", 11],
      ["practice_time", 4],
      ["daily_minutes", 4],
    ]);
  });
});
