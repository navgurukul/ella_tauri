import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { LEARNED_SHOWN, LearnedCard, LevelCard } from "./MyWords";

const builder = {
  level_name: "Finding My Voice",
  learned: 12,
  learning: 8,
  to_go: 80,
  of: 100,
  learned_words: [],
};

describe("Word builder on My words", () => {
  it("rings the level's words learned and says how many are learning and to go", () => {
    render(<LevelCard builder={builder} />);
    const card = screen.getByRole("region", { name: "Finding My Voice: 12 of 100 words, 8 learning · 80 to go" });
    expect(card).toHaveTextContent("12learned");
    expect(card).toHaveTextContent("FINDING MY VOICE");
  });

  it("counts what is to go before any word is learned, never 0 learned", () => {
    render(<LevelCard builder={{ ...builder, learned: 0, learning: 1, to_go: 99 }} />);
    const card = screen.getByRole("region", { name: "Finding My Voice: 100 words to learn, 1 learning" });
    expect(card).toHaveTextContent("99to go");
    expect(card).not.toHaveTextContent("0 learned");
    // A part of nothing draws no dot: nothing learned, so no learned arc.
    expect(card.querySelector(".words-level__learned")).toBeNull();
    expect(card.querySelector(".words-level__learning")).not.toBeNull();
  });

  it("draws neither arc for a learner who has met no word yet", () => {
    render(<LevelCard builder={{ ...builder, learned: 0, learning: 0, to_go: 100 }} />);
    expect(document.querySelector(".words-level__learned")).toBeNull();
    expect(document.querySelector(".words-level__learning")).toBeNull();
  });

  it("lists the words learned, the first few and the rest with Show all", () => {
    const words = ["calm", "busy", "brave", "happy", "quiet", "late", "early", "kind"];
    render(<LearnedCard words={words} />);
    expect(screen.getAllByRole("listitem")).toHaveLength(LEARNED_SHOWN);
    fireEvent.click(screen.getByRole("button", { name: "Show all" }));
    expect(screen.getAllByRole("listitem")).toHaveLength(words.length);
  });

  it("says where learned words will show before there are any", () => {
    render(<LearnedCard words={[]} />);
    expect(screen.getByText("Words you learn show up here.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Show all" })).not.toBeInTheDocument();
  });
});
