import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { HomeScreen } from "./HomeScreen";
import { bridge } from "../lib/bridge";
import type { AppSnapshot, PathView } from "../types";

function home(snapshot: AppSnapshot, onFriends?: () => void, onShells?: () => void) {
  render(
    <HomeScreen
      snapshot={snapshot}
      busy={false}
      onIslands={vi.fn()}
      onFriends={onFriends}
      onShells={onShells}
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

/** The learner on Sri Lanka: the island map is on. */
const ON_THE_MAP: PathView = {
  island: 0,
  islands: [{ name: "Sri Lanka", stops: 4 }],
  walked: 1,
  part: 1,
  ready: false,
  talks_left: 1,
  goals: [{ kind: "words", have: 4, need: 10 }],
  done: false,
};

describe("Home's card for the learner's friend", () => {
  it("comes with the island map, under the level, and opens Friends", async () => {
    await bridge.saveLearner("Meera", 15);
    const snapshot = await bridge.bootstrap();
    const open = vi.fn();
    home({ ...snapshot, path: ON_THE_MAP, pet: { animal: "lemur", stage: "young", wears: {}, grows_in: 4 } }, open);
    const strip = screen.getByTestId("pet-strip");
    expect(strip).toHaveTextContent("Kiko grows in 4 steps");
    fireEvent.click(strip);
    expect(open).toHaveBeenCalled();
  });

  it("is not there while the map is switched off", async () => {
    await bridge.saveLearner("Meera", 15);
    const snapshot = await bridge.bootstrap();
    home({ ...snapshot, path: null }, vi.fn());
    expect(screen.queryByTestId("pet-strip")).toBeNull();
  });
});

describe("Home's shells", () => {
  it("count beside the greeting with the island map on, and open the Shop", async () => {
    await bridge.saveLearner("Meera", 15);
    const snapshot = await bridge.bootstrap();
    const open = vi.fn();
    home({ ...snapshot, path: ON_THE_MAP, shells: 45 }, vi.fn(), open);
    const shells = screen.getByRole("button", { name: "45 shells" });
    expect(shells).toHaveTextContent("45");
    fireEvent.click(shells);
    expect(open).toHaveBeenCalled();
  });

  it("are not there while the map is switched off", async () => {
    await bridge.saveLearner("Meera", 15);
    const snapshot = await bridge.bootstrap();
    home({ ...snapshot, path: null, shells: 45 }, vi.fn(), vi.fn());
    expect(screen.queryByTestId("home-shells")).toBeNull();
  });
});
