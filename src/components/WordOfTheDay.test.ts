import { describe, expect, it } from "vitest";
import { progressLine, wordFormsAt } from "./WordOfTheDay";
import type { WordShown } from "../types";

const shown = (text: string, forms: string[], today: string[] = []): WordShown => ({
  text,
  meaning: "",
  forms,
  revising: null,
  today: today.map((word) => ({ text: word, new: false, state: "next" })),
});

describe("Word builder's words", () => {
  it("counts what is to go before any word is learned, as My words does", () => {
    expect(progressLine({ learned: 0, learning: 4, to_go: 96, of: 100 })).toBe("96 to go");
    expect(progressLine({ learned: 12, learning: 8, to_go: 80, of: 100 })).toBe("12 learned · 80 to go");
  });

  it("marks the word in Ella's line in any of its forms, and a phrase across its words", () => {
    const line = "Hi Asha! Today's word is how many. How many books do you have? Brave, bravely! business".split(" ");
    const marked = (word: WordShown) => [...wordFormsAt(line, word)].map((at) => line[at]);
    expect(marked(shown("how many", ["how many"]))).toEqual(["how", "many.", "How", "many"]);
    expect(marked(shown("brave", ["brave", "bravely"]))).toEqual(["Brave,", "bravely!"]);
    expect(marked(shown("busy", ["busy", "busier"]))).toEqual([]);
    // A phrase being revised, from today's row.
    expect(marked(shown("ever", ["ever"], ["how many"]))).toEqual(["how", "many.", "How", "many"]);
  });
});
