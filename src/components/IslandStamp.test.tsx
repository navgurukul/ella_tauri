import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { IslandStamp } from "./IslandStamp";
import { IslandsList } from "./IslandMap";
import { PAPER, perforations, placeOf, portraitMarks } from "../lib/islandArt/stamp";
import { LOOKS } from "../lib/islandLook";
import type { PathView } from "../types";

describe("an island's stamp", () => {
  it("names every island and where it is, with its landmark as the portrait", () => {
    for (const look of LOOKS) {
      expect(placeOf(look.name), look.name).toBeTruthy();
      expect(portraitMarks(look.name).length, look.name).toBeGreaterThan(0);
    }
    expect(placeOf("Venice")).toBe("Italy");
    expect(placeOf("Manhattan")).toBe("New York");
  });

  it("is punched every 7 along each edge of its paper, as Mobile's", () => {
    const holes = perforations();
    // Six along the top and the foot, seven down each side.
    expect(holes).toHaveLength(2 * 6 + 2 * 7);
    for (const [x, y] of holes) {
      expect(x === 1 || x === PAPER.width - 1 || y === 1 || y === PAPER.height - 1).toBe(true);
    }
  });

  it("draws its paper, portrait and captions at the height asked, in the paper's proportions", () => {
    const look = LOOKS.find((l) => l.name === "Maldives")!;
    const { container } = render(<IslandStamp look={look} height={50} />);
    const stamp = screen.getByRole("img", { name: "Earned stamp, Maldives, Indian Ocean" });
    expect(stamp.getAttribute("width")).toBe("44");
    expect(stamp.getAttribute("height")).toBe("50");
    expect(container.querySelector(".island-stamp__portrait path")).not.toBeNull();
    expect(container.querySelector(".island-stamp__name")?.textContent).toBe("Maldives");
    expect(container.querySelector(".island-stamp__place")?.textContent).toBe("INDIAN OCEAN");
  });
});

describe("the Islands list's stamps", () => {
  const route = ["Sri Lanka", "Maldives", "Mauritius", "Madagascar"];
  const path = (change: Partial<PathView>): PathView => ({
    island: 2,
    islands: route.map((name) => ({ name, stops: 4 })),
    walked: 0,
    part: 0,
    ready: false,
    goals: [],
    done: false,
    ...change,
  });
  const stamps = (p: PathView) =>
    Array.from(render(<IslandsList path={p} />).container.querySelectorAll(".island-stamp")).map((s) => s.getAttribute("aria-label"));

  it("stamps each island crossed in place of its number, but not the one the learner is on, nor those ahead", () => {
    const crossed = { talks: 6, lessons: 4, words: 20, minutes: 30 };
    const p = path({
      islands: [
        { name: "Sri Lanka", stops: 4, crossed },
        { name: "Maldives", stops: 4, crossed },
        { name: "Mauritius", stops: 4 },
        { name: "Madagascar", stops: 4 },
      ],
    });
    expect(stamps(p)).toEqual(["Earned stamp, Sri Lanka, Indian Ocean", "Earned stamp, Maldives, Indian Ocean"]);
  });

  it("gives no stamp to an island passed on an earlier route, and stamps the last once the route is done", () => {
    const p = path({
      island: 3,
      done: true,
      islands: [
        { name: "Sri Lanka", stops: 4, bypassed: true },
        { name: "Maldives", stops: 4 },
        { name: "Mauritius", stops: 4 },
        { name: "Madagascar", stops: 4, crossed: { talks: 6, lessons: 4, words: 20, minutes: 30 } },
      ],
    });
    expect(stamps(p)).toEqual([
      "Earned stamp, Maldives, Indian Ocean",
      "Earned stamp, Mauritius, Indian Ocean",
      "Earned stamp, Madagascar, Indian Ocean",
    ]);
  });
});
