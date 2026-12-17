import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { answeredOf, DailyGuessCard, endPill, GuessProgress, guessButtons, questionOn } from "./GuessTalk";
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
