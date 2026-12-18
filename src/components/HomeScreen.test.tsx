import { render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { HomeScreen } from "./HomeScreen";
import { bridge } from "../lib/bridge";
import type { AppSnapshot } from "../types";

function home(snapshot: AppSnapshot) {
  render(
    <HomeScreen
      snapshot={snapshot}
      busy={false}
      onStart={vi.fn()}
      onLesson={vi.fn()}
      onWord={vi.fn()}
      onResume={vi.fn()}
      onLevels={vi.fn()}
      onAllTopics={vi.fn()}
      onLevelCheck={vi.fn()}
    />,
  );
  return document.querySelector(".daily-row");
}

describe("Home's daily row", () => {
  it("puts four cards on two rows of two", async () => {
    await bridge.saveLearner("Meera", 15);
    const snapshot = await bridge.bootstrap();
    const four = home({
      ...snapshot,
      word: { text: "brave", meaning: "not afraid", forms: ["brave"] },
      news: { headline: "Pune opens a new metro line", category: "India news", fresh: true },
      guess: true,
      chain: true,
    });
    expect(four?.children).toHaveLength(4);
    expect(four).toHaveClass("is-two-rows");
    expect(four?.querySelector("[data-card='chain']")).not.toBeNull();
  });

  it("keeps two cards in one row", async () => {
    await bridge.saveLearner("Meera", 15);
    const snapshot = await bridge.bootstrap();
    const two = home({ ...snapshot, word: null, news: null, guess: true, chain: true });
    expect(two?.children).toHaveLength(2);
    expect(two).not.toHaveClass("is-two-rows");
  });
});
