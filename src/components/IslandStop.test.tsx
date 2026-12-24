import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { IslandMapScreen } from "./IslandMap";
import { ellaBounce, goLabel, petStands, tagOffset, type StopPet } from "./IslandStop";
import { AVATARS } from "../lib/avatar";
import { LOOKS, MAP, Trail } from "../lib/islandLook";
import { StopButton, type StopState } from "../lib/islandArt/trailStone";
import type { PathView } from "../types";

function path(change: Partial<PathView> = {}): PathView {
  return {
    island: 0,
    islands: LOOKS.map((look, index) => ({ name: look.name, stops: index < 2 ? 4 : 5 })),
    walked: 1,
    part: 1,
    ready: false,
    talks_left: 1,
    goals: [
      { kind: "words", have: 4, need: 10 },
      { kind: "word", have: 0, need: 1 },
    ],
    done: false,
    ...change,
  };
}

function renderMap(change: Partial<PathView> = {}, busy = false, pet: StopPet | null = null) {
  const onLesson = vi.fn();
  const onTalk = vi.fn();
  const view = render(
    <IslandMapScreen
      path={path(change)}
      busy={busy}
      onLesson={onLesson}
      onTalk={onTalk}
      onWord={vi.fn()}
      wordToday={false}
      onNews={vi.fn()}
      newsToday={false}
      avatar={AVATARS[2]}
      pet={pet}
    />,
  );
  const stop = view.container.querySelector(".island-stop") as SVGGElement;
  return { ...view, stop, onLesson, onTalk };
}

describe("the learner's stop on the island map, as Mobile's", () => {
  it("is their avatar in a button, its ring filling with the stop's talks, Ella's face on its badge, and starts a talk", () => {
    const { stop, onTalk, onLesson } = renderMap({ part: 1, talks_left: 1 });
    expect(stop.getAttribute("data-state")).toBe("current");
    expect(stop.querySelector('.avatar-rising-in[data-avatar="blue-gem"]')).not.toBeNull();
    expect(stop.querySelector(".ella-face")).not.toBeNull();
    expect(stop.querySelector(".island-go__tick")).toBeNull();
    // One talk of two: half the ring, in the island's colour.
    const ring = stop.querySelector(".island-go__ring") as SVGCircleElement;
    const [filled, around] = ring.getAttribute("stroke-dasharray")!.split(" ").map(Number);
    expect(filled / around).toBeCloseTo(0.5, 5);
    expect(ring.getAttribute("stroke")).toBe(LOOKS[0].color);
    expect(screen.getByText("1 more talk", { selector: ".island-tag__pill" })).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Start a talk" }));
    expect(onTalk).toHaveBeenCalledTimes(1);
    fireEvent.keyDown(screen.getByRole("button", { name: "Start a talk" }), { key: "Enter" });
    expect(onTalk).toHaveBeenCalledTimes(2);
    expect(onLesson).not.toHaveBeenCalled();
  });

  it("draws no ring before the stop's first talk", () => {
    const { stop } = renderMap({ part: 0, talks_left: 2 });
    expect(stop.querySelector(".island-go__ring")).toBeNull();
    expect(screen.getByText("2 more talks", { selector: ".island-tag__pill" })).toBeTruthy();
  });

  it("is Ella herself once her lesson is ready, and starts it", () => {
    const { stop, onLesson, onTalk } = renderMap({ ready: true, part: 2, talks_left: undefined });
    expect(stop.getAttribute("data-state")).toBe("ready");
    expect(stop.querySelector(".island-ella")).not.toBeNull();
    expect(stop.querySelector(".avatar-rising-in")).toBeNull();
    const tag = screen.getByText("Start the lesson", { selector: ".island-tag__pill" });
    expect(tag.classList.contains("is-ready")).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Start the lesson with Ella" }));
    expect(onLesson).toHaveBeenCalledTimes(1);
    expect(onTalk).not.toHaveBeenCalled();
  });

  it("waits on the walked path's last stop with its ring full and a tick on its badge", () => {
    const { stop, onTalk } = renderMap({ walked: 4, part: 0, talks_left: 2 });
    expect(stop.getAttribute("data-state")).toBe("waiting");
    expect(stop.querySelector(".island-go__tick")).not.toBeNull();
    expect(stop.querySelector(".ella-face")).toBeNull();
    const ring = stop.querySelector(".island-go__ring") as SVGCircleElement;
    const [filled, around] = ring.getAttribute("stroke-dasharray")!.split(" ").map(Number);
    expect(filled).toBeCloseTo(around, 5);
    const tag = screen.getByText("Start talking", { selector: ".island-tag__pill" });
    expect((tag as HTMLElement).style.background).not.toBe("");
    fireEvent.click(stop.querySelector('[role="button"]')!);
    expect(onTalk).toHaveBeenCalledTimes(1);
  });

  const TARU: StopPet = { animal: "leopard", stage: "young", wears: {} };

  it("is their pet once they have one, standing on a walked stone in their button's place, and starts a talk", () => {
    const { stop, onTalk } = renderMap({ part: 1, talks_left: 1 }, false, TARU);
    expect(stop.getAttribute("data-state")).toBe("current");
    const friend = stop.querySelector(".island-go__friend") as SVGGElement;
    expect(friend.getAttribute("data-animal")).toBe("leopard");
    expect(friend.getAttribute("data-stage")).toBe("young");
    // As wide as the button, the stone drawn under it.
    const figure = friend.querySelector(".pet-figure") as SVGSVGElement;
    expect(figure.getAttribute("width")).toBe("68");
    expect(figure.getAttribute("data-stage")).toBe("young");
    expect(friend.querySelectorAll("path").length).toBeGreaterThan(0);
    expect(friend.firstElementChild).not.toBe(figure);
    // No button: no avatar, ring or badge; the tag still says what is next.
    expect(stop.querySelector(".avatar-rising-in")).toBeNull();
    expect(stop.querySelector(".island-go__ring")).toBeNull();
    expect(stop.querySelector(".ella-face")).toBeNull();
    expect(screen.getByText("1 more talk", { selector: ".island-tag__pill" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Start a talk" }));
    expect(onTalk).toHaveBeenCalledTimes(1);
  });

  it("has the pet wait on the walked path's last stop, with no tick, and wear its things", () => {
    const { stop } = renderMap({ walked: 4, part: 0, talks_left: 2 }, false, { ...TARU, wears: { head: "cap" } });
    expect(stop.getAttribute("data-state")).toBe("waiting");
    expect(stop.querySelector(".island-go__friend")).not.toBeNull();
    expect(stop.querySelector(".island-go__tick")).toBeNull();
    expect(stop.querySelector('.pet-figure [id$="wear-head"]')!.childElementCount).toBeGreaterThan(0);
  });

  it("gives the stop to Ella once her lesson is ready, the pet or no", () => {
    const { stop } = renderMap({ ready: true, part: 2, talks_left: undefined }, false, TARU);
    expect(stop.querySelector(".island-ella")).not.toBeNull();
    expect(stop.querySelector(".island-go__friend")).toBeNull();
  });

  it("keeps the button on Andaman's last stop while it waits, as Mobile does, and the pet on its others", () => {
    const andaman = LOOKS.find((look) => look.name === "Andaman")!;
    expect(petStands(TARU, "waiting", andaman)).toBe(false);
    expect(petStands(TARU, "current", andaman)).toBe(true);
    expect(petStands(TARU, "waiting", LOOKS[0])).toBe(true);
    expect(petStands(TARU, "ready", LOOKS[0])).toBe(false);
    expect(petStands(null, "current", LOOKS[0])).toBe(false);
  });

  it("starts nothing while the app is busy", () => {
    const { onTalk } = renderMap({}, true);
    const go = screen.getByRole("button", { name: "Start a talk" });
    expect(go.getAttribute("aria-disabled")).toBe("true");
    fireEvent.click(go);
    expect(onTalk).not.toHaveBeenCalled();
  });

  it("says Mobile's words on its tag, and no count where the backend sends none", () => {
    expect(goLabel("current", 2)).toEqual({ tag: "2 more talks", label: "Start a talk" });
    expect(goLabel("current", 1).tag).toBe("1 more talk");
    expect(goLabel("current", undefined).tag).toBeNull();
    expect(goLabel("ready", undefined)).toEqual({ tag: "Start the lesson", label: "Start the lesson with Ella" });
    expect(goLabel("waiting", 2)).toEqual({ tag: "Start talking", label: "Start talking" });
    // Waiting with only the island's game left: it is played from here.
    expect(goLabel("waiting", 2, false, "Play Guess it")).toEqual({ tag: "Play Guess it", label: "Play Guess it" });
    expect(goLabel("waiting", undefined, true, "Play Word chain").tag).toBe("Play Word chain");
    // Waiting on the goals with a lesson ready, the stop starts that.
    expect(goLabel("waiting", undefined, true)).toEqual({ tag: "Start the lesson", label: "Start the lesson" });
    // A step before her lesson: the tag names it, in place of a count of none.
    expect(goLabel("current", undefined, true, null, "Quick practice")).toEqual({
      tag: "Quick practice",
      label: "Start quick practice",
    });
    expect(goLabel("waiting", undefined, true, null, "Quick practice").tag).toBe("Quick practice");
    // The island's game still comes first.
    expect(goLabel("waiting", undefined, true, "Play Word chain", "Quick practice").tag).toBe("Play Word chain");
  });

  it("keeps every island's tag clear of its stop's button and on the map, on every stop", () => {
    for (const look of LOOKS) {
      const trail = new Trail(look);
      const count = look.stopHeights.length;
      const points = trail.seats(look, count).map((seat) => trail.at(seat));
      expect(look.tagOffsets, look.name).toHaveLength(count);
      points.forEach(([x], k) => {
        for (const [state, ready, step] of [
          ["current", false, false],
          ["ready", true, false],
          ["waiting", false, false],
          ["waiting", true, false],
          ["current", true, true],
        ] as Array<[StopState, boolean, boolean]>) {
          const [dx, dy] = tagOffset(look, points, k, state, ready, step);
          // A waiting stop's tag saying "Start the lesson" is as wide as
          // Ella's, and so is "Quick practice".
          const w = StopButton.tagSize(ready ? "ready" : state)[0];
          const h = StopButton.tagSize(state)[1];
          const box: [number, number, number, number] = [dx - w / 2, dy - h / 2, dx + w / 2, dy + h / 2];
          expect(StopButton.hits(state, [0, 0], box, 4), `${look.name} stop ${k} ${state}`).toBe(false);
          // Its room, 124 wide, stays inside the map.
          expect(x + dx - 62, `${look.name} stop ${k}`).toBeGreaterThanOrEqual(3.99);
          expect(x + dx + 62, `${look.name} stop ${k}`).toBeLessThanOrEqual(MAP.width - 3.99);
        }
      });
    }
  });

  it("hops Ella three times, her first the highest, and lands her", () => {
    expect(ellaBounce(0).rise).toBe(0);
    expect(ellaBounce(1)).toEqual({ rise: 0, squash: 0 });
    const peaks = [0.22, 0.54, 0.795].map((g) => ellaBounce(g).rise);
    expect(peaks[0]).toBeCloseTo(StopButton.peak, 5);
    expect(peaks[0]).toBeGreaterThan(peaks[1]);
    expect(peaks[1]).toBeGreaterThan(peaks[2]);
    // She crouches before her first hop, and squashes as she lands.
    expect(ellaBounce(0.05).squash).toBeGreaterThan(0);
    expect(ellaBounce(0.39).squash).toBeGreaterThan(0);
  });
});
