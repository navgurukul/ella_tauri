import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { bridge } from "../lib/bridge";
import type { LessonStep } from "../types";
import { LessonStepScreen, STEP_AGAIN, STEP_INTRO, STEP_OUTRO, spokenOf } from "./LessonStep";

/** A step of three questions, the right answer shown in another place each. */
const STEP: LessonStep = {
  kind: "written",
  title: "Fill in the blanks",
  skill: "A1:U1-GRA-01",
  ask: "Tap what fits in the blank.",
  questions: [
    { text: "I ___ a student.", options: ["is", "am", "are"], answer: 1, why: "With I, we say am." },
    { text: "She ___ my sister.", options: ["is", "am", "be"], answer: 0, why: "With she, we say is." },
    { text: "They ___ at home.", options: ["is", "am", "are"], answer: 2, why: "With they, we say are." },
  ],
};

const said = () => screen.getByRole("status").textContent;
const chip = () => document.querySelector(".talk-head__tag")?.textContent;
const answer = (text: string) => screen.getByRole("button", { name: text });

let keep: ReturnType<typeof vi.fn>;
let speak: ReturnType<typeof vi.fn>;

beforeEach(() => {
  keep = vi.fn().mockResolvedValue({ done: true });
  speak = vi.fn().mockResolvedValue({ audio: null, speech_words: [], streamed_segments: 0 });
  bridge.keepLessonStep = keep;
  bridge.speakLessonStep = speak;
});

afterEach(() => {
  delete bridge.keepLessonStep;
  delete bridge.speakLessonStep;
});

function open() {
  const props = { onLesson: vi.fn(), onLeave: vi.fn(), onKept: vi.fn() };
  render(<LessonStepScreen step={STEP} {...props} />);
  return props;
}

describe("Quick practice", () => {
  it("asks each question in turn, says why, and reads a right answer out", async () => {
    open();
    expect(screen.getByText("Fill in the blanks")).toBeInTheDocument();
    expect(chip()).toBe("1 of 3");
    expect(said()).toBe(`${STEP_INTRO} ${STEP.ask}`);
    expect(screen.getByLabelText("blank")).toBeInTheDocument();

    fireEvent.click(answer("am"));
    expect(said()).toBe("Yes! With I, we say am.");
    expect(document.querySelector(".step-filled")?.textContent).toBe("am");
    expect(document.querySelector(".step-card__tick")).not.toBeNull();
    // Said by its place, never by the window's text.
    expect(speak).toHaveBeenCalledWith(STEP.skill, 0);

    fireEvent.click(screen.getByRole("button", { name: "Next" }));
    expect(chip()).toBe("2 of 3");
    expect(said()).toBe(STEP.ask);
  });

  it("brings a missed question back after the others until it is right, and keeps the first picks", async () => {
    const { onKept } = open();
    fireEvent.click(answer("am"));
    fireEvent.click(screen.getByRole("button", { name: "Next" }));
    // Missed: the right one shows, and what was tapped. Nothing is read out.
    fireEvent.click(answer("am"));
    expect(said()).toBe("Not yet. With she, we say is.");
    expect(screen.getByText(/You tapped: am/)).toBeInTheDocument();
    expect(document.querySelector(".step-filled")?.textContent).toBe("is");
    expect(speak).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole("button", { name: "Next" }));
    fireEvent.click(answer("are"));
    fireEvent.click(screen.getByRole("button", { name: "Next" }));

    // Again: the missed one, until it is right.
    expect(chip()).toBe("Again");
    expect(said()).toBe(`${STEP_AGAIN} ${STEP.ask}`);
    expect(screen.getByText(/my sister/)).toBeInTheDocument();
    fireEvent.click(answer("be"));
    fireEvent.click(screen.getByRole("button", { name: "Next" }));
    expect(chip()).toBe("Again");
    fireEvent.click(answer("is"));
    expect(keep).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Next" }));

    // Kept with what was picked first for each, by its place as shown.
    await waitFor(() => expect(said()).toBe(STEP_OUTRO));
    expect(keep).toHaveBeenCalledWith(STEP.skill, "112");
    expect(onKept).toHaveBeenCalledTimes(1);
    expect(chip()).toBe("Done");
    expect(document.querySelector(".step-end__count")?.textContent).toBe("2 of 3");
    expect(screen.getByText("Look again")).toBeInTheDocument();
    expect(document.querySelectorAll(".step-end__solved")).toHaveLength(1);
    expect(document.querySelector(".step-end__solved")?.textContent).toBe("She is my sister.");
  });

  it("says why a step could not be kept, and tries again", async () => {
    keep.mockRejectedValueOnce(new Error("The database is busy."));
    const { onKept } = open();
    for (const right of ["am", "is", "are"]) {
      fireEvent.click(answer(right));
      fireEvent.click(screen.getByRole("button", { name: "Next" }));
    }
    expect(await screen.findByRole("alert")).toHaveTextContent("The database is busy.");
    expect(onKept).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(said()).toBe(STEP_OUTRO));
    expect(keep).toHaveBeenLastCalledWith(STEP.skill, "102");
    expect(onKept).toHaveBeenCalledTimes(1);
    expect(document.querySelector(".step-end__count")?.textContent).toBe("3 of 3");
    expect(screen.queryByText("Look again")).toBeNull();
  });

  it("picks with 1, 2 and 3, moves on with Enter, and starts the lesson with Enter at the end", async () => {
    const { onLesson } = open();
    for (const key of ["2", "1", "3"]) {
      fireEvent.keyDown(window, { key });
      fireEvent.keyDown(window, { key: "Enter" });
    }
    await waitFor(() => expect(said()).toBe(STEP_OUTRO));
    expect(keep).toHaveBeenCalledWith(STEP.skill, "102");
    // A key that is no answer's picks nothing.
    fireEvent.keyDown(window, { key: "Enter" });
    expect(onLesson).toHaveBeenCalledTimes(1);
  });

  it("keeps nothing when ended before its end", async () => {
    const first = open();
    fireEvent.click(answer("am"));
    fireEvent.click(screen.getByRole("button", { name: "End" }));
    expect(first.onLeave).toHaveBeenCalledTimes(1);
    expect(keep).not.toHaveBeenCalled();
  });

  it("offers the lesson and Later at its end", async () => {
    const props = open();
    for (const right of ["am", "is", "are"]) {
      fireEvent.click(answer(right));
      fireEvent.click(screen.getByRole("button", { name: "Next" }));
    }
    await act(async () => {});
    fireEvent.click(await screen.findByRole("button", { name: "Start the lesson" }));
    expect(props.onLesson).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole("button", { name: "Later" }));
    expect(props.onLeave).toHaveBeenCalledTimes(1);
  });

  it("starts nothing more from its end while the app is busy starting the lesson", async () => {
    const props = { onLesson: vi.fn(), onLeave: vi.fn(), onKept: vi.fn() };
    const { rerender } = render(<LessonStepScreen step={STEP} {...props} />);
    for (const key of ["2", "1", "3"]) {
      fireEvent.keyDown(window, { key });
      fireEvent.keyDown(window, { key: "Enter" });
    }
    await waitFor(() => expect(said()).toBe(STEP_OUTRO));
    fireEvent.keyDown(window, { key: "Enter" });
    expect(props.onLesson).toHaveBeenCalledTimes(1);

    // While the lesson is being started, Enter and the end's buttons do nothing.
    rerender(<LessonStepScreen step={STEP} {...props} busy />);
    fireEvent.keyDown(window, { key: "Enter" });
    expect(screen.getByRole("button", { name: "Start the lesson" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Later" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "Start the lesson" }));
    fireEvent.click(screen.getByRole("button", { name: "Later" }));
    expect(props.onLesson).toHaveBeenCalledTimes(1);
    expect(props.onLeave).not.toHaveBeenCalled();
  });

  it("reads out the sentence with its right answer, as the backend does", () => {
    expect(spokenOf(STEP.questions[0])).toBe("I am a student.");
    expect(spokenOf({ text: "What does it mean?", options: ["a", "Being late."], answer: 1, why: "" })).toBe(
      "Being late.",
    );
    expect(spokenOf({ text: "I am new here.", options: ["Welcome!"], answer: 0, why: "" })).toBe("I am new here.");
  });
});
