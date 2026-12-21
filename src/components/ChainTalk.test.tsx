import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { bubbleShift, chainYours, DailyChainCard, ellasWord, leftAt } from "./ChainTalk";
import type { ChainShown } from "../types";

const SHOWN: ChainShown = {
  phase: "turn",
  step: 2,
  round: 2,
  rounds: 5,
  seconds: 15,
  letter: "t",
  links: [
    { by: "ella", word: "cat", meaning: "a small animal" },
    { by: "you", word: "tiger" },
    { by: "ella", word: "rabbit", meaning: "a small animal with long ears" },
  ],
  heard: null,
  result: null,
  missed: null,
  could: null,
};

describe("Word chain's game", () => {
  it("counts the learner's words, and Ella's word is the chain's last of hers", () => {
    expect(chainYours(SHOWN)).toBe(1);
    expect(ellasWord(SHOWN)).toBe("rabbit");
  });

  it("measures the time left from 1 down to 0, standing still while it waits", () => {
    expect(leftAt({ span: 15_000, used: 0, since: null }, 99_999)).toBe(1);
    expect(leftAt({ span: 15_000, used: 3_000, since: null }, 99_999)).toBeCloseTo(0.8);
    expect(leftAt({ span: 15_000, used: 3_000, since: 1_000 }, 7_000)).toBeCloseTo(0.4);
    expect(leftAt({ span: 15_000, used: 3_000, since: 1_000 }, 60_000)).toBe(0);
  });
});

describe("What a word means, in its bubble", () => {
  // A card from 100 to 520, a bubble 200 wide, 8 inside the card's edges.
  it("stays centred under a word with room on both sides", () => {
    expect(bubbleShift(300, 200, 100, 520)).toBe(0);
  });

  it("slides right for a word by the card's left edge, and left for one by its right", () => {
    expect(bubbleShift(150, 200, 100, 520)).toBe(58);
    expect(bubbleShift(490, 200, 100, 520)).toBe(-78);
  });
});

describe("Home's Word chain card", () => {
  it("starts a game", () => {
    const onStart = vi.fn();
    render(<DailyChainCard disabled={false} onStart={onStart} />);
    fireEvent.click(screen.getByRole("button", { name: /Word chain, 2 min/ }));
    expect(onStart).toHaveBeenCalled();
  });
});
