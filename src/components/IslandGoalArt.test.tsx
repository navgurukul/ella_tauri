import { render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { GoalTile, goalColours } from "./IslandGoalArt";
import { IslandMapScreen } from "./IslandMap";
import type { PathView } from "../types";

describe("the island's goal pictures", () => {
  it("draws each goal's picture on its own wash, as Mobile's goals sheet does", () => {
    const tile = (kind: string) => render(<GoalTile kind={kind} met={false} />).container.querySelector(".goal-tile") as HTMLElement;
    expect(tile("words").querySelectorAll(".goal-art__pill")).toHaveLength(3);
    expect(tile("word").querySelector(".wordbook")).not.toBeNull();
    expect(tile("news").querySelector(".goal-art__sheet--front")).not.toBeNull();
    expect(tile("word").style.background).toBe("rgb(255, 227, 238)");
    expect(goalColours("words")).toEqual({ wash: "#F4EEFC", strong: "#9347DD" });
    expect(goalColours("news").strong).toBe("#539105");
  });

  it("ticks a goal only once it is met", () => {
    expect(render(<GoalTile kind="word" met={false} />).container.querySelector(".goal-tick")).toBeNull();
    expect(render(<GoalTile kind="word" met />).container.querySelector(".goal-tick")).not.toBeNull();
  });

  it("lists the map's goals with their pictures, counts in words and bars in their colours", () => {
    const path: PathView = {
      island: 1,
      islands: [
        { name: "Sri Lanka", stops: 4 },
        { name: "Maldives", stops: 4 },
      ],
      walked: 1,
      part: 0,
      ready: false,
      talks_left: 2,
      goals: [
        { kind: "words", have: 25, need: 25 },
        { kind: "word", have: 0, need: 2 },
      ],
      done: false,
    };
    const props = { busy: false, onLesson: vi.fn(), onTalk: vi.fn(), onWord: vi.fn(), wordToday: true, onNews: vi.fn(), newsToday: false };
    const { container } = render(<IslandMapScreen path={path} {...props} />);
    const rows = container.querySelectorAll(".island-panel .island-goal--pictured");
    expect(rows).toHaveLength(2);
    const [words, word] = Array.from(rows) as HTMLElement[];
    expect(words.querySelector(".goal-tile")?.getAttribute("data-kind")).toBe("words");
    expect(words.querySelector(".goal-tick")).not.toBeNull();
    expect(words.querySelector("b")?.textContent).toBe("25 of 25");
    expect(word.querySelector(".goal-tick")).toBeNull();
    expect(word.querySelector("b")?.textContent).toBe("0 of 2");
    expect((word.querySelector(".island-goal__bar i") as HTMLElement).style.background).toBe("rgb(255, 49, 129)");
  });
});
