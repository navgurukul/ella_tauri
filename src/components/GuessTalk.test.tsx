import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { answeredOf, DailyGuessCard, endPill, GuessEnd, GuessProgress, guessButtons, GuessStarters, questionOn } from "./GuessTalk";
import type { GuessShown } from "../types";

const SHOWN: GuessShown = {
  game: "ella",
  phase: "ask",
  scene: "bag",
  island: true,
  step: 1,
  asked: 5,
  max: 12,
  guess: null,
  word: null,
  result: null,
  fit: null,
  note: "",
  score: { you: 0, ella: 0 },
  next: null,
};

describe("Guess it's questions, as Mobile counts them", () => {
  it("are Ella's latest in her game and the learner's next in theirs", () => {
    expect(questionOn(SHOWN)).toBe(5);
    expect(answeredOf(SHOWN)).toBe(4);
    expect(questionOn({ ...SHOWN, game: "you" })).toBe(6);
    expect(questionOn({ ...SHOWN, asked: 0 })).toBe(1);
    expect(questionOn({ ...SHOWN, game: "you", asked: 12 })).toBe(12);
    // Out of questions, all of them are answered.
    expect(answeredOf({ ...SHOWN, phase: "reveal", asked: 12 })).toBe(12);
  });

  it("draw twelve dots, those answered filled and the one on screen a ring", () => {
    const { container } = render(<GuessProgress shown={SHOWN} written="umbrella" />);
    const dots = container.querySelectorAll(".guess-dot");
    expect(dots).toHaveLength(12);
    expect(container.querySelectorAll(".guess-dot.is-done")).toHaveLength(4);
    expect(dots[4]).toHaveClass("is-now");
    expect(screen.getByText("Ella can't see it")).toBeInTheDocument();
    expect(screen.getByText("umbrella")).toBeInTheDocument();
    render(<GuessProgress shown={{ ...SHOWN, game: "you" }} written="" />);
    expect(screen.getByText("Ask to find out")).toBeInTheDocument();
  });

  it("are moved on by buttons but while Ella or the learner asks", () => {
    expect(guessButtons(SHOWN)).toBe(false);
    for (const phase of ["write", "guess", "reveal", "end"] as const) expect(guessButtons({ ...SHOWN, phase })).toBe(true);
    expect(guessButtons(null)).toBe(false);
  });

  it("end on Mobile's pill", () => {
    expect(endPill("got", 7)).toBe("Ella got it in 7");
    expect(endPill("found", 3)).toBe("You got it in 3!");
    expect(endPill("stumped", 12)).toBe("You stumped Ella!");
    expect(endPill("nofit", 12)).toBe("Ella couldn't guess");
    expect(endPill("told", 12)).toBe("Out of questions");
    expect(endPill(null, 0)).toBe("Game over");
  });
});

describe("Home's Guess it card", () => {
  it("starts a game", () => {
    const onStart = vi.fn();
    render(<DailyGuessCard disabled={false} onStart={onStart} />);
    fireEvent.click(screen.getByRole("button", { name: /Guess it, 3 min/ }));
    expect(onStart).toHaveBeenCalled();
  });
});

describe("GuessStarters", () => {
  it("offers each starter to hear, and shows the one being said", () => {
    const onHear = vi.fn();
    render(<GuessStarters starters={["Is it…?", "Can you…?"]} saying={0} disabled={false} onHear={onHear} />);
    const group = screen.getByRole("group", { name: "You could start with" });
    expect(group).toHaveTextContent("Is it…?");
    expect(screen.getByRole("button", { name: "Hear “Is it…?”" })).toHaveClass("is-saying");
    fireEvent.click(screen.getByRole("button", { name: "Hear “Can you…?”" }));
    expect(onHear).toHaveBeenCalledWith(1);
  });

  it("can't be heard while Ella is busy", () => {
    render(<GuessStarters starters={["Yes, it is."]} saying={null} disabled onHear={vi.fn()} />);
    expect(screen.getByRole("button", { name: "Hear “Yes, it is.”" })).toBeDisabled();
  });
});

describe("GuessEnd's note", () => {
  const ended = (fit: boolean | null, note: string): GuessShown => ({
    ...SHOWN,
    phase: "end",
    result: fit === false ? "nofit" : "stumped",
    word: "car",
    fit,
    note,
    score: { you: fit === false ? 0 : 1, ella: 0 },
  });

  it("says whether the thing fits only when it was judged", () => {
    const { container, unmount } = render(<GuessEnd shown={ended(true, "A car fits. Good pick!")} line="" />);
    expect(container.querySelector(".guess-note")).toHaveClass("is-fit");
    expect(container.querySelector(".guess-note__mark")).toHaveTextContent("✓");
    unmount();
    render(<GuessEnd shown={ended(false, "A car isn't a fruit.")} line="" />);
    expect(document.querySelector(".guess-note")).toHaveClass("is-nofit");
  });

  it("claims neither, with no mark, when nothing judged it", () => {
    render(<GuessEnd shown={ended(null, "Ella couldn't check your word this time.")} line="A car? I didn't think of that!" />);
    const note = document.querySelector(".guess-note");
    expect(note).toHaveClass("is-unjudged");
    expect(note).toHaveTextContent("Ella couldn't check your word this time.");
    expect(document.querySelector(".guess-note__mark")).toBeNull();
    expect(screen.getByLabelText("Score: you 1, Ella 0")).toBeInTheDocument();
  });
});
