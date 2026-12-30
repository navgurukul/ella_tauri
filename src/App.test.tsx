import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App, { NEWS_LOOKS_MS } from "./App";
import { analytics } from "./lib/analytics";
import { AVATARS } from "./lib/avatar";
import { bridge, previewPinHash } from "./lib/bridge";
import { levelsAt } from "./lib/curriculum";
import { dayKey } from "./lib/days";
import { learnerKey, wordsSeenKey } from "./lib/myWords";
import { dayNumber, offeredTopics } from "./lib/topics";
import type {
  AppSnapshot,
  Assessment,
  EllaBridge,
  IntroField,
  OnboardingAnswers,
  PhonemeSpan,
  SpeechSegment,
  StreakGoalStanding,
  TalkPet,
  TurnResult,
} from "./types";
import { goalPledgeKey } from "./lib/streakGoalPledge";

/**
 * Noon on the first day from October 2026 on which a new learner, at Step 1 of
 * A2, is offered Street food stories as today's talk. Home turns its topics
 * one place a day, and the preview's scripted replies know street food, so
 * every test here runs on that day.
 */
function streetFoodDay(): Date {
  const day = new Date(2026, 9, 1, 12);
  while (offeredTopics("A2", [], dayNumber(day))[0].id !== "street-food") day.setDate(day.getDate() + 1);
  return day;
}

beforeEach(() => vi.setSystemTime(streetFoodDay()));
afterEach(() => vi.useRealTimers());

/** Read the current conversation prompt without coupling tests to its markup. */
function promptText(): string {
  return document.querySelector(".talk-prompt")?.textContent ?? "";
}

/** The PIN every learner in these tests chooses. */
const PIN = "1234";

/** Choosing a PIN: the same four numbers twice. `title` is the step's own
 * heading, which also names its field. */
async function choosePin(title = "Choose your PIN", pin = PIN) {
  fireEvent.change(await screen.findByLabelText(title), { target: { value: pin } });
  fireEvent.change(await screen.findByLabelText("Type it once more"), { target: { value: pin } });
}

/** Types `name`'s PIN where Log in or the learner picker asks for it. */
async function typePin(name: string, pin = PIN) {
  fireEvent.change(await screen.findByLabelText(`${name}’s PIN`), { target: { value: pin } });
}

/** A learner saved and signed in with their PIN chosen, as onboarding
 * leaves them, without walking through it. */
async function saveLearner(name: string, age: number) {
  await bridge.saveLearner(name, age);
  return bridge.setPin(PIN);
}

/** Walk the onboarding flow: welcome, name, age, PIN, mic check, placement. */
async function onboard(name: string, age = "14") {
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: /let’s start/i }));

  fireEvent.change(screen.getByLabelText("What should Ella call you?"), { target: { value: name } });
  fireEvent.click(screen.getByRole("button", { name: "Continue" }));

  fireEvent.change(screen.getByLabelText(`And how old are you, ${name}?`), { target: { value: age } });
  fireEvent.click(screen.getByRole("button", { name: "Continue" }));

  await choosePin();
  fireEvent.click(await screen.findByRole("button", { name: /skip this check/i }));
  const skipPlacement = await screen.findByRole("button", { name: "Skip" });
  expect(document.querySelector('[data-screen="onboarding-placement"] .ella--conversation')).toBeInTheDocument();
  fireEvent.click(skipPlacement);
  await screen.findByText(`Namaste, ${name}!`);
}

/** A learner saved on the laptop and signed in, wherever on the ladder the
 * test needs them, as the preview keeps them. */
function seedLearner(place: { level_code: string; step: number; placed: boolean }) {
  window.localStorage.setItem(
    "ella-desktop-state",
    JSON.stringify({
      learner: {
        name: "Asha",
        age: 16,
        level_name: "",
        created_at: "2026-10-01T10:00:00Z",
        pin_hash: previewPinHash(PIN),
        ...place,
      },
      sessions: [],
    }),
  );
}

/** Onboard, then open Talk partners from the sidebar. */
async function openTalkPartners(name: string, age: string) {
  await onboard(name, age);
  fireEvent.click(screen.getByRole("button", { name: "Talk partners" }));
  await screen.findByText("Your mentor");
}

describe("Ella onboarding", () => {
  beforeEach(() => window.localStorage.clear());

  it("collects a name and an age before handing over to the app", async () => {
    await onboard("Aarav", "14");
    expect((await bridge.bootstrap()).learner).toMatchObject({ name: "Aarav", age: 14 });
  });

  it("keeps Continue disabled until each answer is usable", async () => {
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: /let’s start/i }));

    expect(screen.getByRole("button", { name: "Continue" })).toBeDisabled();
    fireEvent.change(screen.getByLabelText("What should Ella call you?"), { target: { value: "A" } });
    expect(screen.getByRole("button", { name: "Continue" })).toBeDisabled();
    fireEvent.change(screen.getByLabelText("What should Ella call you?"), { target: { value: "Asha" } });
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));

    const ageField = screen.getByLabelText("And how old are you, Asha?");
    expect(screen.getByRole("button", { name: "Continue" })).toBeDisabled();
    fireEvent.change(ageField, { target: { value: "1" } });
    expect(screen.getByRole("button", { name: "Continue" })).toBeDisabled();
    fireEvent.change(ageField, { target: { value: "14" } });
    expect(screen.getByRole("button", { name: "Continue" })).toBeEnabled();
  });

  it("lets a learner in through Log in on a laptop nobody has used", async () => {
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: /log in/i }));

    // Nobody is saved, so there is nobody to welcome back: it asks the name.
    expect(screen.getByRole("button", { name: /take me in/i })).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Welcome back! What is your name?"), { target: { value: "Ira" } });
    fireEvent.click(screen.getByRole("button", { name: /take me in/i }));

    // Straight in: no age, no mic check, no first talk. Only a PIN, which
    // every learner has.
    await choosePin("Choose your PIN, Ira");
    await screen.findByText("Namaste, Ira!");
    expect((await bridge.bootstrap()).learner).toMatchObject({ name: "Ira", age: null, has_pin: true });
  });

  it("welcomes the saved learner back by name at Log in", async () => {
    await saveLearner("Meera", 12);
    await bridge.saveAvatarColor("#FF7A00");
    await bridge.logOut();

    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: /log in/i }));
    expect(screen.getByRole("heading", { name: "Welcome back, Meera!" })).toBeInTheDocument();
    expect(welcomeBackAvatar()).toBe("orange-capsule");
    // There is only the one learner, so there is no name to type.
    expect(screen.queryByLabelText(/what is your name/i)).not.toBeInTheDocument();

    // Go back leads to the welcome screen, and Let’s start is still there.
    fireEvent.click(screen.getByRole("button", { name: "Go back" }));
    fireEvent.click(await screen.findByRole("button", { name: /log in/i }));
    fireEvent.click(screen.getByRole("button", { name: "Take me in" }));

    // Their PIN, under their own avatar.
    expect(await screen.findByRole("heading", { name: "Hi, Meera!" })).toBeInTheDocument();
    expect(avatarIn('[data-screen="onboarding-unlock"]')).toBe("orange-capsule");
    await typePin("Meera");
    await screen.findByText("Namaste, Meera!");
    expect((await bridge.bootstrap()).learner).toMatchObject({ name: "Meera", age: 12, avatar_color: "#FF7A00" });
  });

  it("keeps the PIN step open when logging in is refused", async () => {
    await saveLearner("Meera", 12);
    await bridge.logOut();
    const refuse = vi.spyOn(bridge, "logIn").mockRejectedValueOnce(new Error("Tell Ella your name first."));
    try {
      render(<App />);
      fireEvent.click(await screen.findByRole("button", { name: /log in/i }));
      fireEvent.click(screen.getByRole("button", { name: "Take me in" }));
      await typePin("Meera");

      expect(await screen.findByText("Tell Ella your name first.")).toBeInTheDocument();
      expect(refuse).toHaveBeenCalledWith(PIN);
      expect(screen.getByRole("heading", { name: "Hi, Meera!" })).toBeInTheDocument();
      await waitFor(() => expect(screen.getByLabelText("Meera’s PIN")).toBeEnabled());
      expect(screen.getByLabelText("Meera’s PIN")).toHaveValue("");
    } finally {
      refuse.mockRestore();
    }
  });

  it("keeps a learner out until their own PIN is typed", async () => {
    await saveLearner("Meera", 12);
    await bridge.logOut();

    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: /log in/i }));
    fireEvent.click(screen.getByRole("button", { name: "Take me in" }));
    await typePin("Meera", "4321");
    expect(await screen.findByText("That PIN is not right. Try again.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Hi, Meera!" })).toBeInTheDocument();
    expect((await bridge.bootstrap()).learner).toBeNull();

    // The pad works with the mouse too.
    for (const key of PIN) fireEvent.click(screen.getByRole("button", { name: key }));
    await screen.findByText("Namaste, Meera!");
  });

  it("asks a new learner to choose their PIN twice, and again if the two differ", async () => {
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: /let’s start/i }));
    fireEvent.change(screen.getByLabelText("What should Ella call you?"), { target: { value: "Riya" } });
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    fireEvent.change(screen.getByLabelText("And how old are you, Riya?"), { target: { value: "14" } });
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));

    fireEvent.change(await screen.findByLabelText("Choose your PIN"), { target: { value: "2468" } });
    fireEvent.change(await screen.findByLabelText("Type it once more"), { target: { value: "2469" } });
    expect(await screen.findByRole("alert")).toHaveTextContent("Those two PINs were not the same.");
    expect((await bridge.bootstrap()).learner?.has_pin).toBe(false);

    await choosePin("Choose your PIN", "2468");
    await screen.findByText("Quick mic check first.");
    expect((await bridge.bootstrap()).learner?.has_pin).toBe(true);
    // Going back skips the PIN, which only the profile changes from here.
    fireEvent.click(screen.getByRole("button", { name: "Go back" }));
    expect(screen.getByLabelText("And how old are you, Riya?")).toBeInTheDocument();
  });

  it("asks a learner from before PINs to choose one before anything else", async () => {
    await bridge.saveLearner("Meera", 12);

    render(<App />);
    expect(await screen.findByRole("heading", { name: "Choose your PIN, Meera" })).toBeInTheDocument();
    expect(screen.queryByText("Namaste, Meera!")).not.toBeInTheDocument();
    await choosePin("Choose your PIN, Meera");
    await screen.findByText("Namaste, Meera!");
    expect((await bridge.bootstrap()).learner?.has_pin).toBe(true);
  });

  it("lets somebody else at the laptop switch away instead of choosing a learner's PIN", async () => {
    await bridge.saveLearner("Meera", 12);

    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Switch learner" }));
    expect(await screen.findByRole("heading", { name: "Welcome back, Meera!" })).toBeInTheDocument();
    const left = await bridge.bootstrap();
    expect(left.learner).toBeNull();
    expect(left.profiles?.[0].has_pin).toBe(false);
  });

  it("can step back through the flow", async () => {
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: /let’s start/i }));
    fireEvent.change(screen.getByLabelText("What should Ella call you?"), { target: { value: "Riya" } });
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));

    expect(screen.getByLabelText("And how old are you, Riya?")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Go back" }));
    expect(screen.getByLabelText("What should Ella call you?")).toHaveValue("Riya");
  });

  it("has the corner Ella peek up and greet the learner by name", async () => {
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: /let’s start/i }));

    const corner = document.querySelector(".ella--corner-ob");
    expect(corner).toBeInTheDocument();
    expect(corner).not.toHaveClass("is-peeking");
    expect(screen.queryByText("Hi, Riya!")).not.toBeInTheDocument();

    fireEvent.change(screen.getByLabelText("What should Ella call you?"), { target: { value: "Riya" } });
    expect(screen.getByText("Hi, Riya!")).toBeInTheDocument();
    expect(document.querySelector(".ella--corner-ob")).toHaveClass("is-peeking");
  });

  it("springs the age Ella up once there is an age", async () => {
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: /let’s start/i }));
    fireEvent.change(screen.getByLabelText("What should Ella call you?"), { target: { value: "Riya" } });
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));

    // The age step has its own Ella rather than the corner one.
    expect(document.querySelector(".ella--corner-ob")).not.toBeInTheDocument();
    expect(document.querySelector(".ella--ob-age")).not.toHaveClass("is-up");
    fireEvent.change(screen.getByLabelText("And how old are you, Riya?"), { target: { value: "1" } });
    expect(document.querySelector(".ella--ob-age")).toHaveClass("is-up");
  });

  it("runs a real mic check and says so when the microphone will not open", async () => {
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: /let’s start/i }));
    fireEvent.change(screen.getByLabelText("What should Ella call you?"), { target: { value: "Riya" } });
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    fireEvent.change(screen.getByLabelText("And how old are you, Riya?"), { target: { value: "14" } });
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    await choosePin();

    await screen.findByText("Quick mic check first.");
    expect(document.querySelector(".ella--corner-ob")).toBeInTheDocument();
    expect(screen.getByText("Click, then say anything")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Start the mic check" }));

    expect(await screen.findByRole("button", { name: "Try the mic check again" })).toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent(/microphone access is not available on this device/i);
    expect(document.querySelector('[data-mic-state="error"]')).toBeInTheDocument();
  });
});

describe("Ella learner flow", () => {
  beforeEach(() => window.localStorage.clear());

  /**
   * With no clip playing there is no current word, so the reply must be drawn
   * plainly — dimming it would leave the screen looking broken between turns.
   */
  it("draws the reply plainly when nothing is being spoken", async () => {
    await onboard("Aarav");
    fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
    await screen.findByText("End talk");

    const words = document.querySelectorAll(".talk-prompt .talk-word");
    expect(words.length).toBeGreaterThan(3);
    for (const word of words) {
      expect(word.className).toBe("talk-word");
    }
  });

  /**
   * The reply is heard as soon as it is written and saved: its first sentence
   * carries the whole text, which is shown the moment Ella starts saying it,
   * before the turn itself returns. It never arrives in pieces — a reply that
   * grows cannot be centred without the words already being read jumping as
   * each piece lands — and when the turn does return, nothing is said twice.
   */
  it("shows the whole reply as Ella starts saying it, never in pieces, and says it once", async () => {
    const started: number[] = [];
    class FakeAudioContext {
      state = "running";
      currentTime = 0;
      destination = {};
      async resume() {}
      async close() {}
      async decodeAudioData(buffer: ArrayBuffer) {
        return { duration: buffer.byteLength } as AudioBuffer;
      }
      createBufferSource() {
        return {
          buffer: null,
          onended: null as (() => void) | null,
          connect() {},
          stop() {},
          start(at: number) {
            started.push(at);
          },
        };
      }
    }
    Object.defineProperty(window, "AudioContext", { configurable: true, value: FakeAudioContext });
    let emit: ((segment: SpeechSegment) => void) | undefined;
    (bridge as EllaBridge).onSpeechSegment = async (handler) => {
      emit = handler;
      return () => {
        emit = undefined;
      };
    };
    await onboard("Aarav");
    fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
    await screen.findByText("End talk");

    // Hold the turn open so "before it returns" is a real claim.
    const audio = { mime_type: "audio/wav", base64: "AAAA" };
    let release: (() => void) | undefined;
    let turnSession = "";
    let reply = "";
    const real = bridge.sendTextTurn.bind(bridge);
    const held = vi
      .spyOn(bridge, "sendTextTurn")
      .mockImplementation(async (sessionId: string, text: string) => {
        turnSession = sessionId;
        const result = await real(sessionId, text);
        reply = result.ella_message.content;
        return new Promise<TurnResult>((resolve) => {
          // With the recording the replay button keeps, which must not play now.
          release = () => resolve({ ...result, audio, streamed_segments: 2 });
        });
      });

    try {
      const opening = promptText();
      fireEvent.click(screen.getByRole("button", { name: /type instead/i }));
      fireEvent.change(screen.getByLabelText("Your answer"), {
        target: { value: "I ate vada pav near the station" },
      });
      fireEvent.click(screen.getByRole("button", { name: "Send answer" }));
      await waitFor(() => expect(reply).not.toBe(""));

      // Another line's sentence feeds nothing and shows nothing.
      emit?.({
        session_id: turnSession,
        turn: 0,
        index: 0,
        text: "Hello.",
        audio,
        ready_ms: 100,
        words: [],
        reply: "Not this reply.",
      });
      expect(promptText()).toBe(opening);

      // This reply's first sentence brings all of it, at once.
      emit?.({
        session_id: turnSession,
        turn: 1,
        index: 0,
        text: "That sounds delicious!",
        audio,
        ready_ms: 900,
        words: [{ text: "That", start_ms: 0, end_ms: 300 }],
        reply,
      });
      await waitFor(() => expect(promptText()).toBe(reply));
      expect(document.querySelectorAll(".talk-prompt .talk-word")).toHaveLength(
        reply.split(/\s+/).filter(Boolean).length,
      );
      emit?.({ session_id: turnSession, turn: 1, index: 1, text: "Who else?", audio, ready_ms: 950, words: [] });
      await waitFor(() => expect(started).toHaveLength(2));

      await act(async () => {
        release?.();
        await new Promise((resolve) => setTimeout(resolve, 0));
      });
      // The same words, still whole, and the recording kept for the replay
      // button is not played on top of what she is already saying.
      expect(promptText()).toBe(reply);
      expect(started).toHaveLength(2);
    } finally {
      held.mockRestore();
      delete (bridge as EllaBridge).onSpeechSegment;
      Reflect.deleteProperty(window, "AudioContext");
    }
  });

  /**
   * Early speech: Ella starts saying a laptop reply's
   * statement before the reply is settled. The line shown is cleared rather
   * than left up under her new words, and the reply appears once, whole, when
   * its text comes; it is never shown a piece at a time.
   */
  describe("early speech", () => {
    const audio = { mime_type: "audio/wav", base64: "AAAA" };
    let started: number[];
    let emit: ((segment: SpeechSegment) => void) | undefined;
    let release: ((streamed: number) => void) | undefined;
    let turnSession: string;
    let reply: string;
    let held: { mockRestore(): void };
    let shown: string[];
    let watching: MutationObserver;

    beforeEach(async () => {
      started = [];
      class FakeAudioContext {
        state = "running";
        currentTime = 0;
        destination = {};
        async resume() {}
        async close() {}
        async decodeAudioData(buffer: ArrayBuffer) {
          return { duration: buffer.byteLength } as AudioBuffer;
        }
        createBufferSource() {
          return {
            buffer: null,
            onended: null as (() => void) | null,
            connect() {},
            stop() {},
            start(at: number) {
              started.push(at);
            },
          };
        }
      }
      Object.defineProperty(window, "AudioContext", { configurable: true, value: FakeAudioContext });
      (bridge as EllaBridge).onSpeechSegment = async (handler) => {
        emit = handler;
        return () => {
          emit = undefined;
        };
      };
      await onboard("Aarav");
      fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
      await screen.findByText("End talk");
      turnSession = "";
      reply = "";
      const real = bridge.sendTextTurn.bind(bridge);
      held = vi.spyOn(bridge, "sendTextTurn").mockImplementation(async (sessionId: string, text: string) => {
        turnSession = sessionId;
        const result = await real(sessionId, text);
        reply = result.ella_message.content;
        return new Promise<TurnResult>((resolve) => {
          release = (streamed) => resolve({ ...result, audio, streamed_segments: streamed });
        });
      });
      // Every text the line takes, in order, to show it is never built up.
      shown = [];
      watching = new MutationObserver(() => {
        const now = promptText();
        if (shown[shown.length - 1] !== now) shown.push(now);
      });
      watching.observe(document.body, { subtree: true, childList: true, characterData: true });
    });

    afterEach(() => {
      watching.disconnect();
      held.mockRestore();
      delete (bridge as EllaBridge).onSpeechSegment;
      Reflect.deleteProperty(window, "AudioContext");
    });

    async function answer() {
      fireEvent.click(screen.getByRole("button", { name: /type instead/i }));
      fireEvent.change(screen.getByLabelText("Your answer"), {
        target: { value: "I ate vada pav near the station" },
      });
      fireEvent.click(screen.getByRole("button", { name: "Send answer" }));
      await waitFor(() => expect(reply).not.toBe(""));
    }

    /** What the line showed from the first early sentence on. */
    function shownSince(opening: string): string[] {
      return shown.slice(Math.max(0, shown.lastIndexOf(opening) + 1));
    }

    it("clears the line for a sentence said early, then shows the reply once, whole", async () => {
      const opening = promptText();
      await answer();
      const [first, ...rest] = reply.split(/(?<=[.!?])\s+/);

      emit?.({ session_id: turnSession, turn: 1, index: 0, text: first, audio, ready_ms: 400, words: [], text_follows: true });
      await waitFor(() => expect(promptText()).toBe(""));
      expect(document.querySelector(".talk-prompt.is-awaiting")).not.toBeNull();
      await waitFor(() => expect(started).toHaveLength(1));

      emit?.({ session_id: turnSession, turn: 1, index: 1, text: rest.join(" "), audio, ready_ms: 900, words: [], reply });
      await waitFor(() => expect(promptText()).toBe(reply));
      expect(document.querySelector(".talk-prompt.is-awaiting")).toBeNull();
      await waitFor(() => expect(started).toHaveLength(2));

      await act(async () => {
        release?.(2);
        await new Promise((resolve) => setTimeout(resolve, 0));
      });
      expect(promptText()).toBe(reply);
      expect(started).toHaveLength(2);
      expect(shownSince(opening)).toEqual(["", reply]);
    });

    it("shows a reply said whole before it settled when the turn returns", async () => {
      const opening = promptText();
      await answer();
      emit?.({ session_id: turnSession, turn: 1, index: 0, text: reply, audio, ready_ms: 400, words: [], text_follows: true });
      await waitFor(() => expect(promptText()).toBe(""));

      await act(async () => {
        release?.(1);
        await new Promise((resolve) => setTimeout(resolve, 0));
      });
      await waitFor(() => expect(promptText()).toBe(reply));
      expect(started).toHaveLength(1);
      expect(shownSince(opening)).toEqual(["", reply]);
    });

    it("ignores an early sentence from another turn", async () => {
      const opening = promptText();
      await answer();
      emit?.({ session_id: turnSession, turn: 0, index: 0, text: "Hello.", audio, ready_ms: 100, words: [], text_follows: true });
      emit?.({ session_id: "another-talk", turn: 1, index: 0, text: "Hello.", audio, ready_ms: 100, words: [], text_follows: true });
      await new Promise((resolve) => setTimeout(resolve, 0));
      expect(promptText()).toBe(opening);
      expect(started).toHaveLength(0);
    });
  });

  /**
   * Without any sentence of it having arrived, the turn's own recording is
   * played when the turn returns, and its text shown then, whole.
   */
  it("shows and plays the whole reply when the turn returns if nothing streamed", async () => {
    let emit: ((segment: SpeechSegment) => void) | undefined;
    (bridge as EllaBridge).onSpeechSegment = async (handler) => {
      emit = handler;
      return () => {
        emit = undefined;
      };
    };
    await onboard("Aarav");
    fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
    await screen.findByText("End talk");
    try {
      const opening = promptText();
      fireEvent.click(screen.getByRole("button", { name: /type instead/i }));
      fireEvent.change(screen.getByLabelText("Your answer"), {
        target: { value: "I ate vada pav near the station" },
      });
      fireEvent.click(screen.getByRole("button", { name: "Send answer" }));
      await waitFor(() => expect(promptText()).not.toBe(opening));
      expect(promptText()).toMatch(/who would you like to share that with/i);
      expect(emit).toBeDefined();
    } finally {
      delete (bridge as EllaBridge).onSpeechSegment;
    }
  });

  /**
   * She says the opening with the stylesheet's open mouth, whether or not
   * Piper timed its sounds: nothing on the talk stage follows the audio
   * frame by frame. Her smile comes back once she has finished.
   */
  it("speaks with a still open mouth and smiles again when she is done", async () => {
    const started: { at: number }[] = [];
    let clock: { currentTime: number; drain(): void } | undefined;
    class FakeAudioContext {
      state = "running";
      currentTime = 0;
      destination = {};
      private ended: (() => void)[] = [];
      constructor() {
        clock = this;
      }
      async resume() {}
      async close() {}
      /** A second of audio per byte of payload. */
      async decodeAudioData(buffer: ArrayBuffer) {
        return { duration: buffer.byteLength } as AudioBuffer;
      }
      createBufferSource() {
        const ended = this.ended;
        return {
          buffer: null,
          onended: null as (() => void) | null,
          connect() {},
          stop() {},
          start(at: number) {
            started.push({ at });
            ended.push(() => this.onended?.());
          },
        };
      }
      drain() {
        for (const end of this.ended.splice(0)) end();
      }
    }
    // Timed sounds still arrive from Piper; they move nothing.
    const phonemes: PhonemeSpan[] = [
      { phoneme: "^", start_ms: 0, end_ms: 100 },
      { phoneme: "a", start_ms: 100, end_ms: 900 },
      { phoneme: "$", start_ms: 900, end_ms: 3000 },
    ];
    const audio = { mime_type: "audio/wav", base64: "AAAA" };
    let emit: ((segment: SpeechSegment) => void) | undefined;
    Object.defineProperty(window, "AudioContext", { configurable: true, value: FakeAudioContext });
    (bridge as EllaBridge).onSpeechSegment = async (handler) => {
      emit = handler;
      return () => {
        emit = undefined;
      };
    };
    (bridge as EllaBridge).speakOpening = async (sessionId) => {
      // Segments arrive as events after the call, never inside it.
      await new Promise((resolve) => setTimeout(resolve, 0));
      emit?.({ session_id: sessionId, turn: 0, index: 0, text: "Ah.", audio, ready_ms: 300, words: [], phonemes });
      return { audio, speech_words: [], speech_phonemes: phonemes, streamed_segments: 1 };
    };
    const ella = () => document.querySelector(".ella--stage-talk");

    try {
      await onboard("Aarav");
      fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
      await screen.findByText("End talk");
      await waitFor(() => expect(started).toHaveLength(1));
      clock!.currentTime = started[0].at + 0.5;
      await waitFor(() => expect(ella()).toHaveClass("ella--speaking"));
      expect(ella()).not.toHaveClass("ella--lipsync");
      expect(document.querySelector(".ella--stage-talk .ella__lips")).toBeNull();

      clock!.drain();
      await waitFor(() => expect(ella()).toHaveClass("ella--resting"));
    } finally {
      delete (bridge as EllaBridge).onSpeechSegment;
      delete (bridge as EllaBridge).speakOpening;
      Reflect.deleteProperty(window, "AudioContext");
    }
  });

  it("closes the word talks left open on an earlier day when Home is shown, and never during a talk", async () => {
    const finish = vi.spyOn(bridge, "finishOwnTalksLeftOpen");
    seedLearner({ level_code: "A0", step: 2, placed: true });
    render(<App />);
    await screen.findByText("Namaste, Asha!");
    await waitFor(() => expect(finish).toHaveBeenCalledTimes(1));

    fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
    await screen.findByText("End talk");
    const asked = promptText();
    fireEvent.click(screen.getByRole("button", { name: /type instead/i }));
    fireEvent.change(screen.getByLabelText("Your answer"), { target: { value: "I ate vada pav near the station" } });
    fireEvent.click(screen.getByRole("button", { name: "Send answer" }));
    await waitFor(() => expect(promptText()).not.toBe(asked));
    expect(finish).toHaveBeenCalledTimes(1);
  });

  it("reads Home again once a word talk left open is closed", async () => {
    vi.spyOn(bridge, "finishOwnTalksLeftOpen").mockResolvedValue(1);
    seedLearner({ level_code: "A0", step: 2, placed: true });
    const read = vi.spyOn(bridge, "bootstrap");
    render(<App />);
    await screen.findByText("Namaste, Asha!");
    // Read as the window opens, again once Ella is ready, and once more for
    // the talk closed.
    await waitFor(() => expect(read).toHaveBeenCalledTimes(3));
  });

  it("moves from home to a real conversation with typed fallback", async () => {
    await onboard("Aarav");
    fireEvent.click(screen.getByRole("button", { name: /start talking/i }));

    await screen.findByText("End talk");
    expect(promptText()).toMatch(/tastiest thing you ate/i);
    // Ella is scenery; the controls standing on her must stay reachable.
    const avatar = document.querySelector(".ella--conversation");
    const controls = document.querySelector(".talk-controls");
    expect(avatar?.closest('[aria-hidden="true"]')).not.toBeNull();
    expect(controls?.closest('[aria-hidden="true"]')).toBeNull();
    expect(avatar?.contains(controls)).toBe(false);
    expect(screen.getByRole("button", { name: /start speaking|interrupt ella/i })).toHaveAttribute(
      "aria-pressed",
      "false",
    );
    fireEvent.click(screen.getByRole("button", { name: /type instead/i }));
    fireEvent.change(screen.getByLabelText("Your answer"), {
      target: { value: "I ate vada pav near the station" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Send answer" }));

    await waitFor(() => expect(promptText()).toMatch(/who would you like to share that with/i));
    // Only Ella's side is on screen: the learner's answer is not echoed back.
    expect(screen.queryByText(/near the station/)).not.toBeInTheDocument();
  });

  it("gives the conversation the whole window", async () => {
    await onboard("Kabir");
    expect(document.querySelector("aside.sidebar")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
    await screen.findByText("End talk");
    expect(document.querySelector("aside.sidebar")).not.toBeInTheDocument();
  });

  it("recaps a finished talk across the whole window: what went well, the streak and tomorrow", async () => {
    await onboard("Asha");
    const topics = (await bridge.bootstrap()).topics;
    fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
    await screen.findByText("End talk");
    await typeAnswers(3);
    fireEvent.click(screen.getByRole("button", { name: "End talk" }));

    expect(await screen.findByRole("heading", { name: "Nice talking, Asha!" })).toBeInTheDocument();
    expect(document.querySelector("aside.sidebar")).not.toBeInTheDocument();
    expect(screen.getByText(topics[0].label)).toBeInTheDocument();
    // Read off the answers, with no model in the preview to look for a fix,
    // so it claims neither a fix nor that there was nothing to fix.
    const well = await screen.findByRole("region", { name: "Went well" });
    await waitFor(() => expect(well.querySelectorAll("li")).toHaveLength(2));
    expect(well).toHaveTextContent("Told what happened");
    expect(well).toHaveTextContent("Full sentences");
    expect(screen.queryByRole("region", { name: "One fix" })).not.toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Streak" })).toHaveTextContent("1 day streak. New streak");

    // Tomorrow's talk is Home's first tomorrow, with this talk moved back.
    const tomorrow = (await bridge.bootstrap()).tomorrow_topic;
    expect(tomorrow).toBeTruthy();
    expect(tomorrow?.id).not.toBe(topics[0].id);
    const foot = document.querySelector(".recap__foot") as HTMLElement;
    await waitFor(() => expect(foot).toHaveTextContent(`Tomorrow${tomorrow?.label}Day 2`));
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    await screen.findByText("Namaste, Asha!");
  });

  it("asks for a streak goal on Home after the recap, as Mobile, and shows the one set on the streak card", async () => {
    await onboard("Asha");
    let goal: number | null = null;
    const read = bridge.bootstrap.bind(bridge);
    const home = vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      if (!snapshot.learner) return snapshot;
      const talked = snapshot.progress.talks_finished > 0;
      return {
        ...snapshot,
        streak_goal: goal
          ? { goal: { days: goal, reached: false } }
          : talked
            ? { choices: [7, 14, 30], ask: true }
            : {},
      };
    });
    const set = vi.fn(async (days: number) => {
      goal = days || null;
      return { goal: { days, reached: false } };
    });
    (bridge as EllaBridge).setStreakGoal = set;
    try {
      // No streak yet: nothing to pick.
      await act(async () => {
        fireEvent.click(screen.getByRole("button", { name: "Talk partners" }));
      });
      fireEvent.click(screen.getByRole("button", { name: "Home" }));
      expect(screen.queryByTestId("streak-goal-pick")).toBeNull();
      fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
      await screen.findByText("End talk");
      await typeAnswers(3);
      fireEvent.click(screen.getByRole("button", { name: "End talk" }));
      await screen.findByRole("heading", { name: "Nice talking, Asha!" });
      expect(screen.queryByTestId("streak-goal-sheet")).toBeNull();
      await waitFor(() => expect(document.querySelector(".recap__foot")).toHaveTextContent("Day 2"));
      fireEvent.click(screen.getByRole("button", { name: "Done" }));
      await screen.findByText("Namaste, Asha!");
      expect(await screen.findByRole("dialog", { name: "Pick a goal" })).toBeInTheDocument();
      fireEvent.click(screen.getByRole("radio", { name: "14 days in a row, Great" }));
      await act(async () => {
        fireEvent.click(screen.getByRole("button", { name: "Set my goal" }));
      });
      expect(set).toHaveBeenCalledWith(14);
      await waitFor(() => expect(screen.queryByRole("dialog", { name: "Pick a goal" })).toBeNull());
      expect(await screen.findByTestId("streak-goal")).toHaveTextContent("Day 1 of 14");
      expect(screen.getByLabelText("1 of 14 days")).toBeInTheDocument();
    } finally {
      home.mockRestore();
      delete (bridge as EllaBridge).setStreakGoal;
    }
  });

  it("says straight away when a talk was too short for notes", async () => {
    await onboard("Ravi");
    fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
    await screen.findByText("End talk");
    await typeAnswers(1);
    fireEvent.click(screen.getByRole("button", { name: "End talk" }));

    expect(await screen.findByRole("heading", { name: "Short and sweet, Ravi!" })).toBeInTheDocument();
    expect(screen.getByText("Talk a little longer to get Ella’s notes.")).toBeInTheDocument();
    expect(screen.queryByRole("status", { name: "Ella is looking back over your talk…" })).not.toBeInTheDocument();
    // One answer still counts for the streak.
    expect(screen.getByRole("region", { name: "Streak" })).toHaveTextContent("1 day streak");
  });

  it("returns to a usable resting state when ending a talk fails", async () => {
    await onboard("Kabir");
    fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
    await screen.findByText("End talk");
    const complete = vi
      .spyOn(bridge, "completeSession")
      .mockRejectedValueOnce(new Error("Could not finish the conversation."));

    try {
      fireEvent.click(screen.getByRole("button", { name: "End talk" }));
      expect(await screen.findByRole("alert")).toHaveTextContent("Could not finish the conversation.");
      expect(screen.getByRole("button", { name: "Start speaking" })).toHaveAttribute(
        "aria-pressed",
        "false",
      );
    } finally {
      complete.mockRestore();
    }
  });

  it("offers an unfinished talk on the home screen and resumes it", async () => {
    await saveLearner("Meera", 14);
    const session = await bridge.startSession("street-food");
    await bridge.sendTextTurn(session.id, "I ate poha this morning");

    render(<App />);
    await screen.findByText("Namaste, Meera!");
    expect(screen.getByText("Unfinished talk")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /continue talking/i }));

    await screen.findByText("End talk");
    // Resumed through `get_session`: Ella's reply to the earlier turn is back on
    // stage. The learner's own words stay off screen.
    expect(promptText()).toMatch(/who would you like to share that with/i);
    expect(screen.queryByText(/poha this morning/)).not.toBeInTheDocument();
  });

  it("leads with today's talk, shows four more topics, and every one at the level behind View all", async () => {
    await onboard("Riya");
    const { topics } = await bridge.bootstrap();
    // Every talk written for Step 1 of A2, where a new learner starts.
    expect(topics).toHaveLength(17);
    expect(topics[0].label).toBe("Street food stories");
    expect(screen.getByText("Today’s talk").nextElementSibling).toHaveTextContent("Street food stories");
    expect(document.querySelector(".today__blurb")).toHaveTextContent(topics[0].blurb);
    for (const topic of topics.slice(1, 5)) {
      const card = screen.getByRole("button", { name: new RegExp(topic.label) });
      expect(card).toHaveTextContent(topic.meta);
    }
    // The tall card quotes how Ella will open the talk.
    expect(document.querySelector(".topic--tall .topic__bubble")).toHaveTextContent(topics[1].opener);
    expect(screen.queryByText(topics[5].label)).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "View all" }));
    expect(await screen.findByRole("heading", { name: "All topics" })).toBeInTheDocument();
    expect(screen.getByText("Every talk at your level. Pick any one to start.")).toBeInTheDocument();
    const cards = Array.from(document.querySelectorAll(".bento .topic"));
    expect(cards.map((card) => card.querySelector(".topic__title")?.textContent)).toEqual(
      topics.map((topic) => topic.label),
    );
    // Today's talk leads, as the tall card quoting Ella's opener.
    expect(cards[0]).toHaveClass("topic--tall");
    expect(cards[0]).toHaveTextContent(topics[0].opener);
    // Home stays lit in the sidebar, and Back goes there.
    expect(screen.getByRole("button", { name: "Home" })).toHaveAttribute("aria-current", "page");
    fireEvent.click(screen.getByRole("button", { name: "Back to Home" }));
    expect(await screen.findByText("Namaste, Riya!")).toBeInTheDocument();
  });

  it("starts any topic picked on All topics", async () => {
    await onboard("Riya");
    fireEvent.click(screen.getByRole("button", { name: "View all" }));
    await screen.findByRole("heading", { name: "All topics" });
    fireEvent.click(screen.getByRole("button", { name: /a funny thing that happened/i }));
    await screen.findByText("End talk");
    expect(document.querySelector(".talk-head .pill")).toHaveTextContent("A funny thing that happened");
    expect(promptText()).toBe("Hi Riya! Tell me about a time something funny happened. What were you doing?");
  });

  it("offers a learner the topics of their own level", async () => {
    seedLearner({ level_code: "A0", step: 2, placed: true });
    render(<App />);
    await screen.findByText("Namaste, Asha!");
    const { topics } = await bridge.bootstrap();
    expect(topics).toHaveLength(12);
    expect(topics.every((topic) => topic.id.startsWith("a0-"))).toBe(true);
    expect(screen.getByText("Today’s talk").nextElementSibling).toHaveTextContent(topics[0].label);
  });

  it("works the microphone with Space, as the hint under it says", async () => {
    // Let the opening finish being said, so Ella is resting and waiting.
    const speak = vi
      .spyOn(window.speechSynthesis, "speak")
      .mockImplementation((utterance) => queueMicrotask(() => utterance.onend?.({} as SpeechSynthesisEvent)));
    try {
      await onboard("Kabir");
      fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
      await screen.findByText("End talk");
      await waitFor(() =>
        expect(document.querySelector(".mic-hint")).toHaveTextContent("Click or pressSpace"),
      );

      // On a focused button Space belongs to the button, not the mic.
      fireEvent.keyDown(screen.getByRole("button", { name: "End talk" }), { code: "Space", key: " " });
      expect(screen.queryByLabelText("Your answer")).not.toBeInTheDocument();

      // jsdom has no microphone, so opening it fails over to typing — which is
      // how this shows the key reached the mic at all.
      fireEvent.keyDown(document.body, { code: "Space", key: " " });
      expect(await screen.findByLabelText("Your answer")).toBeInTheDocument();
      expect(screen.getByRole("alert")).toHaveTextContent(/could not open the microphone/i);
    } finally {
      speak.mockRestore();
    }
  });
});

describe("Ella talk partners", () => {
  beforeEach(() => window.localStorage.clear());

  it("starts a partner's chore as a conversation", async () => {
    await openTalkPartners("Aarav", "14");
    for (const name of ["Bippo", "Grumble", "Dr Wobble", "Zig"]) {
      expect(screen.getByText(name)).toBeInTheDocument();
    }
    // The debate has no chore behind it yet.
    expect(screen.getByRole("button", { name: /take a stand/i })).toBeDisabled();

    fireEvent.click(screen.getByRole("button", { name: /talk a stall price down/i }));
    await screen.findByText("End talk");
    expect(document.querySelector(".talk-head .pill")).toHaveTextContent("Talk a stall price down");
    expect(promptText()).toMatch(/look at these shirts/i);
    // Bippo plays it, so he stands on the stage in Ella's place, and the line
    // under the mic names him.
    expect(document.querySelector(".talk-partner .figure--stall-owner")).toBeInTheDocument();
    expect(document.querySelector(".ella--conversation")).not.toBeInTheDocument();
    // Once the opening has started.
    await waitFor(() => expect(document.querySelector(".mic-hint")).toHaveTextContent("Bippo is speaking"));
    expect(screen.getByRole("button", { name: "Interrupt Bippo and start speaking" })).toBeInTheDocument();
  });

  it("opens the doctor's goal as the matching topic, played by Dr Wobble", async () => {
    await openTalkPartners("Aarav", "14");
    fireEvent.click(screen.getByRole("button", { name: /explain what is wrong/i }));
    await screen.findByText("End talk");
    expect(document.querySelector(".talk-head .pill")).toHaveTextContent("Talking to the doctor");
    expect(promptText()).toMatch(/I am the doctor here/i);
    expect(document.querySelector(".talk-partner .figure--doctor")).toBeInTheDocument();
    expect(document.querySelector(".ella--conversation")).not.toBeInTheDocument();
    await waitFor(() => expect(document.querySelector(".mic-hint")).toHaveTextContent("Dr Wobble is speaking"));
  });

  it("leaves the same doctor's talk to Ella when Home starts it", async () => {
    await onboard("Aarav");
    fireEvent.click(screen.getByRole("button", { name: "View all" }));
    fireEvent.click(await screen.findByRole("button", { name: /talking to the doctor/i }));
    await screen.findByText("End talk");
    expect(promptText()).toMatch(/I am the doctor here/i);
    expect(document.querySelector(".ella--conversation")).toBeInTheDocument();
    expect(document.querySelector(".talk-partner")).not.toBeInTheDocument();
    await waitFor(() => expect(document.querySelector(".mic-hint")).toHaveTextContent("Ella is speaking"));
  });

  it("keeps the partner on the stage of a chore picked up again from Home", async () => {
    await saveLearner("Meera", 15);
    const chore = await bridge.startChore("deposit-refund");
    await bridge.sendTextTurn(chore.id, "I want my deposit back, please");

    render(<App />);
    await screen.findByText("Namaste, Meera!");
    fireEvent.click(screen.getByRole("button", { name: /continue talking/i }));

    await screen.findByText("End talk");
    expect(document.querySelector(".talk-partner .figure--landlord")).toBeInTheDocument();
    expect(document.querySelector(".ella--conversation")).not.toBeInTheDocument();
  });

  it("says whose line could not be played when a partner's voice fails", async () => {
    const speak = vi
      .spyOn(window.speechSynthesis, "speak")
      .mockImplementation((utterance) => queueMicrotask(() => utterance.onerror?.({} as SpeechSynthesisErrorEvent)));
    try {
      await openTalkPartners("Aarav", "14");
      fireEvent.click(screen.getByRole("button", { name: /get a deposit refunded/i }));
      expect(await screen.findByRole("alert")).toHaveTextContent(
        "This could not be played aloud. You can still read what Grumble said.",
      );
    } finally {
      speak.mockRestore();
    }
  });

  it("leaves out the goals a younger learner is not ready for", async () => {
    await openTalkPartners("Mira", "9");
    expect(screen.queryByText("Bippo")).not.toBeInTheDocument();
    expect(screen.queryByText("Grumble")).not.toBeInTheDocument();
    expect(screen.getByText("Dr Wobble")).toBeInTheDocument();
    expect(screen.getByText("Zig")).toBeInTheDocument();
  });
});

describe("Ella profile", () => {
  beforeEach(() => window.localStorage.clear());

  async function openProfile(name = "Aarav") {
    await onboard(name, "14");
    fireEvent.click(screen.getByRole("button", { name: /view profile/i }));
    await screen.findByText("My profile");
  }

  it("edits the name, age and avatar", async () => {
    await openProfile();
    expect(screen.getByText("14 years old")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Edit profile" }));
    // Ella Mobile's six, in its order.
    expect(
      within(screen.getByRole("group", { name: "Avatar" }))
        .getAllByRole("button")
        .map((button) => button.getAttribute("aria-label")),
    ).toEqual(["Purple Pebble", "Orange Capsule", "Blue Gem", "Pink Capsule", "Green Orb", "Teal Arch"]);
    fireEvent.change(screen.getByLabelText("Your name"), { target: { value: "Aarav K" } });
    fireEvent.change(screen.getByLabelText("Your age"), { target: { value: "15" } });
    fireEvent.click(screen.getByRole("button", { name: "Orange Capsule" }));
    expect(screen.getByRole("button", { name: "Orange Capsule" })).toHaveAttribute("aria-pressed", "true");
    // On the card at once.
    expect(heroAvatar()).toBe("orange-capsule");
    fireEvent.click(screen.getByRole("button", { name: "Done" }));

    expect(await screen.findByText("15 years old")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Aarav K" })).toBeInTheDocument();
    // The avatar is the learner's now, not the device's, saved by its colour.
    expect((await bridge.bootstrap()).learner).toMatchObject({
      name: "Aarav K",
      age: 15,
      avatar_color: "#FF7A00",
    });
    expect(window.localStorage.getItem("ella-avatar-color")).toBeNull();
  });

  it("only offers Done for a name and age the backend can take", async () => {
    await openProfile();
    fireEvent.click(screen.getByRole("button", { name: "Edit profile" }));
    const done = screen.getByRole("button", { name: "Done" });

    fireEvent.change(screen.getByLabelText("Your name"), { target: { value: "A" } });
    expect(done).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Your name"), { target: { value: "Aarav" } });
    // An age once given cannot be emptied, and must be one onboarding accepts.
    fireEvent.change(screen.getByLabelText("Your age"), { target: { value: "" } });
    expect(done).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Your age"), { target: { value: "300" } });
    expect(done).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Your age"), { target: { value: "15" } });
    expect(done).toBeEnabled();
  });

  it("keeps editing open when the backend refuses the change", async () => {
    await openProfile();
    const refuse = vi
      .spyOn(bridge, "saveLearner")
      .mockRejectedValueOnce(new Error("Ella could not save that just now."));
    try {
      fireEvent.click(screen.getByRole("button", { name: "Edit profile" }));
      fireEvent.change(screen.getByLabelText("Your name"), { target: { value: "Aarav K" } });
      fireEvent.click(screen.getByRole("button", { name: "Done" }));

      expect(await screen.findByRole("alert")).toHaveTextContent("Ella could not save that just now.");
      expect(screen.getByLabelText("Your name")).toHaveValue("Aarav K");
    } finally {
      refuse.mockRestore();
    }
  });

  it("adds up the time spoken once Ella has kept how long an answer lasted", async () => {
    await saveLearner("Asha", 14);
    const read = bridge.bootstrap.bind(bridge);
    const spoken = vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      return {
        ...snapshot,
        progress: {
          ...snapshot.progress,
          days: [{ day: dayKey(new Date()), talks: 1, answers: 3, spoken_ms: 120_000 }],
          talks_finished: 1,
          answers: 3,
          spoken_ms: 7_380_000,
          spoken_answers: 3,
        },
      };
    });
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      expect(document.querySelector(".card--week")).toHaveTextContent("2minutes spoken");
      fireEvent.click(screen.getByRole("button", { name: /view profile/i }));
      await screen.findByText("My profile");
      expect(statTile("SPOKEN")).toBe("2h 3m");
    } finally {
      spoken.mockRestore();
    }
  });

  it("keeps the helplines in Settings, always: Childline too for a child, Tele-MANAS alone for an adult", async () => {
    await openProfile();
    // On the profile itself, no number: only the calm row.
    expect(document.querySelector(".profile-settings")).not.toHaveTextContent("14416");
    const row = screen.getByRole("button", { name: "Talk to someone" });
    // A real click focuses the row; jsdom's does not.
    row.focus();
    fireEvent.click(row);
    const sheet = await screen.findByRole("dialog", { name: "Talk to someone" });
    expect([...sheet.querySelectorAll(".help-lines__number")].map((n) => n.textContent)).toEqual(["14416", "1098"]);
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(row).toHaveFocus();

    fireEvent.click(screen.getByRole("button", { name: "Edit profile" }));
    fireEvent.change(screen.getByLabelText("Your age"), { target: { value: "24" } });
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    await screen.findByText("24 years old");
    fireEvent.click(screen.getByRole("button", { name: "Talk to someone" }));
    const adult = await screen.findByRole("dialog", { name: "Talk to someone" });
    expect([...adult.querySelectorAll(".help-lines__number")].map((n) => n.textContent)).toEqual(["14416"]);
    expect(adult).not.toHaveTextContent("Childline");
    fireEvent.click(within(adult).getAllByRole("button", { name: "Close" })[1]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByText("My profile")).toBeInTheDocument();
  });

  it("reruns the mic check from settings and comes back", async () => {
    await openProfile();
    fireEvent.click(screen.getByRole("button", { name: "Mic check" }));
    await screen.findByText("Quick mic check first.");
    expect(document.querySelector("aside.sidebar")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Not now" }));
    expect(await screen.findByText("My profile")).toBeInTheDocument();
  });

  it("logs out to the welcome screen, deletes nothing, and logs back in to the same history", async () => {
    await onboard("Aarav", "14");
    // One real talk with an answer in it, ended by hand.
    fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
    await screen.findByText("End talk");
    fireEvent.click(screen.getByRole("button", { name: /type instead/i }));
    fireEvent.change(screen.getByLabelText("Your answer"), { target: { value: "I ate vada pav" } });
    fireEvent.click(screen.getByRole("button", { name: "Send answer" }));
    await waitFor(() => expect(promptText()).toMatch(/who would you like to share that with/i));
    fireEvent.click(screen.getByRole("button", { name: "End talk" }));
    fireEvent.click(await screen.findByRole("button", { name: "Done" }));
    expect(await screen.findByText("1 day")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /view profile/i }));
    await screen.findByText("My profile");
    fireEvent.click(screen.getByRole("button", { name: "Log out" }));
    expect(await screen.findByRole("button", { name: /let’s start/i })).toBeInTheDocument();
    expect(screen.getByText("Hi buddy!")).toBeInTheDocument();
    // Signed out, and nothing deleted, down to the avatar Aarav was given.
    const signedOut = await bridge.bootstrap();
    expect(signedOut.learner).toBeNull();
    expect(signedOut.saved_learner?.name).toBe("Aarav");
    expect(AVATARS.map((avatar) => avatar.color)).toContain(signedOut.saved_learner?.avatar_color);

    fireEvent.click(screen.getByRole("button", { name: /log in/i }));
    expect(screen.getByRole("heading", { name: "Welcome back, Aarav!" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Take me in" }));
    await typePin("Aarav");

    await screen.findByText("Namaste, Aarav!");
    expect(screen.getByText("1 day")).toBeInTheDocument();
    expect(screen.queryByText("Unfinished talk")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /view profile/i }));
    await screen.findByText("My profile");
    expect(screen.getByText("14 years old")).toBeInTheDocument();
    expect(statTile("TALKS DONE")).toBe("1");
    // A typed answer has no length to add up, so nothing is known yet.
    expect(statTile("SPOKEN")).toBe("—");
    expect(statTile("DAY STREAK")).toBe("1");
  });

  it("adds a second learner at Let’s start, each keeping their own talks", async () => {
    // Aarav has talked, then logged out.
    const aarav = await saveLearner("Aarav", 14);
    await bridge.saveAvatarColor("#68B506");
    const earlier = await bridge.startSession("street-food");
    await bridge.sendTextTurn(earlier.id, "I ate vada pav");
    await bridge.sendTextTurn(earlier.id, "It was spicy");
    await bridge.completeSession(earlier.id);
    await bridge.logOut();

    // Somebody new onboarding is a learner of their own: Aarav is untouched.
    await onboard("Kavya", "15");
    fireEvent.click(screen.getByRole("button", { name: /view profile/i }));
    await screen.findByText("My profile");
    expect(screen.getByText("15 years old")).toBeInTheDocument();
    expect(statTile("TALKS DONE")).toBe("0");
    expect((await bridge.bootstrap()).profiles?.map(({ name, active }) => [name, active])).toEqual([
      ["Aarav", false],
      ["Kavya", true],
    ]);

    // Switch learner opens the picker, and Aarav comes back to his talk with
    // his own PIN.
    fireEvent.click(screen.getByRole("button", { name: /switch learner/i }));
    expect(await screen.findByRole("heading", { name: "Who’s talking today?" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Aarav" }));
    await typePin("Aarav");
    await screen.findByText("Namaste, Aarav!");
    expect(sidebarAvatar()).toBe("green-orb");
    fireEvent.click(screen.getByRole("button", { name: /view profile/i }));
    await screen.findByText("My profile");
    expect(statTile("TALKS DONE")).toBe("1");
    expect((await bridge.bootstrap()).learner).toEqual({ ...aarav, avatar_color: "#68B506" });
  });

  it("adds a learner from the welcome back without renaming the saved one", async () => {
    await saveLearner("Meera", 12);
    await bridge.logOut();

    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: /log in/i }));
    fireEvent.click(screen.getByRole("button", { name: "Add a new learner" }));
    fireEvent.change(await screen.findByLabelText("What should Ella call you?"), { target: { value: "Ravi" } });
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    fireEvent.change(screen.getByLabelText("And how old are you, Ravi?"), { target: { value: "10" } });
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));

    await waitFor(async () =>
      expect((await bridge.bootstrap()).profiles?.map(({ name }) => name)).toEqual(["Meera", "Ravi"]),
    );
  });

  it("changes the PIN from Settings, with the old one first", async () => {
    await openProfile("Aarav");
    fireEvent.click(screen.getByRole("button", { name: "Change PIN" }));
    fireEvent.change(await screen.findByLabelText("Type the PIN you have now"), { target: { value: "0000" } });
    await choosePin("Choose a new PIN", "5678");
    expect(await screen.findByText("That PIN is not right. Try again.")).toBeInTheDocument();

    // Refused: it starts over from the PIN now.
    fireEvent.change(await screen.findByLabelText("Type the PIN you have now"), { target: { value: PIN } });
    await choosePin("Choose a new PIN", "5678");
    await screen.findByText("My profile");
    await bridge.logOut();
    await expect(bridge.logIn(PIN)).rejects.toThrow("That PIN is not right. Try again.");
    expect((await bridge.logIn("5678")).name).toBe("Aarav");
  });

  it("keeps the learner's avatar through log out and log in", async () => {
    await openProfile("Aarav");
    fireEvent.click(screen.getByRole("button", { name: "Edit profile" }));
    fireEvent.click(screen.getByRole("button", { name: "Green Orb" }));
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    await waitFor(() => expect(sidebarAvatar()).toBe("green-orb"));
    await waitFor(async () => expect((await bridge.bootstrap()).learner?.avatar_color).toBe("#68B506"));

    // The welcome back greets them with it, and so does everything after.
    fireEvent.click(screen.getByRole("button", { name: "Log out" }));
    fireEvent.click(await screen.findByRole("button", { name: /log in/i }));
    expect(welcomeBackAvatar()).toBe("green-orb");
    fireEvent.click(screen.getByRole("button", { name: "Take me in" }));
    await typePin("Aarav");
    await screen.findByText("Namaste, Aarav!");
    expect(sidebarAvatar()).toBe("green-orb");
    fireEvent.click(screen.getByRole("button", { name: /view profile/i }));
    fireEvent.click(await screen.findByRole("button", { name: "Edit profile" }));
    expect(screen.getByRole("button", { name: "Green Orb" })).toHaveAttribute("aria-pressed", "true");
  });

  it("gives a learner who never had an avatar one of the six, once", async () => {
    // The fourth of the six, as Ella Mobile picks one at random for a new
    // learner.
    const random = vi.spyOn(Math, "random").mockReturnValue(0.5);
    try {
      await onboard("Aarav", "14");
      await waitFor(() => expect(sidebarAvatar()).toBe("pink-capsule"));
    } finally {
      random.mockRestore();
    }
    expect((await bridge.bootstrap()).learner?.avatar_color).toBe("#FF3181");

    // Given once: the next launch leaves it as it is.
    cleanup();
    render(<App />);
    await screen.findByText("Namaste, Aarav!");
    expect(sidebarAvatar()).toBe("pink-capsule");
    expect((await bridge.bootstrap()).learner?.avatar_color).toBe("#FF3181");
  });

  it("draws a learner saved with one of the old colours as the avatar of that colour", async () => {
    // Before Ella Mobile's six, a learner picked a colour for their own Ella.
    await saveLearner("Aarav", 14);
    await bridge.saveAvatarColor("#ff3181");

    render(<App />);
    await screen.findByText("Namaste, Aarav!");
    expect(sidebarAvatar()).toBe("pink-capsule");
    fireEvent.click(screen.getByRole("button", { name: /view profile/i }));
    await screen.findByText("My profile");
    expect(heroAvatar()).toBe("pink-capsule");
    // Nothing is saved over it.
    expect((await bridge.bootstrap()).learner?.avatar_color).toBe("#ff3181");
  });

  it("shows each learner's own avatar on the learner picker", async () => {
    await saveLearner("Aarav", 14);
    await bridge.saveAvatarColor("#68B506");
    await bridge.newProfile();
    await saveLearner("Kavya", 15);
    await bridge.saveAvatarColor("#12A594");
    await bridge.logOut();

    // A laptop shared by several learners opens on the picker.
    render(<App />);
    await screen.findByRole("heading", { name: "Who’s talking today?" });
    const tile = (name: string) =>
      screen.getByRole("button", { name }).querySelector("[data-avatar]")?.getAttribute("data-avatar");
    expect(tile("Aarav")).toBe("green-orb");
    expect(tile("Kavya")).toBe("teal-arch");
  });

  it("moves a colour saved for the whole device onto the learner, once", async () => {
    await saveLearner("Aarav", 14);
    window.localStorage.setItem("ella-avatar-color", "#FF3181");

    render(<App />);
    await screen.findByText("Namaste, Aarav!");
    await waitFor(() => expect(sidebarAvatar()).toBe("pink-capsule"));
    await waitFor(() => expect(window.localStorage.getItem("ella-avatar-color")).toBeNull());
    expect((await bridge.bootstrap()).learner?.avatar_color).toBe("#FF3181");

    // It is the learner's now, not the device's, so it comes back with them.
    fireEvent.click(screen.getByRole("button", { name: /view profile/i }));
    fireEvent.click(await screen.findByRole("button", { name: "Log out" }));
    fireEvent.click(await screen.findByRole("button", { name: /log in/i }));
    expect(welcomeBackAvatar()).toBe("pink-capsule");
    fireEvent.click(screen.getByRole("button", { name: "Take me in" }));
    await typePin("Aarav");
    await screen.findByText("Namaste, Aarav!");
    expect(sidebarAvatar()).toBe("pink-capsule");
  });

  it("leaves a colour the learner picked since, and forgets the device's", async () => {
    await saveLearner("Aarav", 14);
    await bridge.saveAvatarColor("#68B506");
    window.localStorage.setItem("ella-avatar-color", "#FF3181");

    render(<App />);
    await screen.findByText("Namaste, Aarav!");
    await waitFor(() => expect(window.localStorage.getItem("ella-avatar-color")).toBeNull());
    expect(sidebarAvatar()).toBe("green-orb");
    expect((await bridge.bootstrap()).learner?.avatar_color).toBe("#68B506");
  });

  /** A learner already on Purple Pebble, on their profile. */
  async function openPebbleProfile() {
    await saveLearner("Aarav", 14);
    await bridge.saveAvatarColor("#9347DD");
    render(<App />);
    await screen.findByText("Namaste, Aarav!");
    fireEvent.click(screen.getByRole("button", { name: /view profile/i }));
    await screen.findByText("My profile");
  }

  it("shows the toast and the saved avatar when the backend refuses one", async () => {
    await openPebbleProfile();
    const refuse = vi
      .spyOn(bridge, "saveAvatarColor")
      .mockRejectedValueOnce(new Error("Ella could not save that colour."));
    try {
      fireEvent.click(screen.getByRole("button", { name: "Edit profile" }));
      fireEvent.click(screen.getByRole("button", { name: "Pink Capsule" }));
      // Straight away, with nothing covering the profile.
      expect(screen.getByRole("button", { name: "Pink Capsule" })).toHaveAttribute("aria-pressed", "true");
      expect(screen.queryByText("One moment…")).not.toBeInTheDocument();

      expect(await screen.findByRole("alert")).toHaveTextContent("Ella could not save that colour.");
      expect(screen.getByRole("button", { name: "Purple Pebble" })).toHaveAttribute("aria-pressed", "true");
    } finally {
      refuse.mockRestore();
    }
  });

  it("goes back to the saved avatar when two quick presses are both refused", async () => {
    await openPebbleProfile();
    const refuse = vi.spyOn(bridge, "saveAvatarColor").mockRejectedValue(new Error("Ella could not save that colour."));
    try {
      fireEvent.click(screen.getByRole("button", { name: "Edit profile" }));
      fireEvent.click(screen.getByRole("button", { name: "Pink Capsule" }));
      fireEvent.click(screen.getByRole("button", { name: "Green Orb" }));
      await screen.findByRole("alert");
      // Neither was saved, so neither stays: the avatar is the stored Purple
      // Pebble, not the Pink Capsule that was only ever shown.
      await waitFor(() =>
        expect(screen.getByRole("button", { name: "Purple Pebble" })).toHaveAttribute("aria-pressed", "true"),
      );
      expect((await bridge.bootstrap()).learner?.avatar_color).toBe("#9347DD");
    } finally {
      refuse.mockRestore();
    }
  });

  it("keeps a colour picked while the figures after a talk are still being re-read", async () => {
    await saveLearner("Meera", 12);
    render(<App />);
    await screen.findByText("Namaste, Meera!");
    fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
    await screen.findByText("End talk");

    // Hold the re-read that follows the end of the talk until after the
    // colour has been picked and saved.
    const read = bridge.bootstrap.bind(bridge);
    let release!: () => void;
    const held = new Promise<void>((resolve) => (release = resolve));
    const reread = vi.spyOn(bridge, "bootstrap").mockImplementationOnce(async () => {
      const stale = await read();
      await held;
      return stale;
    });
    try {
      fireEvent.click(screen.getByText("End talk"));
      await waitFor(() => expect(reread).toHaveBeenCalled());
      fireEvent.click(await screen.findByRole("button", { name: "Done" }));
      fireEvent.click(await screen.findByRole("button", { name: /view profile/i }));
      fireEvent.click(await screen.findByRole("button", { name: "Edit profile" }));
      fireEvent.click(screen.getByRole("button", { name: "Pink Capsule" }));
      await waitFor(async () => expect((await read()).learner?.avatar_color).toBe("#FF3181"));

      await act(async () => {
        release();
        await held;
      });
      expect(screen.getByRole("button", { name: "Pink Capsule" })).toHaveAttribute("aria-pressed", "true");
    } finally {
      reread.mockRestore();
    }
  });
});

/** The figure on one of the profile's stat tiles. */
function statTile(label: string): string | null {
  return screen.getByText(label).previousElementSibling?.textContent ?? null;
}

/** The avatar the sidebar draws the learner as. */
function sidebarAvatar(): string | null {
  return avatarIn(".sidebar");
}

/** The avatar the welcome-back step greets the learner with. */
function welcomeBackAvatar(): string | null {
  return avatarIn('[data-screen="onboarding-welcome-back"]');
}

/** The avatar standing on the profile's card, not the ones to pick from. */
function heroAvatar(): string | null {
  return document.querySelector(".profile-hero .learner-avatar")?.getAttribute("data-avatar") ?? null;
}

function avatarIn(container: string): string | null {
  return document.querySelector(`${container} [data-avatar]`)?.getAttribute("data-avatar") ?? null;
}

/** Name and age, skip the mic check, and arrive at the placement chat. */
async function reachPlacement(name: string, age = "14") {
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: /let’s start/i }));
  fireEvent.change(screen.getByLabelText("What should Ella call you?"), { target: { value: name } });
  fireEvent.click(screen.getByRole("button", { name: "Continue" }));
  fireEvent.change(screen.getByLabelText(`And how old are you, ${name}?`), { target: { value: age } });
  fireEvent.click(screen.getByRole("button", { name: "Continue" }));
  await choosePin();
  fireEvent.click(await screen.findByRole("button", { name: /skip this check/i }));
  await screen.findByRole("button", { name: "Skip" });
}

/** Types answers into the talk on screen, each once the last has been taken. */
async function typeAnswers(count: number) {
  fireEvent.click(await screen.findByRole("button", { name: /type instead/i }));
  for (let answer = 1; answer <= count; answer += 1) {
    const field = await screen.findByLabelText("Your answer");
    await waitFor(() => expect(field).toBeEnabled());
    fireEvent.change(field, { target: { value: `I spent the morning with my family, part ${answer}` } });
    fireEvent.click(screen.getByRole("button", { name: "Send answer" }));
    await waitFor(() => expect(screen.queryByLabelText("Your answer")?.getAttribute("value") ?? "").toBe(""));
  }
}

describe("Ella levels", () => {
  beforeEach(() => {
    window.localStorage.clear();
    // Ella finishes each line at once, so what follows a chat's last turn
    // comes straight after it rather than after the playback watchdog.
    vi.spyOn(window.speechSynthesis, "speak").mockImplementation((utterance: SpeechSynthesisUtterance) => {
      setTimeout(() => utterance.onend?.call(utterance, new Event("end") as SpeechSynthesisEvent), 0);
    });
  });
  afterEach(() => vi.restoreAllMocks());

  it("finds the learner's level in a placement chat and lands home with it", async () => {
    await reachPlacement("Aarav");
    expect(screen.getByText("Your level")).toBeInTheDocument();
    expect(promptText()).toBe("So Aarav, tell me about your day so far!");

    // Without a model the chat runs to the shortest length allowed: five answers.
    await typeAnswers(5);
    expect(await screen.findByText("Finding My Voice")).toBeInTheDocument();
    expect(screen.getByText("That was lovely, Aarav!")).toBeInTheDocument();
    expect(screen.getByText(/Level 3 of 6 · Step 1/)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /let’s go/i }));
    await screen.findByText("Namaste, Aarav!");
    const card = screen.getByRole("button", { name: "My level: Finding My Voice. See all levels" });
    expect(card).toHaveTextContent("Step 1 of 5");
    expect(card).toHaveTextContent("0% to level 4");
    expect((await bridge.bootstrap()).standing?.placed).toBe(true);
  });

  /** The streak goal standing the backend sends a signed-in learner, as the
   * test sets it, and its set_streak_goal, which keeps what it is sent. */
  function streakGoals(standing: () => StreakGoalStanding, set: (days: number) => Promise<StreakGoalStanding>) {
    const read = bridge.bootstrap.bind(bridge);
    const boot = vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      return snapshot.learner ? { ...snapshot, streak_goal: standing() } : snapshot;
    });
    const kept = vi.fn(set);
    (bridge as EllaBridge).setStreakGoal = kept;
    return {
      kept,
      done: () => {
        boot.mockRestore();
        delete (bridge as EllaBridge).setStreakGoal;
      },
    };
  }

  it("asks a new learner to commit to a streak goal after the placement chat, as Mobile, and keeps it", async () => {
    let goal: number | null = null;
    const goals = streakGoals(
      () => (goal ? { goal: { days: goal, reached: false } } : { choices: [7, 14, 30], ask: true }),
      async (days) => {
        goal = days || null;
        return { goal: { days, reached: false } };
      },
    );
    const sent = vi.spyOn(analytics, "event");
    try {
      await reachPlacement("Aarav");
      fireEvent.click(screen.getByRole("button", { name: "Skip" }));
      expect(await screen.findByRole("heading", { name: "Commit to a streak goal" })).toBeInTheDocument();
      expect(screen.getByText("Talk with Ella 7 days in a row. Good!")).toBeInTheDocument();
      expect(sent.mock.calls.some(([name]) => name === "tutorial_complete")).toBe(true);
      fireEvent.click(screen.getByRole("radio", { name: "30 days in a row, Amazing" }));
      expect(screen.getByText("Talk with Ella 30 days in a row. Amazing!")).toBeInTheDocument();
      await act(async () => {
        fireEvent.click(screen.getByRole("button", { name: "Commit to my goal" }));
      });
      await screen.findByText("Namaste, Aarav!");
      expect(goals.kept).toHaveBeenCalledWith(30);
      expect(sent).toHaveBeenCalledWith("streak_goal_set", { days: 30 });
      expect(await screen.findByTestId("streak-goal")).toHaveTextContent("of 30");
      expect(screen.queryByTestId("streak-goal-page")).toBeNull();
    } finally {
      goals.done();
    }
  });

  it("goes straight home after a placement chat that turned to support, and for a learner already on a goal", async () => {
    let standing: StreakGoalStanding = { choices: [7, 14, 30] };
    const goals = streakGoals(
      () => standing,
      async () => standing,
    );
    try {
      await reachPlacement("Riya");
      fireEvent.click(screen.getByRole("button", { name: "Skip" }));
      await screen.findByText("Namaste, Riya!");
      expect(screen.queryByTestId("streak-goal-page")).toBeNull();
      expect(goals.kept).not.toHaveBeenCalled();
    } finally {
      goals.done();
    }
    cleanup();
    window.localStorage.clear();
    standing = { goal: { days: 7, reached: false } };
    const again = streakGoals(
      () => standing,
      async () => standing,
    );
    try {
      await reachPlacement("Kabir");
      fireEvent.click(screen.getByRole("button", { name: "Skip" }));
      await screen.findByText("Namaste, Kabir!");
      expect(screen.queryByTestId("streak-goal-page")).toBeNull();
    } finally {
      again.done();
    }
  });

  it("keeps a goal that could not be kept yet on the laptop, and answers the next recap's ask with it", async () => {
    let goal: number | null = null;
    let streak = false;
    const goals = streakGoals(
      () => (goal ? { goal: { days: goal, reached: false } } : streak ? { choices: [7, 14, 30], ask: true } : {}),
      async (days) => {
        if (!streak) throw new Error("A goal needs a streak: talk with Ella first.");
        goal = days || null;
        return { goal: { days, reached: false } };
      },
    );
    try {
      // A skipped chat begins no streak: the page offers the first goals.
      await reachPlacement("Meera");
      fireEvent.click(screen.getByRole("button", { name: "Skip" }));
      await screen.findByRole("heading", { name: "Commit to a streak goal" });
      fireEvent.click(screen.getByRole("radio", { name: "14 days in a row, Great" }));
      await act(async () => {
        fireEvent.click(screen.getByRole("button", { name: "Commit to my goal" }));
      });
      await screen.findByText("Namaste, Meera!");
      const pledge = goalPledgeKey(learnerKey(await bridge.bootstrap()));
      await waitFor(() => expect(window.localStorage.getItem(pledge)).toBe("14"));

      // The first talk's recap asks: the goal kept answers it, unasked.
      streak = true;
      fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
      await screen.findByText("End talk");
      await typeAnswers(3);
      fireEvent.click(screen.getByRole("button", { name: "End talk" }));
      await screen.findByRole("heading", { name: "Nice talking, Meera!" });
      await act(async () => {
        fireEvent.click(screen.getByRole("button", { name: "Done" }));
      });
      await screen.findByText("Namaste, Meera!");
      await waitFor(() => expect(goals.kept).toHaveBeenLastCalledWith(14));
      expect(screen.queryByRole("dialog", { name: "Pick a goal" })).toBeNull();
      expect(window.localStorage.getItem(pledge)).toBeNull();
      expect(await screen.findByTestId("streak-goal")).toHaveTextContent("of 14");
    } finally {
      goals.done();
    }
  });

  it("with the island map on, introduces Ella after the PIN, keeps the answers, and is passed by once through", async () => {
    const read = bridge.bootstrap.bind(bridge);
    let kept: OnboardingAnswers = {};
    const boot = vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      return snapshot.learner ? { ...snapshot, onboarding_answers: kept } : snapshot;
    });
    const keep = vi.fn(async (field: IntroField, value: string | null) => {
      kept = { ...kept, [field]: value ?? undefined };
      return kept;
    });
    (bridge as EllaBridge).keepOnboardingAnswer = keep;
    try {
      render(<App />);
      fireEvent.click(await screen.findByRole("button", { name: /let’s start/i }));
      fireEvent.change(screen.getByLabelText("What should Ella call you?"), { target: { value: "Ira" } });
      fireEvent.click(screen.getByRole("button", { name: "Continue" }));
      fireEvent.change(screen.getByLabelText("And how old are you, Ira?"), { target: { value: "15" } });
      fireEvent.click(screen.getByRole("button", { name: "Continue" }));
      await choosePin();

      expect(await screen.findByText("Hi Ira! I'm Ella.")).toBeInTheDocument();
      for (let tap = 0; tap < 5; tap += 1) fireEvent.click(document.querySelector(".intro__tap")!);
      fireEvent.click(screen.getByRole("button", { name: "Hindi · हिन्दी" }));
      expect(keep).toHaveBeenCalledWith("mother_tongue", "hindi");
      await screen.findByRole("heading", { name: "When do you want to practise English?" });
      fireEvent.click(screen.getByRole("button", { name: "Skip" }));
      fireEvent.click(screen.getByRole("button", { name: "5 minutes" }));
      expect(await screen.findByRole("button", { name: /skip this check/i })).toBeInTheDocument();
      expect(keep).toHaveBeenLastCalledWith("daily_minutes", "5");

      // Back from the mic check is the age step; on again, neither the PIN
      // nor the introduction comes back.
      fireEvent.click(screen.getByRole("button", { name: "Go back" }));
      await screen.findByLabelText("And how old are you, Ira?");
      fireEvent.click(screen.getByRole("button", { name: "Continue" }));
      expect(await screen.findByRole("button", { name: /skip this check/i })).toBeInTheDocument();
      expect(screen.queryByText("Hi Ira! I'm Ella.")).toBeNull();
      expect(screen.queryByLabelText("Choose your PIN")).toBeNull();
    } finally {
      boot.mockRestore();
      delete (bridge as EllaBridge).keepOnboardingAnswer;
    }
  });

  it("with the map off, goes from the PIN straight to the mic check, as before", async () => {
    await reachPlacement("Dev");
    expect(document.querySelector("[data-screen='onboarding-intro']")).toBeNull();
  });

  it("counts the tutorial done when onboarding's placement chat is skipped, and never again from Find my level", async () => {
    const sent = vi.spyOn(analytics, "event");
    const tutorials = () => sent.mock.calls.filter(([name]) => name === "tutorial_complete");
    try {
      await reachPlacement("Riya");
      fireEvent.click(screen.getByRole("button", { name: "Skip" }));
      await screen.findByText("Namaste, Riya!");
      expect(tutorials()).toHaveLength(1);

      // The chat taken later from the level map places her, and counts nothing more.
      fireEvent.click(screen.getByRole("button", { name: /my level: finding my voice/i }));
      fireEvent.click(await screen.findByRole("button", { name: "Not sure? Find my level" }));
      await typeAnswers(5);
      fireEvent.click(await screen.findByRole("button", { name: /let’s go/i }));
      await screen.findByText("Namaste, Riya!");
      expect((await bridge.bootstrap()).standing?.placed).toBe(true);
      expect(tutorials()).toHaveLength(1);
    } finally {
      sent.mockRestore();
    }
  });

  it("counts the tutorial done once a new learner's placement chat is over", async () => {
    const sent = vi.spyOn(analytics, "event");
    try {
      await reachPlacement("Aarav");
      await typeAnswers(5);
      fireEvent.click(await screen.findByRole("button", { name: /let’s go/i }));
      await screen.findByText("Namaste, Aarav!");
      expect(sent.mock.calls.filter(([name]) => name === "tutorial_complete")).toHaveLength(1);
    } finally {
      sent.mockRestore();
    }
  });

  it("does not count the tutorial when the picker switches from an unplaced learner to a placed one", async () => {
    // Kavya is placed through her own placement chat.
    await reachPlacement("Kavya");
    await typeAnswers(5);
    fireEvent.click(await screen.findByRole("button", { name: /let’s go/i }));
    await screen.findByText("Namaste, Kavya!");
    expect((await bridge.bootstrap()).standing?.placed).toBe(true);
    cleanup();
    // Riya is saved beside her, and never placed.
    await bridge.newProfile();
    await saveLearner("Riya", 14);
    await bridge.logOut();

    const sent = vi.spyOn(analytics, "event");
    try {
      render(<App />);
      fireEvent.click(await screen.findByRole("button", { name: "Riya" }));
      await typePin("Riya");
      await screen.findByText("Namaste, Riya!");
      expect((await bridge.bootstrap()).standing?.placed).toBe(false);
      fireEvent.click(screen.getByRole("button", { name: /view profile/i }));
      await screen.findByText("My profile");
      fireEvent.click(screen.getByRole("button", { name: /switch learner/i }));
      fireEvent.click(await screen.findByRole("button", { name: "Kavya" }));
      await typePin("Kavya");
      await screen.findByText("Namaste, Kavya!");
      expect(sent).toHaveBeenCalledWith("login", expect.anything());
      expect(sent.mock.calls.filter(([name]) => name === "tutorial_complete")).toHaveLength(0);
    } finally {
      sent.mockRestore();
    }
  });

  it("reports the PIN gate as its own screen, and Home once the PIN is chosen", async () => {
    const shown = vi.spyOn(analytics, "screen");
    try {
      // Log in on a laptop nobody has used: a name, then the PIN to choose.
      render(<App />);
      fireEvent.click(await screen.findByRole("button", { name: /log in/i }));
      fireEvent.change(screen.getByLabelText("Welcome back! What is your name?"), { target: { value: "Meera" } });
      fireEvent.click(screen.getByRole("button", { name: "Take me in" }));
      await screen.findByRole("heading", { name: "Choose your PIN, Meera" });
      await waitFor(() => expect(shown).toHaveBeenLastCalledWith("pin_gate"));
      expect(shown).not.toHaveBeenCalledWith("home");

      await choosePin("Choose your PIN, Meera");
      await screen.findByText("Namaste, Meera!");
      await waitFor(() => expect(shown).toHaveBeenLastCalledWith("home"));
    } finally {
      shown.mockRestore();
    }
  });

  it("goes straight home when the placement chat is skipped, placing nobody", async () => {
    await reachPlacement("Riya");
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    await screen.findByText("Namaste, Riya!");
    expect((await bridge.bootstrap()).standing?.placed).toBe(false);
    // The skipped chat is closed, not left waiting as an unfinished talk.
    expect(screen.queryByText("Unfinished talk")).not.toBeInTheDocument();
  });

  it("lets the learner try again when the level could not be read", async () => {
    const real = bridge.assessSession.bind(bridge);
    const failing = vi
      .spyOn(bridge, "assessSession")
      .mockRejectedValueOnce(new Error("Ella could not work out your level just now. Try again in a moment."))
      .mockImplementation(real);
    try {
      await reachPlacement("Kabir");
      await typeAnswers(5);
      expect(await screen.findByRole("alert")).toHaveTextContent("could not work out your level");
      fireEvent.click(screen.getByRole("button", { name: "Try again" }));
      expect(await screen.findByText("Finding My Voice")).toBeInTheDocument();
    } finally {
      failing.mockRestore();
    }
  });

  /** A learner placed at Step 2 of A2 who owes the level check until `owed`
   * says otherwise, as a build with the check's cut-off sees them. */
  function owingTheLevelCheck(owed: () => boolean) {
    seedLearner({ level_code: "A2", step: 2, placed: true });
    const read = bridge.bootstrap.bind(bridge);
    return vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      return snapshot.learner ? { ...snapshot, placement_recheck_due: owed() } : snapshot;
    });
  }

  it("invites a learner who owes the level check from Home, and every other talk waits for it", async () => {
    const due = owingTheLevelCheck(() => true);
    const talk = vi.spyOn(bridge, "startSession");
    const check = vi.spyOn(bridge, "startPlacement");
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      const invitation = screen.getByTestId("level-check-invitation");
      expect(invitation).toHaveTextContent("I’ve updated how I choose your practice.");
      expect(screen.queryByText("Today’s talk")).not.toBeInTheDocument();

      // A topic picked from More topics opens the check's invitation instead.
      fireEvent.click(document.querySelector(".topics button") as HTMLElement);
      expect(await screen.findByTestId("level-check-intro")).toHaveTextContent("Let’s talk to see what fits");
      expect(screen.getByText("Talk with Ella")).toBeInTheDocument();
      expect(talk).not.toHaveBeenCalled();
      expect(check).not.toHaveBeenCalled();
      fireEvent.click(screen.getByRole("button", { name: "Back to Home" }));
      await screen.findByTestId("level-check-invitation");

      // Home's own invitation opens the chat at once.
      fireEvent.click(within(screen.getByTestId("level-check-invitation")).getByRole("button", { name: /start talking/i }));
      await screen.findByRole("button", { name: "Skip" });
      expect(check).toHaveBeenCalledTimes(1);
      expect(talk).not.toHaveBeenCalled();
    } finally {
      due.mockRestore();
      talk.mockRestore();
      check.mockRestore();
    }
  });

  it("asks for a full talk again when the check heard too little, and lands home once it reads a level", async () => {
    let owed = true;
    const due = owingTheLevelCheck(() => owed);
    const real = bridge.assessSession.bind(bridge);
    const assess = vi
      .spyOn(bridge, "assessSession")
      .mockImplementationOnce(async (sessionId) => ({ ...(await real(sessionId)), scored: false }))
      .mockImplementation(async (sessionId) => {
        owed = false;
        return real(sessionId);
      });
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      fireEvent.click(within(screen.getByTestId("level-check-invitation")).getByRole("button", { name: /start talking/i }));
      await typeAnswers(5);
      expect(await screen.findByTestId("level-check-intro")).toHaveTextContent(
        "Finish a full talk with Ella so she can check your level.",
      );
      fireEvent.click(screen.getByRole("button", { name: "Try again" }));
      await typeAnswers(5);
      expect(await screen.findByText(/Level \d of 6 · Step \d/)).toBeInTheDocument();
      fireEvent.click(screen.getByRole("button", { name: /let’s go/i }));
      await screen.findByText("Namaste, Asha!");
      await waitFor(() => expect(screen.queryByTestId("level-check-invitation")).not.toBeInTheDocument());
      expect(screen.getByText(/Today’s/)).toBeInTheDocument();
      expect(assess).toHaveBeenCalledTimes(2);
    } finally {
      due.mockRestore();
      assess.mockRestore();
    }
  });

  it("reads a level check that was skipped part way, as on Ella Mobile", async () => {
    const due = owingTheLevelCheck(() => true);
    const assess = vi.spyOn(bridge, "assessSession");
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      fireEvent.click(within(screen.getByTestId("level-check-invitation")).getByRole("button", { name: /start talking/i }));
      await typeAnswers(2);
      fireEvent.click(screen.getByRole("button", { name: "Skip" }));
      // Two answers read no level, so a full talk is asked for again.
      expect(await screen.findByTestId("level-check-intro")).toHaveTextContent("Finish a full talk");
      expect(assess).toHaveBeenCalledTimes(1);
    } finally {
      due.mockRestore();
      assess.mockRestore();
    }
  });

  it("shows where a talk left the learner, and opens the level map from there", async () => {
    await onboard("Meera");
    fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
    await screen.findByText("End talk");
    await typeAnswers(1);
    fireEvent.click(screen.getByRole("button", { name: "End talk" }));

    const level = await screen.findByRole("button", { name: /See all levels/ });
    expect(level).toHaveTextContent("Level 3");
    expect(level).toHaveTextContent("Finding My Voice");
    expect(screen.queryByText("Step complete!")).not.toBeInTheDocument();

    fireEvent.click(level);
    expect(await screen.findByRole("heading", { name: "Levels and badges" })).toBeInTheDocument();
    const path = await screen.findByRole("list", { name: "Levels" });
    expect(path.querySelectorAll(".level-stop")).toHaveLength(6);
    expect(path.querySelector(".level-stop.is-current")).toHaveTextContent("You’re here · 0% to level 4");
    expect(path.querySelector(".level-stop.is-current")).toHaveTextContent("Step 1 of 5 · 0 of 4 skills passed");
    const page = screen.getByRole("region", { name: "Level 3: Finding My Voice" });
    expect(page).toHaveTextContent("Step 1 of 5 on the way to level 4.");
    // The step the learner is on is a card of its skills, none started yet.
    const here = within(page).getByRole("region", { name: "Step 1 · You’re here Finding better words" });
    const cards = here.querySelectorAll(".skill-card");
    expect([...cards].map((card) => card.querySelector(".skill-card__name")?.textContent)).toEqual([
      "Describing words",
      "Idioms",
      "Present perfect",
      "Rephrasing",
    ]);
    expect([...cards].every((card) => card.textContent?.includes("Not started"))).toBe(true);
    expect(here.querySelectorAll(".skill-circles i.is-filled")).toHaveLength(0);
    // What each skill is, in the curriculum's words, for a screen reader.
    expect(cards[0]).toHaveTextContent("I can use a wider range of descriptive words");
    // The steps ahead say when they open, and nothing opens them yet.
    expect([...page.querySelectorAll(".step-row.is-locked")].map((row) => row.textContent)).toEqual([
      "Talking about the past with more precisionStep 2 · Opens after Step 1",
      "Expressing opinions with depthStep 3 · Opens after Step 2",
      "Speaking for longer without losing the threadStep 4 · Opens after Step 3",
      "Handling unpredictable conversationsStep 5 · Opens after Step 4",
    ]);
    expect(within(page).queryByRole("button", { expanded: false })).not.toBeInTheDocument();
    expect(page).toHaveTextContent("The first circle fills when you use a skill in a talk.");
    // The badges the design files at this level, still to earn.
    expect(page).toHaveTextContent("Badges at level 3");
    expect(page).toHaveTextContent("Bargainer");
    expect(page).toHaveTextContent("Deposit back");

    // Another level's page is a press away: every step done, each opening on
    // its skills.
    fireEvent.click(screen.getByRole("button", { name: /Pre-Beginner/ }));
    const first = screen.getByRole("region", { name: "Level 1: Pre-Beginner" });
    expect(first).toHaveTextContent("You’ve already passed this level.");
    expect(first).toHaveTextContent("All done");
    const steps = within(first).getAllByRole("button", { expanded: false });
    expect(steps.map((step) => step.textContent)).toEqual([
      "First wordsStep 1 · Done",
      "I am and I have gotStep 2 · Done",
      "I like and I don’t likeStep 3 · Done",
      "I canStep 4 · Done",
      "What is happening?Step 5 · Done",
    ]);
    // And a level above theirs is a step at a time, from the level below.
    fireEvent.click(screen.getByRole("button", { name: /Speaking Freely/ }));
    const next = screen.getByRole("region", { name: "Level 4: Speaking Freely" });
    expect(next).toHaveTextContent("Not started");
    expect(next.querySelector(".step-row")).toHaveTextContent("Step 1 · Opens after level 3");
    expect(next.querySelectorAll(".step-row.is-locked")).toHaveLength(5);
  });

  it("shows where each skill of the learner's step stands, and opens a finished step on its skills", async () => {
    seedLearner({ level_code: "A2", step: 3, placed: true });
    const ladder = levelsAt({ level: "A2", step: 3 });
    const [phrases, conditional, modals, reasons] = ladder[2].steps[2].skills;
    Object.assign(phrases, { standing: "shown", topics: ["Street food stories", "Booking a cab"] });
    Object.assign(conditional, {
      passed: true,
      standing: "done",
      topics: ["Booking a cab", "Talk a stall price down"],
    });
    Object.assign(modals, { standing: "practising" });
    Object.assign(reasons, { standing: "shown", topics: ["Street food stories"] });
    const levels = vi.spyOn(bridge, "levels").mockResolvedValue(ladder);
    try {
      render(<App />);
      fireEvent.click(await screen.findByRole("button", { name: /See all levels/ }));
      const path = await screen.findByRole("list", { name: "Levels" });
      // One of the four has passed, which is what moves the level's bar.
      expect(path.querySelector(".level-stop.is-current")).toHaveTextContent("Step 3 of 5 · 1 of 4 skills passed");
      const page = screen.getByRole("region", { name: "Level 3: Finding My Voice" });
      expect(page).toHaveTextContent("Step 3 of 5 on the way to level 4.");

      const here = within(page).getByRole("region", { name: /^Step 3 · You’re here/ });
      const card = (name: string) => within(here).getByText(name).closest(".skill-card") as HTMLElement;
      // Shown in talks on two topics, but not yet as strongly as passing asks.
      expect(card("Opinion phrases")).toHaveTextContent("Shown in Street food stories, Booking a cab");
      expect(card("Opinion phrases")).toHaveTextContent("Almost there");
      expect(card("Opinion phrases")).toHaveTextContent("Use it again in your talks.");
      // Shown on one topic: a new one is what it needs next.
      expect(card("Reason and example")).toHaveTextContent("Almost there");
      expect(card("Reason and example")).toHaveTextContent("Use it again in a talk on a new topic.");
      expect(card("Reason and example").querySelectorAll(".is-filled")).toHaveLength(1);
      expect(card("Reason and example").querySelectorAll(".is-next")).toHaveLength(1);
      expect(card("First conditional")).toHaveTextContent("Done");
      expect(card("First conditional").querySelectorAll(".skill-circles.is-done .is-filled")).toHaveLength(2);
      expect(card("Modal verbs")).toHaveTextContent("Practising");
      expect(card("Modal verbs")).toHaveTextContent("Keep using it in your talks.");
      expect(card("Modal verbs").querySelectorAll(".is-filled")).toHaveLength(0);
      expect(card("Modal verbs").querySelectorAll(".is-next")).toHaveLength(1);

      // The steps behind are rows that open on their skills, and close again.
      const done = within(page).getAllByRole("button", { expanded: false });
      expect(done.map((row) => row.textContent)).toEqual([
        "Finding better wordsStep 1 · Done",
        "Talking about the past with more precisionStep 2 · Done",
      ]);
      const skills = document.getElementById(done[0].getAttribute("aria-controls") ?? "") as HTMLElement;
      expect(skills).not.toBeVisible();
      fireEvent.click(done[0]);
      expect(done[0]).toHaveAttribute("aria-expanded", "true");
      expect(skills).toBeVisible();
      expect(skills).toHaveAccessibleName("Skills of step 1");
      expect([...skills.querySelectorAll("li.is-passed")].map((chip) => chip.textContent)).toEqual([
        "Describing words",
        "Idioms",
        "Present perfect",
        "Rephrasing",
      ]);
      fireEvent.click(done[0]);
      expect(skills).not.toBeVisible();
      expect([...page.querySelectorAll(".step-row.is-locked .step-row__note")].map((note) => note.textContent)).toEqual([
        "Step 4 · Opens after Step 3",
        "Step 5 · Opens after Step 4",
      ]);
    } finally {
      levels.mockRestore();
    }
  });

  it("says when the learner's level is the last one", async () => {
    seedLearner({ level_code: "C1", step: 2, placed: true });
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: /See all levels/ }));
    await screen.findByRole("list", { name: "Levels" });
    const page = screen.getByRole("region", { name: "Level 6: Fluent" });
    expect(page).toHaveTextContent("Step 2 of 5, the last level.");
    expect(within(page).getByRole("region", { name: /^Step 2 · You’re here/ })).toHaveTextContent("Grammar as craft");
  });

  it("asks what a talk did as its last turn arrives, while Ella says goodbye, and only once", async () => {
    const assess = vi.spyOn(bridge, "assessSession");
    let goodbye: SpeechSynthesisUtterance | undefined;
    vi.mocked(window.speechSynthesis.speak).mockImplementation((utterance: SpeechSynthesisUtterance) => {
      // Every line ends at once, but the one after the last answer is still
      // being said.
      if (assess.mock.calls.length > 0 || goodbye) {
        goodbye = utterance;
        return;
      }
      setTimeout(() => utterance.onend?.call(utterance, new Event("end") as SpeechSynthesisEvent), 0);
    });
    await onboard("Nina");
    fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
    await screen.findByText("End talk");
    // The preview's talk closes itself on its sixth answer.
    await typeAnswers(6);
    await waitFor(() => expect(assess).toHaveBeenCalledTimes(1));
    expect(screen.queryByRole("heading", { name: "Nice talking, Nina!" })).not.toBeInTheDocument();

    await waitFor(() => expect(goodbye).toBeDefined());
    act(() => goodbye?.onend?.call(goodbye, new Event("end") as SpeechSynthesisEvent));
    expect(await screen.findByRole("heading", { name: "Nice talking, Nina!" })).toBeInTheDocument();
    // What went well is there from the first moment of the recap.
    expect(screen.getByRole("region", { name: "Went well" }).querySelectorAll("li")).not.toHaveLength(0);
    expect(assess).toHaveBeenCalledTimes(1);
  });

  it("celebrates a talk that finished a step, and one that finished a level", async () => {
    const standing = {
      level_number: 3,
      level_count: 6,
      level_name: "Finding My Voice",
      step: 2,
      step_count: 5,
      step_title: "Next step",
      percent: 25,
      placed: true,
    };
    const assess = vi.spyOn(bridge, "assessSession").mockImplementation(async (sessionId) => ({
      session_id: sessionId,
      kind: "talk",
      standing,
      advanced: "step",
      skills: [{ label: "Past time words", count: 2 }],
      scored: true,
    }));
    try {
      await onboard("Ira");
      fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
      await screen.findByText("End talk");
      await typeAnswers(1);
      fireEvent.click(screen.getByRole("button", { name: "End talk" }));
      expect(await screen.findByText("Step complete!")).toBeInTheDocument();
      expect(screen.getByText("On to Step 2 of Finding My Voice.")).toBeInTheDocument();
      expect(screen.getByLabelText("Past time words: 2 talks")).toHaveTextContent("Past time words");

      assess.mockImplementation(async (sessionId) => ({
        session_id: sessionId,
        kind: "talk",
        standing: { ...standing, level_number: 4, level_name: "Speaking Freely", step: 1, percent: 0 },
        advanced: "level",
        skills: [],
        scored: true,
      }));
      fireEvent.click(screen.getByRole("button", { name: "Done" }));
      fireEvent.click(await screen.findByRole("button", { name: /start talking/i }));
      await screen.findByText("End talk");
      await typeAnswers(1);
      fireEvent.click(screen.getByRole("button", { name: "End talk" }));
      expect(await screen.findByText("Level up!")).toBeInTheDocument();
      expect(screen.getByText("You’ve reached Speaking Freely.")).toBeInTheDocument();
    } finally {
      assess.mockRestore();
    }
  });

  it("still celebrates a finished step when the learner left the summary before it was known", async () => {
    let answer: ((assessment: Assessment) => void) | undefined;
    const assess = vi.spyOn(bridge, "assessSession").mockImplementation(
      () => new Promise<Assessment>((resolve) => (answer = resolve)),
    );
    try {
      await onboard("Tara");
      fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
      await screen.findByText("End talk");
      await typeAnswers(3);
      fireEvent.click(screen.getByRole("button", { name: "End talk" }));
      expect(await screen.findAllByRole("status", { name: "Ella is looking back over your talk…" })).not.toHaveLength(0);
      fireEvent.click(screen.getByRole("button", { name: "Done" }));
      await screen.findByText("Namaste, Tara!");

      const sessionId = assess.mock.calls[0][0];
      act(() =>
        answer?.({
          session_id: sessionId,
          kind: "talk",
          standing: {
            level_number: 3,
            level_count: 6,
            level_name: "Finding My Voice",
            step: 2,
            step_count: 5,
            step_title: "Next step",
            percent: 25,
            placed: true,
          },
          advanced: "step",
          skills: [],
          scored: true,
        }),
      );
      expect(await screen.findByText("Step complete!")).toBeInTheDocument();
      expect(screen.getByText("On to Step 2 of Finding My Voice.")).toBeInTheDocument();
      fireEvent.click(screen.getByRole("button", { name: "See levels" }));
      expect(await screen.findByRole("heading", { name: "Levels and badges" })).toBeInTheDocument();
      expect(screen.queryByText("Step complete!")).not.toBeInTheDocument();
    } finally {
      assess.mockRestore();
    }
  });

  /** Sri Lanka, crossed by the talk asked about: as `islandCrossing` gives it. */
  const SRI_LANKA = { island: 0, name: "Sri Lanka", talks: 12, lessons: 6, words: 140, minutes: 55 };

  /** The bridge says every talk asked about crossed `crossing`, for `body`. */
  async function withCrossing(
    crossing: typeof SRI_LANKA & { lap?: number },
    body: (asked: ReturnType<typeof vi.fn>) => Promise<void>,
  ) {
    const asked = vi.fn(async () => crossing);
    (bridge as EllaBridge).islandCrossing = asked;
    try {
      await body(asked);
    } finally {
      delete (bridge as EllaBridge).islandCrossing;
    }
  }

  it("asks which of the day's quests a talk did as it ends, and shows them on its recap", async () => {
    const asked = vi.fn(async (_sessionId: string) => ({
      day: "2026-12-22",
      quests: [
        { kind: "talks" as const, need: 1, title: "Have a talk", have: 1, done: true },
        { kind: "xp" as const, need: 20, title: "Earn 20 XP", have: 6, done: false },
        { kind: "lesson" as const, need: 1, title: "Do a lesson", have: 0, done: false },
      ],
      chest: { state: "locked" as const },
      finished: ["talks" as const],
    }));
    (bridge as EllaBridge).talkQuests = asked;
    try {
      await onboard("Tara");
      fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
      await screen.findByText("End talk");
      await typeAnswers(3);
      fireEvent.click(screen.getByRole("button", { name: "End talk" }));
      const tile = await screen.findByRole("region", { name: "Today's quests" });
      expect(asked).toHaveBeenCalledTimes(1);
      expect(tile).toHaveTextContent("Quest done!");
      expect(tile).toHaveTextContent("1 of 3 done today.");
    } finally {
      delete (bridge as EllaBridge).talkQuests;
    }
  });

  it("asks what a talk earned in shells once it is scored, and shows them on its recap", async () => {
    const asked = vi.fn(async (_sessionId: string) => ({
      shells: { earned: [{ for: "day" as const, shells: 5 }], total: 25 },
    }));
    (bridge as EllaBridge).talkPet = asked;
    try {
      await onboard("Tara");
      fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
      await screen.findByText("End talk");
      await typeAnswers(3);
      fireEvent.click(screen.getByRole("button", { name: "End talk" }));
      const tile = await screen.findByRole("region", { name: "Shells earned" });
      expect(asked).toHaveBeenCalled();
      expect(tile).toHaveTextContent("Shells earned!");
      expect(tile).toHaveTextContent("You have 25 shells now");
    } finally {
      delete (bridge as EllaBridge).talkPet;
    }
  });

  it("celebrates the pet a talk grew bigger on the way out of its recap, once, then goes Home", async () => {
    const asked = vi.fn(async (_sessionId: string) => ({
      pet_grew: { animal: "leopard" as const, stage: "young" as const, was: "baby" as const, step: "Talk about your day" },
    }));
    (bridge as EllaBridge).talkPet = asked;
    try {
      await onboard("Tara");
      fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
      await screen.findByText("End talk");
      await typeAnswers(3);
      fireEvent.click(screen.getByRole("button", { name: "End talk" }));
      await waitFor(() => expect(asked).toHaveBeenCalled());
      expect(screen.queryByTestId("pet-grew")).not.toBeInTheDocument();
      fireEvent.click(await screen.findByRole("button", { name: "Done" }));
      const party = await screen.findByTestId("pet-grew");
      expect(party).toHaveAttribute("aria-label", "Taru grew!");
      fireEvent.click(party.querySelector(".pet-grew__continue")!);
      expect(await screen.findByText("Namaste, Tara!")).toBeInTheDocument();
      expect(screen.queryByTestId("pet-grew")).not.toBeInTheDocument();
    } finally {
      delete (bridge as EllaBridge).talkPet;
    }
  });

  it("celebrates the pet on Home when the talk's answer comes after the learner left its recap", async () => {
    let answer: ((pet: TalkPet) => void) | undefined;
    const asked = vi.fn((_sessionId: string) => new Promise<TalkPet>((resolve) => (answer = resolve)));
    (bridge as EllaBridge).talkPet = asked;
    try {
      await onboard("Tara");
      fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
      await screen.findByText("End talk");
      await typeAnswers(3);
      fireEvent.click(screen.getByRole("button", { name: "End talk" }));
      await waitFor(() => expect(asked).toHaveBeenCalled());
      fireEvent.click(await screen.findByRole("button", { name: "Done" }));
      await screen.findByText("Namaste, Tara!");
      expect(screen.queryByTestId("pet-grew")).not.toBeInTheDocument();
      await act(async () => answer?.({ pet_grew: { animal: "leopard", stage: "young", was: "baby", step: "Step 1" } }));
      expect(await screen.findByTestId("pet-grew")).toHaveAttribute("aria-label", "Taru grew!");
    } finally {
      delete (bridge as EllaBridge).talkPet;
    }
  });

  it("holds the pet's growing while a second talk is open, and celebrates it once the learner is out of a talk", async () => {
    // Each talk's answer waits until the test gives it.
    const waiting = new Map<string, ((pet: TalkPet) => void)[]>();
    const asked = vi.fn(
      (sessionId: string) =>
        new Promise<TalkPet>((resolve) => waiting.set(sessionId, [...(waiting.get(sessionId) ?? []), resolve])),
    );
    (bridge as EllaBridge).talkPet = asked;
    const grew: TalkPet = { pet_grew: { animal: "leopard", stage: "young", was: "baby", step: "Step 1" } };
    try {
      await onboard("Tara");
      fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
      await screen.findByText("End talk");
      await typeAnswers(3);
      fireEvent.click(screen.getByRole("button", { name: "End talk" }));
      await waitFor(() => expect(asked).toHaveBeenCalled());
      const first = asked.mock.calls[0][0];
      fireEvent.click(await screen.findByRole("button", { name: "Done" }));
      await screen.findByText("Namaste, Tara!");
      // A second talk is open when the first one's answer comes.
      fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
      await screen.findByText("End talk");
      await act(async () => waiting.get(first)?.forEach((answer) => answer(grew)));
      expect(screen.queryByTestId("pet-grew")).not.toBeInTheDocument();
      expect(screen.getByText("End talk")).toBeInTheDocument();
      // Nor over the second talk's recap; on Home after it.
      await typeAnswers(3);
      fireEvent.click(screen.getByRole("button", { name: "End talk" }));
      const done = await screen.findByRole("button", { name: "Done" });
      expect(screen.queryByTestId("pet-grew")).not.toBeInTheDocument();
      fireEvent.click(done);
      expect(await screen.findByTestId("pet-grew")).toHaveAttribute("aria-label", "Taru grew!");
      expect(screen.getByText("Namaste, Tara!")).toBeInTheDocument();
    } finally {
      delete (bridge as EllaBridge).talkPet;
    }
  });

  it("holds the pet's growing through the talk Try again starts, and celebrates it once the learner is out of it", async () => {
    const complete = bridge.completeSession.bind(bridge);
    const ended = vi.spyOn(bridge, "completeSession").mockImplementation(async (sessionId) => ({
      ...(await complete(sessionId)),
      chore: {
        chore_id: "market-cloth-price",
        character_id: "stall-owner",
        unit: "Rs",
        direction: "down",
        target: 400,
        figure: 450,
        agreed: false,
        met: false,
        times_met: 0,
        last_line: "Rs 450, and not one rupee less.",
      },
    }));
    const waiting = new Map<string, ((pet: TalkPet) => void)[]>();
    const asked = vi.fn(
      (sessionId: string) =>
        new Promise<TalkPet>((resolve) => waiting.set(sessionId, [...(waiting.get(sessionId) ?? []), resolve])),
    );
    (bridge as EllaBridge).talkPet = asked;
    const grew: TalkPet = { pet_grew: { animal: "leopard", stage: "young", was: "baby", step: "Step 1" } };
    try {
      await openTalkPartners("Aarav", "14");
      fireEvent.click(screen.getByRole("button", { name: /talk a stall price down/i }));
      await screen.findByText("End talk");
      await typeAnswers(3);
      fireEvent.click(screen.getByRole("button", { name: "End talk" }));
      await waitFor(() => expect(asked).toHaveBeenCalled());
      const first = asked.mock.calls[0][0];
      // Try again, before the talk is scored, goes straight into a talk.
      fireEvent.click(await screen.findByRole("button", { name: "Try again" }));
      await screen.findByText("End talk");
      await act(async () => waiting.get(first)?.forEach((answer) => answer(grew)));
      expect(screen.queryByTestId("pet-grew")).not.toBeInTheDocument();
      expect(screen.getByText("End talk")).toBeInTheDocument();
      // Nor over that talk's recap; once the learner is out of it.
      await typeAnswers(3);
      fireEvent.click(screen.getByRole("button", { name: "End talk" }));
      const done = await screen.findByRole("button", { name: "Done" });
      expect(screen.queryByTestId("pet-grew")).not.toBeInTheDocument();
      fireEvent.click(done);
      expect(await screen.findByTestId("pet-grew")).toHaveAttribute("aria-label", "Taru grew!");
    } finally {
      ended.mockRestore();
      delete (bridge as EllaBridge).talkPet;
    }
  });

  it("holds a late growing while the day's chest is being opened, and celebrates it once the chest is collected", async () => {
    const PATH = {
      island: 0,
      islands: [{ name: "Sri Lanka", stops: 4 }],
      walked: 1,
      part: 1,
      ready: false,
      talks_left: 1,
      goals: [{ kind: "words", have: 4, need: 10 }],
      done: false,
    };
    const quests = {
      day: "2026-12-22",
      quests: [
        { kind: "talks" as const, need: 1, title: "Have a talk", have: 1, done: true },
        { kind: "xp" as const, need: 20, title: "Earn 20 XP", have: 20, done: true },
        { kind: "lesson" as const, need: 1, title: "Do a lesson", have: 1, done: true },
      ],
      chest: { state: "ready" as const },
    };
    const read = bridge.bootstrap.bind(bridge);
    const home = vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      return snapshot.learner ? { ...snapshot, news: null, path: PATH, quests } : snapshot;
    });
    const answers: ((pet: TalkPet) => void)[] = [];
    (bridge as EllaBridge).talkPet = vi.fn(() => new Promise<TalkPet>((resolve) => answers.push(resolve)));
    (bridge as EllaBridge).openQuestChest = vi.fn(async () => ({ shells: 14, total: 14 }));
    try {
      await onboard("Tara");
      fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
      await screen.findByText("End talk");
      await typeAnswers(3);
      fireEvent.click(screen.getByRole("button", { name: "End talk" }));
      await waitFor(() => expect(answers.length).toBeGreaterThan(0));
      fireEvent.click(await screen.findByRole("button", { name: "Done" }));
      await screen.findByText("Namaste, Tara!");
      fireEvent.click(screen.getByRole("button", { name: /your chest is ready/i }));
      // The answer comes with the chest opening: the chest is seen first.
      await act(async () =>
        answers.forEach((answer) =>
          answer({ pet_grew: { animal: "leopard", stage: "young", was: "baby", step: "Step 1" } }),
        ),
      );
      expect(screen.queryByTestId("pet-grew")).not.toBeInTheDocument();
      expect(await screen.findByText("Chest opened!", {}, { timeout: 3000 })).toBeInTheDocument();
      expect(screen.queryByTestId("pet-grew")).not.toBeInTheDocument();
      fireEvent.click(screen.getByRole("button", { name: "Collect" }));
      expect(await screen.findByTestId("pet-grew")).toHaveAttribute("aria-label", "Taru grew!");
      expect(screen.queryByTestId("chest-celebration")).not.toBeInTheDocument();
    } finally {
      delete (bridge as EllaBridge).talkPet;
      delete (bridge as EllaBridge).openQuestChest;
      home.mockRestore();
    }
  }, 15000);

  it("celebrates the pet on Levels when the learner leaves the recap by its Step complete! band", async () => {
    const standing = {
      level_number: 3,
      level_count: 6,
      level_name: "Finding My Voice",
      step: 2,
      step_count: 5,
      step_title: "Next step",
      percent: 25,
      placed: true,
    };
    const assess = vi.spyOn(bridge, "assessSession").mockImplementation(async (sessionId) => ({
      session_id: sessionId,
      kind: "talk",
      standing,
      advanced: "step",
      skills: [],
      scored: true,
    }));
    (bridge as EllaBridge).talkPet = vi.fn(async () => ({
      pet_grew: { animal: "leopard" as const, stage: "young" as const, was: "baby" as const, step: "Step 1" },
    }));
    try {
      await onboard("Tara");
      fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
      await screen.findByText("End talk");
      await typeAnswers(3);
      fireEvent.click(screen.getByRole("button", { name: "End talk" }));
      const band = (await screen.findByText("Step complete!")).closest("button") as HTMLElement;
      await waitFor(() => expect(bridge.talkPet).toHaveBeenCalled());
      fireEvent.click(band);
      expect(await screen.findByRole("heading", { name: "Levels and badges" })).toBeInTheDocument();
      expect(await screen.findByTestId("pet-grew")).toHaveAttribute("aria-label", "Taru grew!");
    } finally {
      assess.mockRestore();
      delete (bridge as EllaBridge).talkPet;
    }
  });

  it("celebrates the pet on the map once it has played the arrival, when the learner leaves the recap by its island", async () => {
    const PATH = {
      island: 2,
      islands: [{ name: "Sri Lanka", stops: 4 }, { name: "Maldives", stops: 4 }, { name: "Mauritius", stops: 5 }],
      walked: 0,
      part: 1,
      ready: false,
      talks_left: 1,
      goals: [{ kind: "words", have: 4, need: 10 }],
      done: false,
    };
    const read = bridge.bootstrap.bind(bridge);
    const home = vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      return snapshot.learner ? { ...snapshot, news: null, path: PATH } : snapshot;
    });
    const MALDIVES = { island: 1, name: "Maldives", talks: 9, lessons: 5, words: 220, minutes: 40 };
    (bridge as EllaBridge).talkPet = vi.fn(async () => ({
      pet_grew: { animal: "leopard" as const, stage: "young" as const, was: "baby" as const, step: "Step 1" },
    }));
    try {
      await withCrossing(MALDIVES, async () => {
        await onboard("Tara");
        fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
        await screen.findByText("End talk");
        await typeAnswers(3);
        fireEvent.click(screen.getByRole("button", { name: "End talk" }));
        const pill = await screen.findByTestId("island-crossed");
        await waitFor(() => expect(bridge.talkPet).toHaveBeenCalled());
        fireEvent.click(pill);
        await waitFor(() => expect(document.querySelector('[data-screen="islands"]')).not.toBeNull());
        // Not while the map plays the learner moving on; once it has.
        expect(screen.queryByTestId("pet-grew")).not.toBeInTheDocument();
        expect(await screen.findByTestId("pet-grew", {}, { timeout: 6000 })).toHaveAttribute("aria-label", "Taru grew!");
        expect(document.querySelector('[data-screen="islands"]')).not.toBeNull();
      });
    } finally {
      delete (bridge as EllaBridge).talkPet;
      home.mockRestore();
    }
  }, 15000);

  it("introduces the friend waiting on the island a talk crossed to on the way out of its recap", async () => {
    const PATH = {
      island: 2,
      islands: [{ name: "Sri Lanka", stops: 4 }, { name: "Maldives", stops: 4 }, { name: "Mauritius", stops: 5 }],
      walked: 0,
      part: 1,
      ready: false,
      talks_left: 1,
      goals: [{ kind: "words", have: 4, need: 10 }],
      done: false,
    };
    const read = bridge.bootstrap.bind(bridge);
    const home = vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      return snapshot.learner ? { ...snapshot, news: null, path: PATH } : snapshot;
    });
    const MALDIVES = { island: 1, name: "Maldives", talks: 9, lessons: 5, words: 220, minutes: 40 };
    const crossing = { ...MALDIVES, friend: { id: "dodo" as const, name: "Pip", kind: "Dodo", from: "Mauritius" } };
    const taru = {
      animal: "leopard" as const,
      name: "Taru",
      kind: "Sri Lankan leopard",
      from: "Sri Lanka",
      stage: "baby" as const,
      wears: {},
      story: [],
    };
    const animals = (["leopard", "dodo", "lemur", "polarbear", "tortoise", "devil"] as const).map((id, index) => ({
      id,
      name: ["Taru", "Pip", "Kiko", "Nuka", "Moss", "Tilly"][index],
      kind: id,
      from: ["Sri Lanka", "Mauritius", "Madagascar", "Greenland", "Galápagos", "Tasmania"][index],
      state: id === "leopard" ? ("with" as const) : id === "dodo" ? ("open" as const) : ("locked" as const),
    }));
    const PAGE = { shells: 40, animals, next_friend_in: null, pet: taru, slots: ["head", "face", "neck"], closet: [] };
    (bridge as EllaBridge).petPage = vi.fn(async () => PAGE);
    (bridge as EllaBridge).choosePet = vi.fn(async () => PAGE);
    try {
      await withCrossing(crossing, async () => {
        await onboard("Tara");
        fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
        await screen.findByText("End talk");
        await typeAnswers(3);
        fireEvent.click(screen.getByRole("button", { name: "End talk" }));
        expect(await screen.findByTestId("recap-friend-waiting")).toBeInTheDocument();
        fireEvent.click(screen.getByRole("button", { name: "Done" }));
        expect(await screen.findByText("Welcome to Mauritius! This is Pip. Taru will stay with you.")).toBeInTheDocument();
      });
    } finally {
      delete (bridge as EllaBridge).petPage;
      delete (bridge as EllaBridge).choosePet;
      home.mockRestore();
    }
  });

  it("still introduces the friend when what the talk earned cannot be had, after the learner left its recap", async () => {
    const PATH = {
      island: 2,
      islands: [{ name: "Sri Lanka", stops: 4 }, { name: "Maldives", stops: 4 }, { name: "Mauritius", stops: 5 }],
      walked: 0,
      part: 1,
      ready: false,
      talks_left: 1,
      goals: [{ kind: "words", have: 4, need: 10 }],
      done: false,
    };
    const read = bridge.bootstrap.bind(bridge);
    const home = vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      return snapshot.learner ? { ...snapshot, news: null, path: PATH } : snapshot;
    });
    const MALDIVES = { island: 1, name: "Maldives", talks: 9, lessons: 5, words: 220, minutes: 40 };
    const crossing = { ...MALDIVES, friend: { id: "dodo" as const, name: "Pip", kind: "Dodo", from: "Mauritius" } };
    const taru = {
      animal: "leopard" as const,
      name: "Taru",
      kind: "Sri Lankan leopard",
      from: "Sri Lanka",
      stage: "baby" as const,
      wears: {},
      story: [],
    };
    const animals = (["leopard", "dodo", "lemur", "polarbear", "tortoise", "devil"] as const).map((id, index) => ({
      id,
      name: ["Taru", "Pip", "Kiko", "Nuka", "Moss", "Tilly"][index],
      kind: id,
      from: ["Sri Lanka", "Mauritius", "Madagascar", "Greenland", "Galápagos", "Tasmania"][index],
      state: id === "leopard" ? ("with" as const) : id === "dodo" ? ("open" as const) : ("locked" as const),
    }));
    const PAGE = { shells: 40, animals, next_friend_in: null, pet: taru, slots: ["head", "face", "neck"], closet: [] };
    let fail: ((reason: Error) => void) | undefined;
    (bridge as EllaBridge).talkPet = vi.fn(() => new Promise<TalkPet>((_resolve, reject) => (fail = reject)));
    (bridge as EllaBridge).petPage = vi.fn(async () => PAGE);
    (bridge as EllaBridge).choosePet = vi.fn(async () => PAGE);
    try {
      await withCrossing(crossing, async () => {
        await onboard("Tara");
        fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
        await screen.findByText("End talk");
        await typeAnswers(3);
        fireEvent.click(screen.getByRole("button", { name: "End talk" }));
        expect(await screen.findByTestId("recap-friend-waiting")).toBeInTheDocument();
        fireEvent.click(screen.getByRole("button", { name: "Done" }));
        await screen.findByText("Namaste, Tara!");
        await act(async () => fail?.(new Error("Ella could not say what the talk earned.")));
        expect(await screen.findByText("Welcome to Mauritius! This is Pip. Taru will stay with you.")).toBeInTheDocument();
      });
    } finally {
      delete (bridge as EllaBridge).talkPet;
      delete (bridge as EllaBridge).petPage;
      delete (bridge as EllaBridge).choosePet;
      home.mockRestore();
    }
  });

  it("tells a learner who left the recap before their island was crossed, once, wherever they are", async () => {
    let answer: ((assessment: Assessment) => void) | undefined;
    const assess = vi.spyOn(bridge, "assessSession").mockImplementation(
      () => new Promise<Assessment>((resolve) => (answer = resolve)),
    );
    try {
      await withCrossing(SRI_LANKA, async (asked) => {
        await onboard("Tara");
        fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
        await screen.findByText("End talk");
        await typeAnswers(3);
        fireEvent.click(screen.getByRole("button", { name: "End talk" }));
        expect(await screen.findAllByRole("status", { name: "Ella is looking back over your talk…" })).not.toHaveLength(0);
        fireEvent.click(screen.getByRole("button", { name: "Done" }));
        await screen.findByText("Namaste, Tara!");
        expect(asked).not.toHaveBeenCalled();

        const sessionId = assess.mock.calls[0][0];
        act(() =>
          answer?.({
            session_id: sessionId,
            kind: "talk",
            standing: {
              level_number: 3,
              level_count: 6,
              level_name: "Finding My Voice",
              step: 1,
              step_count: 5,
              step_title: "Step 1",
              percent: 20,
              placed: true,
            },
            skills: [],
            scored: true,
          }),
        );
        const toast = await screen.findByTestId("island-crossed-toast");
        expect(asked).toHaveBeenCalledWith(sessionId);
        expect(toast).toHaveTextContent("Island crossed!");
        expect(toast).toHaveTextContent("Sri Lanka");
        // No map to open without a path.
        expect(within(toast).queryByRole("button", { name: "See the map" })).not.toBeInTheDocument();

        fireEvent.click(within(toast).getByRole("button", { name: "Dismiss" }));
        expect(screen.queryByTestId("island-crossed-toast")).not.toBeInTheDocument();
        expect(screen.getByText("Namaste, Tara!")).toBeInTheDocument();
      });
    } finally {
      assess.mockRestore();
    }
  });

  it("shows a step finished and an island crossed after the recap one over the other, each in its colours", async () => {
    let answer: ((assessment: Assessment) => void) | undefined;
    const assess = vi.spyOn(bridge, "assessSession").mockImplementation(
      () => new Promise<Assessment>((resolve) => (answer = resolve)),
    );
    try {
      await withCrossing(SRI_LANKA, async () => {
        await onboard("Tara");
        fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
        await screen.findByText("End talk");
        await typeAnswers(3);
        fireEvent.click(screen.getByRole("button", { name: "End talk" }));
        fireEvent.click(await screen.findByRole("button", { name: "Done" }));
        await screen.findByText("Namaste, Tara!");

        act(() =>
          answer?.({
            session_id: assess.mock.calls[0][0],
            kind: "talk",
            advanced: "step",
            standing: {
              level_number: 3,
              level_count: 6,
              level_name: "Finding My Voice",
              step: 2,
              step_count: 5,
              step_title: "Step 2",
              percent: 20,
              placed: true,
            },
            skills: [],
            scored: true,
          }),
        );
        const island = await screen.findByTestId("island-crossed-toast");
        const step = screen.getByText("Step complete!").closest(".moved-on-toast") as HTMLElement;
        // One stack holds the two, so neither lies over the other.
        expect(island.parentElement).toHaveClass("moved-on-toasts");
        expect(step.nextElementSibling).toBe(island);
        // The tick, title and edge take these: unset, the tick is white on white.
        for (const colour of ["--lv", "--lv-deep", "--lv-tint"]) {
          expect(island.style.getPropertyValue(colour)).not.toBe("");
        }

        fireEvent.click(within(step).getByRole("button", { name: "Dismiss" }));
        expect(screen.queryByText("Step complete!")).not.toBeInTheDocument();
        expect(screen.getByTestId("island-crossed-toast")).toHaveTextContent("Island crossed!");
      });
    } finally {
      assess.mockRestore();
    }
  });

  it("shows a crossing that comes while its recap is up on the recap's card, and in no toast", async () => {
    await withCrossing(SRI_LANKA, async (asked) => {
      await onboard("Tara");
      fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
      await screen.findByText("End talk");
      await typeAnswers(3);
      fireEvent.click(screen.getByRole("button", { name: "End talk" }));
      const card = await screen.findByTestId("island-crossed");
      expect(asked).toHaveBeenCalledTimes(1);
      expect(card).toHaveTextContent("Island crossed!");
      expect(screen.queryByTestId("island-crossed-toast")).not.toBeInTheDocument();

      // Seen on the card, it does not follow the learner home.
      fireEvent.click(screen.getByRole("button", { name: "Done" }));
      await screen.findByText("Namaste, Tara!");
      expect(screen.queryByTestId("island-crossed-toast")).not.toBeInTheDocument();
    });
  });

  it("tells a learner whose role play crossed an island in a toast, its recap's band having no room", async () => {
    // The preview keeps no goal for a chore: its recap is Bippo's as the
    // laptop's would be.
    const complete = bridge.completeSession.bind(bridge);
    const ended = vi.spyOn(bridge, "completeSession").mockImplementation(async (sessionId) => ({
      ...(await complete(sessionId)),
      chore: {
        chore_id: "market-cloth-price",
        character_id: "stall-owner",
        unit: "Rs",
        direction: "down",
        target: 400,
        figure: 380,
        agreed: true,
        met: true,
        times_met: 1,
        last_line: "Okay, okay. Rs 380, final!",
      },
    }));
    try {
      await withCrossing(SRI_LANKA, async (asked) => {
        await openTalkPartners("Aarav", "14");
        fireEvent.click(screen.getByRole("button", { name: /talk a stall price down/i }));
        await screen.findByText("End talk");
        await typeAnswers(3);
        fireEvent.click(screen.getByRole("button", { name: "End talk" }));
        const toast = await screen.findByTestId("island-crossed-toast");
        expect(asked).toHaveBeenCalledTimes(1);
        expect(document.querySelector(".recap-band--role")).toBeInTheDocument();
        expect(screen.queryByTestId("island-crossed")).not.toBeInTheDocument();
        expect(toast).toHaveTextContent("Island crossed!");

        fireEvent.click(within(toast).getByRole("button", { name: "Dismiss" }));
        expect(screen.queryByTestId("island-crossed-toast")).not.toBeInTheDocument();
      });
    } finally {
      ended.mockRestore();
    }
  });

  it("tells a learner whose placement chat crossed an island, which has no recap to say so", async () => {
    await withCrossing({ ...SRI_LANKA, island: 16, name: "Andaman", lap: 2 }, async (asked) => {
      await reachPlacement("Riya");
      fireEvent.click(screen.getByRole("button", { name: "Skip" }));
      await screen.findByText("Namaste, Riya!");
      fireEvent.click(screen.getByRole("button", { name: /my level: finding my voice/i }));
      fireEvent.click(await screen.findByRole("button", { name: "Not sure? Find my level" }));
      await typeAnswers(5);
      const toast = await screen.findByTestId("island-crossed-toast");
      expect(asked).toHaveBeenCalledTimes(1);
      expect(toast).toHaveTextContent("Lap complete!");
      expect(toast).toHaveTextContent("Andaman · Lap 2");
    });
  });

  it("goes Home when the map's path is gone on a re-read, rather than leaving the page blank", async () => {
    await saveLearner("Asha", 14);
    const PATH = {
      island: 0,
      islands: [{ name: "Sri Lanka", stops: 4 }],
      walked: 1,
      part: 1,
      ready: false,
      talks_left: 1,
      goals: [{ kind: "words", have: 4, need: 10 }],
      done: false,
    };
    let mapOn = true;
    const read = bridge.bootstrap.bind(bridge);
    // No story today, so Home looks again: each look reads the path anew.
    const home = vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      return snapshot.learner ? { ...snapshot, news: null, path: mapOn ? PATH : null } : snapshot;
    });
    const looks = NEWS_LOOKS_MS.splice(0, NEWS_LOOKS_MS.length, 300, 600, 900);
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      fireEvent.click(screen.getByRole("button", { name: "Island map" }));
      expect(screen.getByRole("heading", { name: "Sri Lanka" })).toBeInTheDocument();

      mapOn = false;
      expect(await screen.findByText("Namaste, Asha!", {}, { timeout: 3000 })).toBeInTheDocument();
      expect(document.querySelector('[data-screen="islands"]')).toBeNull();
    } finally {
      NEWS_LOOKS_MS.splice(0, NEWS_LOOKS_MS.length, ...looks);
      home.mockRestore();
    }
  });

  it("stands the learner's pet on their stop on the map, in their button's place", async () => {
    await saveLearner("Asha", 14);
    const PATH = {
      island: 0,
      islands: [{ name: "Sri Lanka", stops: 4 }],
      walked: 1,
      part: 1,
      ready: false,
      talks_left: 1,
      goals: [{ kind: "words", have: 4, need: 10 }],
      done: false,
    };
    const read = bridge.bootstrap.bind(bridge);
    const home = vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      if (!snapshot.learner) return snapshot;
      return { ...snapshot, news: null, path: PATH, pet: { animal: "dodo" as const, stage: "young" as const, wears: {} } };
    });
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      fireEvent.click(screen.getByRole("button", { name: "Island map" }));
      const friend = document.querySelector(".island-stop .island-go__friend");
      expect(friend).toHaveAttribute("data-animal", "dodo");
      expect(friend).toHaveAttribute("data-stage", "young");
      expect(document.querySelector(".island-stop .avatar-rising-in")).toBeNull();
    } finally {
      home.mockRestore();
    }
  });

  it("opens the day's chest from Home's island card once all three quests are done, and shows it open after", async () => {
    await saveLearner("Asha", 14);
    const PATH = {
      island: 0,
      islands: [{ name: "Sri Lanka", stops: 4 }],
      walked: 1,
      part: 1,
      ready: false,
      talks_left: 1,
      goals: [{ kind: "words", have: 4, need: 10 }],
      done: false,
    };
    const done = [
      { kind: "talks", need: 1, title: "Have a talk", have: 1, done: true },
      { kind: "xp", need: 20, title: "Earn 20 XP", have: 20, done: true },
      { kind: "lesson", need: 1, title: "Do a lesson", have: 1, done: true },
    ] as const;
    let opened = false;
    const read = bridge.bootstrap.bind(bridge);
    const home = vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      if (!snapshot.learner) return snapshot;
      return {
        ...snapshot,
        news: null,
        path: PATH,
        quests: {
          day: "2026-12-22",
          quests: [...done],
          chest: opened ? { state: "open" as const, shells: 14 } : { state: "ready" as const },
        },
      };
    });
    const open = vi.fn(async () => {
      opened = true;
      return { shells: 14, total: 14 };
    });
    (bridge as EllaBridge).openQuestChest = open;
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      fireEvent.click(screen.getByRole("button", { name: "Your chest is ready! All three done. Click to open it!" }));
      expect(open).toHaveBeenCalledWith("2026-12-22");
      expect(await screen.findByText("Chest opened!", {}, { timeout: 3000 })).toBeInTheDocument();
      fireEvent.click(screen.getByRole("button", { name: "Collect" }));
      expect(screen.queryByTestId("chest-celebration")).not.toBeInTheDocument();
      expect(screen.getByTestId("quests-badge")).toHaveClass("is-open");

      // Open, a tap shows the sheet, and never opens the chest again.
      fireEvent.click(screen.getByTestId("quests-badge"));
      expect(await screen.findByText("All three done. You got 14 shells.")).toBeInTheDocument();
      expect(open).toHaveBeenCalledTimes(1);
    } finally {
      delete (bridge as EllaBridge).openQuestChest;
      home.mockRestore();
    }
  });

  it("shows a placement picked up again from Home as one, and places nobody when it is ended early", async () => {
    await saveLearner("Isha", 13);
    const open = await bridge.startPlacement();
    await bridge.sendTextTurn(open.id, "I like cricket");

    render(<App />);
    await screen.findByText("Namaste, Isha!");
    fireEvent.click(screen.getByRole("button", { name: /continue talking/i }));
    await screen.findByText("Your level");
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));

    const level = await screen.findByRole("button", { name: /See all levels/ });
    expect(level).toHaveTextContent("Level 3");
    expect(level).not.toHaveTextContent("Your level");
    expect((await bridge.bootstrap()).standing?.placed).toBe(false);
  });

  it("catches up with a level read after the learner skipped the wait for it", async () => {
    const real = bridge.assessSession.bind(bridge);
    let release: (() => void) | undefined;
    const held = vi.spyOn(bridge, "assessSession").mockImplementation(
      (sessionId) => new Promise((resolve) => (release = () => resolve(real(sessionId)))),
    );
    try {
      await reachPlacement("Om");
      await typeAnswers(5);
      expect(await screen.findByText("Ella is finding your level…")).toBeInTheDocument();
      fireEvent.click(screen.getByRole("button", { name: "Skip" }));
      await screen.findByText("Namaste, Om!");
      fireEvent.click(screen.getByRole("button", { name: /my level: finding my voice/i }));
      expect(await screen.findByRole("button", { name: "Not sure? Find my level" })).toBeInTheDocument();

      // The reading lands: the app reads where Om stands again, and the map
      // stops offering a placement he has now had.
      await act(async () => release?.());
      await waitFor(() =>
        expect(screen.queryByRole("button", { name: "Not sure? Find my level" })).not.toBeInTheDocument(),
      );
    } finally {
      held.mockRestore();
    }
  });

  it("does not celebrate on the next sign-in for a talk assessed after a log out", async () => {
    let answer: ((assessment: Assessment) => void) | undefined;
    const assess = vi.spyOn(bridge, "assessSession").mockImplementation(
      () => new Promise<Assessment>((resolve) => (answer = resolve)),
    );
    try {
      await onboard("Zara");
      fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
      await screen.findByText("End talk");
      await typeAnswers(3);
      fireEvent.click(screen.getByRole("button", { name: "End talk" }));
      await screen.findAllByRole("status", { name: "Ella is looking back over your talk…" });
      fireEvent.click(screen.getByRole("button", { name: "Done" }));
      fireEvent.click(await screen.findByRole("button", { name: /view profile/i }));
      fireEvent.click(await screen.findByRole("button", { name: "Log out" }));
      fireEvent.click(await screen.findByRole("button", { name: /log in/i }));
      fireEvent.click(await screen.findByRole("button", { name: "Take me in" }));
      await typePin("Zara");
      await screen.findByText("Namaste, Zara!");

      act(() =>
        answer?.({
          session_id: assess.mock.calls[0][0],
          kind: "talk",
          standing: {
            level_number: 3,
            level_count: 6,
            level_name: "Finding My Voice",
            step: 2,
            step_count: 5,
            step_title: "Next step",
            percent: 25,
            placed: true,
          },
          advanced: "step",
          skills: [],
          scored: true,
        }),
      );
      await new Promise((resolve) => setTimeout(resolve, 50));
      expect(screen.queryByText("Step complete!")).not.toBeInTheDocument();
    } finally {
      assess.mockRestore();
    }
  });

  it("offers a learner who never had a placement the chat from the level map", async () => {
    await onboard("Dev");
    fireEvent.click(screen.getByRole("button", { name: /my level: finding my voice/i }));
    await screen.findByRole("heading", { name: "Levels and badges" });
    fireEvent.click(await screen.findByRole("button", { name: "Not sure? Find my level" }));

    // The chat takes the whole window, as a talk does.
    await screen.findByRole("button", { name: "Skip" });
    expect(document.querySelector("aside.sidebar")).not.toBeInTheDocument();
    expect(promptText()).toBe("So Dev, tell me about your day so far!");
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    expect(await screen.findByRole("heading", { name: "Levels and badges" })).toBeInTheDocument();

    fireEvent.click(await screen.findByRole("button", { name: "Not sure? Find my level" }));
    await typeAnswers(5);
    fireEvent.click(await screen.findByRole("button", { name: /let’s go/i }));
    await screen.findByText("Namaste, Dev!");
    fireEvent.click(screen.getByRole("button", { name: /my level: finding my voice/i }));
    await screen.findByRole("list", { name: "Levels" });
    // Placed now, so there is nothing more to find.
    expect(screen.queryByRole("button", { name: "Not sure? Find my level" })).not.toBeInTheDocument();
  });

  it("shows the learner's level on their profile", async () => {
    await onboard("Neha");
    fireEvent.click(screen.getByRole("button", { name: /view profile/i }));
    await screen.findByText("My profile");
    fireEvent.click(screen.getByRole("button", { name: /my level: finding my voice/i }));
    expect(await screen.findByRole("heading", { name: "Levels and badges" })).toBeInTheDocument();
  });
});

describe("Ella badges", () => {
  beforeEach(() => window.localStorage.clear());

  async function openProfile(name: string, age = "14") {
    await onboard(name, age);
    fireEvent.click(screen.getByRole("button", { name: /view profile/i }));
    await screen.findByText("My profile");
  }

  it("lists them on the profile, and opens one's sheet over the window", async () => {
    await openProfile("Aarav");
    // The sidebar lights the learner's own row while they are on it.
    expect(screen.getByRole("button", { name: /view profile/i })).toHaveAttribute("aria-current", "page");
    const card = screen.getByRole("region", { name: "Badges" });
    expect(card).toHaveTextContent("0 of 14");
    expect(card).toHaveTextContent("Finish a talk with Ella to earn your first badge.");

    // Nothing tried yet, so what comes next is where the catalogue starts.
    const next = within(card).getAllByRole("button").map((button) => button.textContent);
    expect(next.slice(1)).toEqual([
      "Hello, EllaElla · Placement talkNot tried",
      "First talkHome · Today’s talkNot tried",
      "BargainerBippo · Talk a stall price downNot tried",
    ]);
    // Opened from the keyboard, focus comes back to the badge when it closes.
    const opener = within(card).getByRole("button", { name: /Hello, Ella/ });
    opener.focus();
    fireEvent.click(opener);
    const sheet = screen.getByRole("dialog", { name: "Hello, Ella" });
    expect(sheet).toHaveTextContent("Not tried yet");
    expect(sheet).toHaveTextContent("Say hi to Ella in your placement talk.");
    expect(sheet).toHaveTextContent("WHERE TO EARN IT");
    expect(within(sheet).getByRole("button", { name: "Close" })).toHaveFocus();

    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(opener).toHaveFocus();
  });

  it("keeps Tab inside an open sheet", async () => {
    await openProfile("Aarav");
    fireEvent.click(within(screen.getByRole("region", { name: "Badges" })).getByRole("button", { name: /First talk/ }));
    const sheet = screen.getByRole("dialog", { name: "First talk" });
    const close = within(sheet).getByRole("button", { name: "Close" });
    const mic = within(sheet).getByRole("button", { name: "Start this talk" });
    expect(close).toHaveFocus();
    fireEvent.keyDown(window, { key: "Tab", shiftKey: true });
    expect(mic).toHaveFocus();
    fireEvent.keyDown(window, { key: "Tab" });
    expect(close).toHaveFocus();
  });

  it("brings a placement chat started from Hello, Ella's sheet back to the profile when it is skipped", async () => {
    await openProfile("Aarav");
    fireEvent.click(within(screen.getByRole("region", { name: "Badges" })).getByRole("button", { name: /Hello, Ella/ }));
    fireEvent.click(within(screen.getByRole("dialog", { name: "Hello, Ella" })).getByRole("button", { name: "Start this talk" }));
    fireEvent.click(await screen.findByRole("button", { name: "Skip" }));
    expect(await screen.findByText("My profile")).toBeInTheDocument();
  });

  it("earns First talk with a finished talk, dated the day it ended", async () => {
    await onboard("Aarav");
    fireEvent.click(screen.getByRole("button", { name: /start talking/i }));
    await screen.findByText("End talk");
    await typeAnswers(1);
    fireEvent.click(screen.getByRole("button", { name: "End talk" }));
    // The recap says so, once the figures with the talk in them arrive.
    expect(await screen.findByRole("region", { name: "Badge earned" })).toHaveTextContent("First talk");
    fireEvent.click(await screen.findByRole("button", { name: "Done" }));
    fireEvent.click(await screen.findByRole("button", { name: /view profile/i }));
    await screen.findByText("My profile");

    const card = screen.getByRole("region", { name: "Badges" });
    // A talk a day makes a day's streak, and three days make a badge.
    expect(card).toHaveTextContent("1 of 14");
    fireEvent.click(within(card).getByRole("button", { name: "First talk" }));
    const sheet = screen.getByRole("dialog", { name: "First talk" });
    expect(sheet).toHaveTextContent("Earned today");
    expect(sheet).toHaveTextContent("WHERE YOU EARNED IT");
    // An earned badge that is not a partner's has nothing more to start.
    expect(within(sheet).queryByRole("button", { name: "Start this talk" })).not.toBeInTheDocument();
    fireEvent.click(within(sheet).getByRole("button", { name: "Close" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("opens what earns a badge from its sheet: a partner's scenes, or a talk", async () => {
    await openProfile("Aarav");
    fireEvent.click(screen.getByRole("button", { name: "Where to earn more" }));
    const page = await screen.findByRole("region", { name: "Level 3: Finding My Voice" });
    fireEvent.click(within(page).getByRole("button", { name: /Bargainer/ }));
    const sheet = screen.getByRole("dialog", { name: "Bargainer" });
    expect(sheet).toHaveTextContent("Talk a stall price down · 5 min");
    fireEvent.click(within(sheet).getByRole("button", { name: "Talk to Bippo" }));
    expect(await screen.findByText("Your mentor")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /view profile/i }));
    await screen.findByText("My profile");
    fireEvent.click(within(screen.getByRole("region", { name: "Badges" })).getByRole("button", { name: /First talk/ }));
    fireEvent.click(within(screen.getByRole("dialog", { name: "First talk" })).getByRole("button", { name: "Start this talk" }));
    expect(await screen.findByText("End talk")).toBeInTheDocument();
  });

  it("files the rest under their levels and the anytime badges, and goes back to the profile", async () => {
    await openProfile("Meera", "12");
    fireEvent.click(screen.getByRole("button", { name: /my level: finding my voice/i }));
    await screen.findByRole("heading", { name: "Levels and badges" });
    expect(screen.getByRole("button", { name: /view profile/i })).toHaveAttribute("aria-current", "page");

    // Too young for Grumble's deposit, so its badge is not offered either.
    const page = screen.getByRole("region", { name: "Level 3: Finding My Voice" });
    // Their own level's badge says how far through it they are.
    expect(page).toHaveTextContent("0 of 2 earned");
    expect(page).not.toHaveTextContent("Deposit back");
    expect(within(page).getByRole("button", { name: /Level 3 complete/ })).toHaveTextContent("0%");

    fireEvent.click(screen.getByRole("button", { name: /Anytime badges/ }));
    const anytime = screen.getByRole("region", { name: "Anytime badges" });
    expect(anytime).toHaveTextContent("0 of 4 earned");
    expect(within(anytime).getAllByRole("button").map((button) => button.textContent)).toEqual([
      "3-day streakAny talk, every day0 / 3",
      "7-day streakAny talk, every day0 / 7",
      "30-day streakAny talk, every day0 / 30",
      "50 talksAny talk counts0 / 50",
    ]);

    fireEvent.click(screen.getByRole("button", { name: /Pre-Beginner/ }));
    const first = screen.getByRole("region", { name: "Level 1: Pre-Beginner" });
    expect(first).toHaveTextContent("Hello, Ella");
    expect(first).toHaveTextContent("First talk");
    // Under where they started, but with no placement: not earned yet.
    expect(within(first).getByRole("button", { name: /Level 1 complete/ })).toHaveTextContent("Not tried");
    fireEvent.click(screen.getByRole("button", { name: /Speaking Freely/ }));
    const fourth = screen.getByRole("region", { name: "Level 4: Speaking Freely" });
    expect(within(fourth).getByRole("button", { name: /Level 4 complete/ })).toHaveTextContent("Locked");

    fireEvent.click(screen.getByRole("button", { name: "Back to profile" }));
    expect(await screen.findByText("My profile")).toBeInTheDocument();
  });
});

describe("My words", () => {
  beforeEach(() => window.localStorage.clear());

  /** Profile with these words, as the backend sends them. */
  async function profileWith(words: AppSnapshot["words"]) {
    await saveLearner("Asha", 14);
    const read = bridge.bootstrap.bind(bridge);
    const spy = vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      return snapshot.learner ? { ...snapshot, words } : snapshot;
    });
    render(<App />);
    await screen.findByText("Namaste, Asha!");
    fireEvent.click(screen.getByRole("button", { name: /view profile/i }));
    await screen.findByText("My profile");
    return spy;
  }

  /** Ten words, "market" said in the most talks, as the backend ranks them. */
  const SAID = ["market", "train", "busy", "teacher", "river", "garden", "kitchen", "window", "pencil", "flower"].map(
    (word, at) => ({ word, talks: Math.max(1, 5 - at) }),
  );
  const WORDS = {
    talks: 6,
    unlocked: true,
    yours: 2,
    almost: 8,
    most_said: SAID,
    voice: { kind: "explainer" as const, active: "evenings" as const, word: "market", pace: "calm" as const },
  };

  it("says how many talks are still to go before the learner's words show, and opens nothing yet", async () => {
    const spy = await profileWith({ talks: 1, unlocked: false, yours: 0, almost: 0, most_said: [], voice: null });
    try {
      const card = screen.getByRole("region", { name: "My words" });
      expect(card).toHaveTextContent("Your words show up after 3 talks. 2 to go.");
      expect(within(card).queryByRole("button")).toBeNull();
      expect(screen.getByRole("button", { name: /view profile/i })).not.toHaveTextContent(/new/i);
    } finally {
      spy.mockRestore();
    }
  });

  it("shows how they speak and the three words they say most, new until opened", async () => {
    const spy = await profileWith(WORDS);
    try {
      const card = screen.getByRole("region", { name: "My words" });
      expect(card).toHaveTextContent("HOW I SPEAK");
      expect(card).toHaveTextContent("The Explainer");
      expect(card).toHaveTextContent("I SAY MOST");
      expect(card).toHaveTextContent("market");
      expect(card).toHaveTextContent("train · busy");
      expect(card).not.toHaveTextContent("teacher");
      expect(card).toHaveTextContent("2 yours · 8 almost");
      expect(within(card).getByRole("button", { name: "Open My words, new" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: /view profile/i })).toHaveTextContent("My words is new");
    } finally {
      spy.mockRestore();
    }
  });

  it("leaves out how they speak for a backend that does not send it", async () => {
    const spy = await profileWith({ ...WORDS, voice: undefined });
    try {
      const card = screen.getByRole("region", { name: "My words" });
      expect(card).not.toHaveTextContent("HOW I SPEAK");
      expect(card).toHaveTextContent("I SAY MOST");
    } finally {
      spy.mockRestore();
    }
  });

  it("opens My words: the words said most, ranked, then all of them, and how they speak", async () => {
    const spy = await profileWith(WORDS);
    try {
      fireEvent.click(screen.getByRole("button", { name: "Open My words, new" }));
      expect(await screen.findByRole("heading", { level: 1, name: "My words" })).toBeInTheDocument();

      const said = screen.getByRole("region", { name: "Words you say most" });
      expect(said).toHaveTextContent("From 6 talks");
      const rows = within(said).getAllByRole("listitem");
      expect(rows).toHaveLength(8);
      expect(rows[0]).toHaveAccessibleName("1. market, 5 talks");
      expect(rows[7]).toHaveAccessibleName("8. window, 1 talk");

      const all = within(said).getByRole("button", { name: "Show all" });
      expect(all).toHaveAttribute("aria-expanded", "false");
      fireEvent.click(all);
      expect(within(said).getAllByRole("listitem")).toHaveLength(10);
      fireEvent.click(within(said).getByRole("button", { name: "Show less" }));
      expect(within(said).getAllByRole("listitem")).toHaveLength(8);

      const voice = screen.getByRole("region", { name: "The Explainer" });
      expect(voice).toHaveTextContent("HOW YOU SPEAK");
      expect(voice).toHaveTextContent("You often say why.");
      expect(voice).toHaveTextContent("You talk most in the evenings");
      expect(voice).toHaveTextContent("You speak at a calm pace");

      // Seen: back on the profile, nothing says it is new any more, and
      // this laptop keeps that for this learner.
      fireEvent.click(screen.getByRole("button", { name: "Back to profile" }));
      const card = await screen.findByRole("region", { name: "My words" });
      expect(within(card).getByRole("button", { name: "Open My words" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: /view profile/i })).not.toHaveTextContent("My words is new");
      const learner = learnerKey(await bridge.bootstrap());
      expect(window.localStorage.getItem(wordsSeenKey(learner))).toBe("1");
    } finally {
      spy.mockRestore();
    }
  });

  it("says a learner with nothing said yet will see their words as they talk", async () => {
    const spy = await profileWith({ ...WORDS, most_said: [], voice: null });
    try {
      const card = screen.getByRole("region", { name: "My words" });
      expect(card).toHaveTextContent("Your words show up here as you talk.");
      expect(screen.getByRole("button", { name: /view profile/i })).not.toHaveTextContent("My words is new");
      fireEvent.click(within(card).getByRole("button", { name: "Open My words" }));
      expect(await screen.findByText("Your words show up here as you talk.")).toBeInTheDocument();
      expect(screen.queryByRole("region", { name: "Words you say most" })).toBeNull();
    } finally {
      spy.mockRestore();
    }
  });
});

describe("XP", () => {
  beforeEach(() => window.localStorage.clear());

  it("shows the learner's XP beside the streak and how it is earned", async () => {
    await saveLearner("Asha", 14);
    const read = bridge.bootstrap.bind(bridge);
    const earned = vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      return snapshot.learner
        ? { ...snapshot, progress: { ...snapshot.progress, xp: { total: 42, today: 3, ms_per_xp: 10_000 } } }
        : snapshot;
    });
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      const pill = screen.getByRole("button", { name: /42 XP/ });
      fireEvent.click(pill);

      const sheet = await screen.findByRole("dialog", { name: "Your XP" });
      expect(within(sheet).getByText("+3 today")).toBeInTheDocument();
      expect(within(sheet).getByText(/every 10 seconds you speak/)).toBeInTheDocument();
      expect(within(sheet).getByText("Typed answers don’t count")).toBeInTheDocument();

      fireEvent.keyDown(window, { key: "Escape" });
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    } finally {
      earned.mockRestore();
    }
  });

  it("says nothing of today when nothing was earned today", async () => {
    await saveLearner("Asha", 14);
    render(<App />);
    await screen.findByText("Namaste, Asha!");
    fireEvent.click(screen.getByRole("button", { name: /0 XP/ }));
    const sheet = await screen.findByRole("dialog", { name: "Your XP" });
    expect(within(sheet).queryByText(/today$/)).not.toBeInTheDocument();
    fireEvent.click(within(sheet).getByRole("button", { name: "Got it" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });
});

describe("Ella's lessons", () => {
  beforeEach(() => window.localStorage.clear());

  /** Home with Ella's lesson ready on today's talk, as the backend sends it
   * once a skill is stuck or two talks have counted. */
  function withLesson(overdue: boolean) {
    const read = bridge.bootstrap.bind(bridge);
    return vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      return snapshot.learner
        ? {
            ...snapshot,
            lesson: {
              title: "Past time words",
              detail: "You did well with saying hello in your last talks. Let's build on it with something new.",
              topic: snapshot.topics[0],
              overdue,
            },
          }
        : snapshot;
    });
  }

  it("makes Today's talk her lesson once she has one ready", async () => {
    await saveLearner("Asha", 14);
    const ready = withLesson(false);
    const lesson = vi.spyOn(bridge, "startLesson");
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      const today = document.querySelector(".today__card") as HTMLElement;
      expect(today).toHaveClass("today__card--lesson");
      expect(within(today).getByText("Today’s lesson")).toBeInTheDocument();
      expect(within(today).getByRole("heading", { name: "Past time words" })).toBeInTheDocument();
      expect(within(today).getByText(/You did well with saying hello/)).toBeInTheDocument();

      fireEvent.click(within(today).getByRole("button", { name: /start the lesson/i }));
      await screen.findByText("End talk");
      expect(lesson).toHaveBeenCalledTimes(1);
    } finally {
      ready.mockRestore();
      lesson.mockRestore();
    }
  });

  it("opens Quick practice first while its step is still to do, and the lesson from its end", async () => {
    await saveLearner("Asha", 14);
    const step = {
      kind: "written" as const,
      title: "Pick the word",
      skill: "A1:U1-VOC-01",
      ask: "Tap the word that fits.",
      questions: [{ text: "Grass is ___.", options: ["blue", "green", "pink"], answer: 1, why: "Grass is green." }],
    };
    const read = bridge.bootstrap.bind(bridge);
    let done = false;
    const ready = vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      return snapshot.learner
        ? {
            ...snapshot,
            lesson: {
              title: "Colours and numbers",
              detail: "Two talks have been had.",
              topic: snapshot.topics[0],
              overdue: false,
              ...(done ? {} : { step }),
            },
          }
        : snapshot;
    });
    bridge.keepLessonStep = vi.fn(async () => {
      done = true;
      return { done: true };
    });
    const lesson = vi.spyOn(bridge, "startLesson");
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      const today = document.querySelector(".today__card") as HTMLElement;
      // Home offers the step, as Mobile's does: on the lesson's topic, its
      // button bare of the mic, as nothing in it is said.
      expect(within(today).getByText("Quick practice")).toBeInTheDocument();
      expect(within(today).getByRole("heading", { name: (await read()).topics[0].label })).toBeInTheDocument();
      const start = within(today).getByRole("button", { name: "Start quick practice" });
      expect(start.querySelector("svg")).toBeNull();
      fireEvent.click(start);
      // The step, on a screen of its own: no lesson yet.
      expect(await screen.findByText("Pick the word")).toBeInTheDocument();
      expect(document.querySelector("[data-screen='step']")).not.toBeNull();
      expect(lesson).not.toHaveBeenCalled();

      fireEvent.click(screen.getByRole("button", { name: "green" }));
      fireEvent.click(screen.getByRole("button", { name: "Next" }));
      fireEvent.click(await screen.findByRole("button", { name: "Start the lesson" }));
      await screen.findByText("End talk");
      expect(bridge.keepLessonStep).toHaveBeenCalledWith("A1:U1-VOC-01", "1");
      expect(lesson).toHaveBeenCalledTimes(1);
    } finally {
      ready.mockRestore();
      lesson.mockRestore();
      delete bridge.keepLessonStep;
    }
  });

  /** A one-question written step on `skill`, its right answer "green". */
  function oneQuestionStep(skill: string, title: string) {
    return {
      kind: "written" as const,
      title,
      skill,
      ask: "Tap the word that fits.",
      questions: [{ text: "Grass is ___.", options: ["blue", "green", "pink"], answer: 1, why: "Grass is green." }],
    };
  }

  /** Home with Ella's lesson ready, read from `lesson()` each time Home is
   * read, and Quick practice kept as done. */
  function lessonReadAs(lesson: () => Record<string, unknown> | null, recheck: () => boolean = () => false) {
    const read = bridge.bootstrap.bind(bridge);
    bridge.keepLessonStep = vi.fn(async () => ({ done: true }));
    return vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      if (!snapshot.learner) return snapshot;
      const ready = lesson();
      return {
        ...snapshot,
        placement_recheck_due: recheck(),
        lesson: ready && { title: "Colours and numbers", detail: "Two talks have been had.", topic: snapshot.topics[0], overdue: false, ...ready },
      } as typeof snapshot;
    });
  }

  /** Answers the one-question step on screen and reaches its end. */
  async function answerTheStep(title: string) {
    expect(await screen.findByText(title)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "green" }));
    fireEvent.click(screen.getByRole("button", { name: "Next" }));
    await screen.findByRole("button", { name: "Start the lesson" });
  }

  it("starts one lesson from Quick practice's end, however often Enter is pressed", async () => {
    await saveLearner("Asha", 14);
    let kept = false;
    const ready = lessonReadAs(() => (kept ? {} : { step: oneQuestionStep("A1:U1-VOC-01", "Pick the word") }));
    bridge.keepLessonStep = vi.fn(async () => {
      kept = true;
      return { done: true };
    });
    const real = bridge.startLesson.bind(bridge);
    let open: () => void = () => {};
    const lesson = vi.spyOn(bridge, "startLesson").mockImplementation(
      () => new Promise((resolve) => (open = () => void real().then(resolve))),
    );
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      fireEvent.click(within(document.querySelector(".today__card") as HTMLElement).getByRole("button", { name: "Start quick practice" }));
      await answerTheStep("Pick the word");
      (document.activeElement as HTMLElement | null)?.blur();
      // Enter, and again while Ella's opening line is still being written.
      fireEvent.keyDown(window, { key: "Enter" });
      await waitFor(() => expect(lesson).toHaveBeenCalledTimes(1));
      fireEvent.keyDown(window, { key: "Enter" });
      fireEvent.click(screen.getByRole("button", { name: "Start the lesson" }));
      await act(async () => {});
      open();
      await screen.findByText("End talk");
      expect(lesson).toHaveBeenCalledTimes(1);
    } finally {
      ready.mockRestore();
      lesson.mockRestore();
      delete bridge.keepLessonStep;
    }
  });

  it("starts the lesson from Quick practice's end as every lesson starts: another skill's step first", async () => {
    await saveLearner("Asha", 14);
    // While the learner works through one skill's step, the lesson moves to
    // another skill, whose step is still to do.
    let moved = false;
    const ready = lessonReadAs(() => ({ step: moved ? oneQuestionStep("A1:U1-GRA-01", "Fill in the blanks") : oneQuestionStep("A1:U1-VOC-01", "Pick the word") }));
    const lesson = vi.spyOn(bridge, "startLesson");
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      fireEvent.click(within(document.querySelector(".today__card") as HTMLElement).getByRole("button", { name: "Start quick practice" }));
      await answerTheStep("Pick the word");
      moved = true;
      fireEvent.click(screen.getByRole("button", { name: "Start the lesson" }));
      // The new skill's step, not its lesson without it.
      expect(await screen.findByText("Fill in the blanks")).toBeInTheDocument();
      expect(lesson).not.toHaveBeenCalled();
    } finally {
      ready.mockRestore();
      lesson.mockRestore();
      delete bridge.keepLessonStep;
    }
  });

  it("opens the level check from Quick practice's end should it have fallen due meanwhile", async () => {
    await saveLearner("Asha", 14);
    let owed = false;
    const ready = lessonReadAs(
      () => (owed ? {} : { step: oneQuestionStep("A1:U1-VOC-01", "Pick the word") }),
      () => owed,
    );
    const lesson = vi.spyOn(bridge, "startLesson");
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      fireEvent.click(within(document.querySelector(".today__card") as HTMLElement).getByRole("button", { name: "Start quick practice" }));
      await answerTheStep("Pick the word");
      owed = true;
      fireEvent.click(screen.getByRole("button", { name: "Start the lesson" }));
      expect(await screen.findByTestId("level-check-intro")).toBeInTheDocument();
      expect(lesson).not.toHaveBeenCalled();
    } finally {
      ready.mockRestore();
      lesson.mockRestore();
      delete bridge.keepLessonStep;
    }
  });

  it("counts down the talks to her next lesson on Home and the mentor card", async () => {
    await saveLearner("Asha", 14);
    const read = bridge.bootstrap.bind(bridge);
    const counting = vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      return snapshot.learner ? { ...snapshot, lesson: null, talks_to_lesson: 1 } : snapshot;
    });
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      const today = document.querySelector(".today__card") as HTMLElement;
      expect(within(today).getByText("1 more talk to your lesson with Ella")).toBeInTheDocument();
      expect(today).not.toHaveClass("today__card--lesson");

      fireEvent.click(screen.getByRole("button", { name: "Talk partners" }));
      const card = (await screen.findByText("Your mentor")).closest(".mentor") as HTMLElement;
      expect(within(card).getByText(/Your next lesson comes after 1 more talk\./)).toBeInTheDocument();
    } finally {
      counting.mockRestore();
    }
  });

  it("says no countdown once her lesson is ready", async () => {
    await saveLearner("Asha", 14);
    const ready = withLesson(false);
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      expect(screen.queryByText(/to your lesson with Ella/)).not.toBeInTheDocument();
    } finally {
      ready.mockRestore();
    }
  });

  it("keeps the mentor card's nothing-to-fix line until she has one", async () => {
    await openTalkPartners("Aarav", "14");
    expect(screen.getByText(/Nothing to fix yet/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /start the lesson/i })).not.toBeInTheDocument();
  });

  it("offers it on the mentor card", async () => {
    await saveLearner("Asha", 14);
    const ready = withLesson(false);
    const lesson = vi.spyOn(bridge, "startLesson");
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      fireEvent.click(screen.getByRole("button", { name: "Talk partners" }));
      const card = (await screen.findByText("Your mentor")).closest(".mentor") as HTMLElement;
      expect(within(card).getByText("Past time words.")).toBeInTheDocument();
      expect(within(card).queryByText(/Nothing to fix yet/)).not.toBeInTheDocument();
      fireEvent.click(within(card).getByRole("button", { name: /start the lesson/i }));
      await screen.findByText("End talk");
      expect(lesson).toHaveBeenCalledTimes(1);
    } finally {
      ready.mockRestore();
      lesson.mockRestore();
    }
  });

  it("asks for a chat first before any other talk once her lesson was gone past", async () => {
    await saveLearner("Asha", 14);
    const ready = withLesson(true);
    const lesson = vi.spyOn(bridge, "startLesson");
    const talk = vi.spyOn(bridge, "startSession");
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      const picked = document.querySelector(".topics .topic") as HTMLElement;
      const title = picked.querySelector(".topic__title")?.textContent ?? "";

      // Closed: neither talk.
      fireEvent.click(picked);
      const sheet = await screen.findByRole("dialog", { name: "Let’s have a chat first" });
      expect(sheet).toHaveTextContent("I have a short lesson ready for you on past time words.");
      fireEvent.keyDown(window, { key: "Escape" });
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
      expect(talk).not.toHaveBeenCalled();

      // Carried on with: the talk they picked.
      fireEvent.click(picked);
      fireEvent.click(await screen.findByRole("button", { name: `Continue with ${title}` }));
      await screen.findByText("End talk");
      expect(talk).toHaveBeenCalledTimes(1);
      expect(lesson).not.toHaveBeenCalled();
    } finally {
      ready.mockRestore();
      lesson.mockRestore();
      talk.mockRestore();
    }
  });

  it("opens the lesson instead when the learner talks to Ella first", async () => {
    await saveLearner("Aarav", 14);
    const ready = withLesson(true);
    const lesson = vi.spyOn(bridge, "startLesson");
    const chore = vi.spyOn(bridge, "startChore");
    try {
      render(<App />);
      await screen.findByText("Namaste, Aarav!");
      fireEvent.click(screen.getByRole("button", { name: "Talk partners" }));
      fireEvent.click(await screen.findByRole("button", { name: /talk a stall price down/i }));
      const sheet = await screen.findByRole("dialog", { name: "Let’s have a chat first" });
      expect(within(sheet).getByRole("button", { name: "Continue with Bippo" })).toBeInTheDocument();
      fireEvent.click(within(sheet).getByRole("button", { name: "Talk with Ella" }));
      await screen.findByText("End talk");
      expect(lesson).toHaveBeenCalledTimes(1);
      expect(chore).not.toHaveBeenCalled();
    } finally {
      ready.mockRestore();
      lesson.mockRestore();
      chore.mockRestore();
    }
  });
});

describe("Word of the day", () => {
  beforeEach(() => window.localStorage.clear());

  const BRAVE = {
    text: "brave",
    meaning: "Brave means you do something hard or scary, even when you feel afraid.",
    forms: ["brave", "braves", "bravely", "bravery"],
  };

  /** Home as the backend draws it while today's word waits to be played, with
   * Ella's lesson gone past when `overdue`. */
  function withWord(overdue = false) {
    const read = bridge.bootstrap.bind(bridge);
    return vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      if (!snapshot.learner) return snapshot;
      return {
        ...snapshot,
        word: BRAVE,
        lesson: overdue
          ? { title: "Past time words", detail: "Let's practise it together.", topic: snapshot.topics[0], overdue }
          : null,
      };
    });
  }

  /** The talk the backend opens on it. */
  function wordTalk() {
    return vi.spyOn(bridge, "startWord").mockImplementation(async () => ({
      id: "word-1",
      topic_id: "word-of-the-day",
      topic_label: "Word of the day",
      status: "active",
      started_at: new Date().toISOString(),
      messages: [
        {
          id: "opening",
          speaker: "ella",
          content: "Hi Asha! Today's word is brave. Do you know what it means?",
          turn: 0,
          created_at: new Date().toISOString(),
        },
      ],
      word: BRAVE,
    }));
  }

  it("waits under Today's talk with the word, and opens its talk with the word on its card", async () => {
    await saveLearner("Asha", 14);
    const home = withWord();
    const start = wordTalk();
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      const card = screen.getByRole("button", { name: "Word builder: brave, 2 min" });
      expect(card).toHaveTextContent("brave");
      expect(screen.queryByText(/Brave means/)).not.toBeInTheDocument();
      expect(document.querySelector(".today")?.nextElementSibling).toContainElement(card);

      fireEvent.click(card);
      await screen.findByText("End talk");
      expect(start).toHaveBeenCalledTimes(1);
      expect(screen.getByText("Word of the day")).toBeInTheDocument();
      const onCard = screen.getByRole("region", { name: "Today’s word: brave" });
      expect(within(onCard).getByRole("button", { name: "Hear “brave”" })).toBeInTheDocument();
      expect(screen.queryByText(/Brave means/)).not.toBeInTheDocument();
      // Her line keeps the word bold.
      const bold = [...document.querySelectorAll(".talk-word.is-todays-word")].map((word) => word.textContent);
      expect(bold).toEqual(["brave."]);
    } finally {
      home.mockRestore();
      start.mockRestore();
    }
  });

  it("says on Home what it revises and how far the level is, and the talk's card follows the words revised", async () => {
    await saveLearner("Asha", 14);
    const today = [
      { text: "brave", new: true, state: "now" as const },
      { text: "busy", new: false, state: "next" as const },
      { text: "happy", new: false, state: "next" as const },
    ];
    const read = bridge.bootstrap.bind(bridge);
    const home = vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      if (!snapshot.learner) return snapshot;
      return {
        ...snapshot,
        word: { ...BRAVE, today },
        word_builder: {
          level_name: "Finding My Voice",
          learned: 12,
          learning: 8,
          to_go: 80,
          of: 100,
          learned_words: ["calm"],
        },
      };
    });
    const start = vi.spyOn(bridge, "startWord").mockImplementation(async () => ({
      id: "word-1",
      topic_id: "word-of-the-day",
      topic_label: "Word builder",
      status: "active",
      started_at: new Date().toISOString(),
      messages: [
        {
          id: "opening",
          speaker: "ella",
          content: "Now, two words from before. Do you remember busy? What does it mean?",
          turn: 0,
          created_at: new Date().toISOString(),
        },
      ],
      word: {
        text: "busy",
        meaning: "Busy means you have a lot of work and no free time.",
        forms: ["busy", "busier"],
        revising: { at: 1, of: 2, had: "2026-12-01" },
        today: [
          { text: "brave", new: true, state: "done" as const },
          { text: "busy", new: false, state: "now" as const },
          { text: "happy", new: false, state: "next" as const },
        ],
      },
    }));
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      const card = screen.getByRole("button", {
        name: "Word builder: brave, 2 min. Revise: busy, happy. 12 learned · 80 to go",
      });
      expect(card).toHaveTextContent("Revise: busy, happy");

      fireEvent.click(card);
      await screen.findByText("End talk");
      const onCard = screen.getByRole("region", { name: "Revise · 1 of 2: busy" });
      expect(within(onCard).getByRole("button", { name: "Hear “busy”" })).toBeInTheDocument();
      const row = screen.getByRole("list", { name: "Today’s words" });
      expect(within(row).getAllByRole("listitem").map((item) => item.getAttribute("aria-label"))).toEqual([
        "brave: done",
        "busy: now",
        "happy: next",
      ]);
    } finally {
      home.mockRestore();
      start.mockRestore();
    }
  });

  it("opens straight away even when Ella's lesson was gone past: it is practice of another kind", async () => {
    await saveLearner("Asha", 14);
    const home = withWord(true);
    const start = wordTalk();
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      fireEvent.click(screen.getByRole("button", { name: "Word builder: brave, 2 min" }));
      await screen.findByText("End talk");
      expect(start).toHaveBeenCalledTimes(1);
      expect(screen.queryByText(/chat first/i)).not.toBeInTheDocument();
    } finally {
      home.mockRestore();
      start.mockRestore();
    }
  });

  it("leaves Home once today's word has been played", async () => {
    await saveLearner("Asha", 14);
    render(<App />);
    await screen.findByText("Namaste, Asha!");
    expect(screen.queryByRole("button", { name: /today’s word/i })).not.toBeInTheDocument();
  });
});

describe("News talk", () => {
  beforeEach(() => window.localStorage.clear());

  const METRO = {
    headline: "Pune opens a new metro line",
    category: "India news",
    fresh: true,
    headline_help: {
      simple: "Pune starts a new train line in the city.",
      words: [{ word: "metro line", meaning: "a fast city train and its route" }],
      hindi: "पुणे में नई मेट्रो लाइन शुरू हुई",
    },
  };

  /** Home as the backend draws it once the proxy has told the day's story. */
  function withNews(news: typeof METRO | null = METRO) {
    const read = bridge.bootstrap.bind(bridge);
    return vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      if (!snapshot.learner) return snapshot;
      return { ...snapshot, news };
    });
  }

  /** The talk the backend opens on it. */
  function newsTalk(news: typeof METRO = METRO) {
    return vi.spyOn(bridge, "startNews").mockImplementation(async () => ({
      id: "news-1",
      topic_id: "news-talk",
      topic_label: "News talk",
      status: "active",
      started_at: new Date().toISOString(),
      messages: [
        {
          id: "opening",
          speaker: "ella",
          content: "Pune opened a new metro line this week. Where does the metro go?",
          turn: 0,
          created_at: new Date().toISOString(),
        },
      ],
      news,
    }));
  }

  it("comes with Home's re-read as Ella is ready, when the first read had no story yet", async () => {
    await saveLearner("Asha", 14);
    // The first read is before the engine, which knows the day's news.
    let reads = 0;
    const read = bridge.bootstrap.bind(bridge);
    const home = vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      reads += 1;
      return snapshot.learner ? { ...snapshot, news: reads > 1 ? METRO : null } : snapshot;
    });
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      expect(
        await screen.findByRole("button", { name: "India news, 4 min: Pune opens a new metro line" }),
      ).toBeInTheDocument();
    } finally {
      home.mockRestore();
    }
  });

  it("looks again a few times for a story that comes after Ella is ready", async () => {
    await saveLearner("Asha", 14);
    let reads = 0;
    const read = bridge.bootstrap.bind(bridge);
    const home = vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      reads += 1;
      // The proxy is still making the day's story for the first few looks.
      return snapshot.learner ? { ...snapshot, news: reads > 3 ? METRO : null } : snapshot;
    });
    // Its looks, in milliseconds rather than seconds.
    const looks = NEWS_LOOKS_MS.splice(0, NEWS_LOOKS_MS.length, 50, 100, 150);
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      expect(screen.queryByRole("button", { name: /Pune opens a new metro line/ })).not.toBeInTheDocument();
      expect(
        await screen.findByRole("button", { name: "India news, 4 min: Pune opens a new metro line" }),
      ).toBeInTheDocument();
      expect(reads).toBeGreaterThan(3);
    } finally {
      NEWS_LOOKS_MS.splice(0, NEWS_LOOKS_MS.length, ...looks);
      home.mockRestore();
    }
  });

  it("leaves Home's card once the day moves on, as on a laptop closed overnight with Ella open", async () => {
    await saveLearner("Asha", 14);
    // On the new day the backend holds yesterday's story back until the day's comes.
    let newDay = false;
    const read = bridge.bootstrap.bind(bridge);
    const home = vi.spyOn(bridge, "bootstrap").mockImplementation(async () => {
      const snapshot = await read();
      return snapshot.learner ? { ...snapshot, news: newDay ? null : METRO } : snapshot;
    });
    const finish = vi.spyOn(bridge, "finishOwnTalksLeftOpen");
    try {
      render(<App />);
      await screen.findByRole("button", { name: "India news, 4 min: Pune opens a new metro line" });
      const closings = finish.mock.calls.length;
      // The window is seen again the next morning.
      newDay = true;
      vi.setSystemTime(new Date(Date.now() + 24 * 60 * 60_000));
      fireEvent.focus(window);
      await waitFor(() =>
        expect(screen.queryByRole("button", { name: /Pune opens a new metro line/ })).not.toBeInTheDocument(),
      );
      // Talks left open on the day gone by are closed too.
      expect(finish.mock.calls.length).toBeGreaterThan(closings);
    } finally {
      home.mockRestore();
      finish.mockRestore();
    }
  });

  it("reads Home again when the card's talk cannot open, as for a story held back", async () => {
    await saveLearner("Asha", 14);
    const home = withNews();
    const start = vi
      .spyOn(bridge, "startNews")
      .mockRejectedValue(new Error("Today's news isn't here yet. Check your internet and try again soon."));
    try {
      render(<App />);
      const card = await screen.findByRole("button", { name: "India news, 4 min: Pune opens a new metro line" });
      const reads = home.mock.calls.length;
      fireEvent.click(card);
      await waitFor(() => expect(home.mock.calls.length).toBeGreaterThan(reads));
      expect(start).toHaveBeenCalledTimes(1);
      expect(screen.queryByText("End talk")).not.toBeInTheDocument();
    } finally {
      home.mockRestore();
      start.mockRestore();
    }
  });

  it("waits under Today's talk with what the news is about and its headline, and opens its talk", async () => {
    await saveLearner("Asha", 14);
    const home = withNews();
    const start = newsTalk();
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      const card = screen.getByRole("button", { name: "India news, 4 min: Pune opens a new metro line" });
      expect(card).toHaveTextContent("India news · 4 min");
      expect(document.querySelector(".today")?.nextElementSibling).toContainElement(card);

      fireEvent.click(card);
      await screen.findByText("End talk");
      expect(start).toHaveBeenCalledTimes(1);
      const onCard = screen.getByRole("region", { name: "In the news today: Pune opens a new metro line" });

      // Meaning: the headline said simply and its hard words; Translate, its Hindi.
      fireEvent.click(within(onCard).getByRole("button", { name: "Meaning" }));
      const sheet = await screen.findByRole("dialog");
      expect(sheet).toHaveTextContent("Pune starts a new train line in the city.");
      expect(within(sheet).getByText("metro line")).toBeInTheDocument();
      expect(within(sheet).getByText("a fast city train and its route")).toBeInTheDocument();
      expect(within(sheet).queryByText(METRO.headline_help.hindi)).not.toBeInTheDocument();
      fireEvent.click(within(sheet).getByRole("button", { name: "Translate" }));
      expect(within(sheet).getByText(METRO.headline_help.hindi)).toBeInTheDocument();
      fireEvent.click(within(sheet).getByRole("button", { name: "Close" }));
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    } finally {
      home.mockRestore();
      start.mockRestore();
    }
  });

  it("names a story from another day plainly, and has no Meaning without help", async () => {
    await saveLearner("Asha", 14);
    const older = { ...METRO, fresh: false, headline_help: null };
    const home = withNews(older as unknown as typeof METRO);
    const start = newsTalk(older as unknown as typeof METRO);
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      fireEvent.click(screen.getByRole("button", { name: /India news, 4 min/ }));
      await screen.findByText("End talk");
      const onCard = screen.getByRole("region", { name: "In the news: Pune opens a new metro line" });
      expect(within(onCard).queryByRole("button", { name: "Meaning" })).not.toBeInTheDocument();
    } finally {
      home.mockRestore();
      start.mockRestore();
    }
  });

  it("is not on Home without a story", async () => {
    await saveLearner("Asha", 14);
    const home = withNews(null);
    try {
      render(<App />);
      await screen.findByText("Namaste, Asha!");
      expect(screen.queryByRole("button", { name: /news, 4 min/i })).not.toBeInTheDocument();
    } finally {
      home.mockRestore();
    }
  });
});
