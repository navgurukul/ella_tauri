import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ARRIVAL, IslandClouds } from "./IslandArrival";
import { IslandMapScreen } from "./IslandMap";
import { CLOUDS, partingLag, partsLeft } from "../lib/islandArt/clouds";
import { LOOKS, MAP } from "../lib/islandLook";
import type { IslandCrossing, PathView } from "../types";

const props = { busy: false, onLesson: vi.fn(), onTalk: vi.fn(), onWord: vi.fn(), wordToday: false, onNews: vi.fn(), newsToday: false };

function onMauritius(change: Partial<PathView> = {}): PathView {
  return {
    island: 2,
    islands: [
      { name: "Sri Lanka", stops: 4 },
      { name: "Maldives", stops: 4 },
      { name: "Mauritius", stops: 5 },
    ],
    walked: 0,
    part: 0,
    ready: false,
    talks_left: 2,
    goals: [],
    done: false,
    ...change,
  };
}

const maldives: IslandCrossing = { island: 1, name: "Maldives", talks: 8, lessons: 4, words: 25, minutes: 40 };

afterEach(() => vi.useRealTimers());

describe("the clouds over an island not yet reached", () => {
  it("are Mobile's six for every island, each parting to its own side a little after the one before", () => {
    for (const look of LOOKS) expect(CLOUDS[look.name], look.name).toHaveLength(6);
    expect(partingLag(0, 6)).toBe(0);
    expect(partingLag(5, 6)).toBeCloseTo(0.3);
    const { container } = render(
      <svg>
        <IslandClouds name="Mauritius" />
      </svg>,
    );
    const clouds = container.querySelectorAll(".island-cloud");
    expect(clouds).toHaveLength(6);
    CLOUDS.Mauritius.forEach((cloud, k) => {
      expect(clouds[k].classList.contains(partsLeft(cloud, MAP.width / 2) ? "parts-left" : "parts-right")).toBe(true);
    });
    expect((clouds[5] as SVGGElement).style.animationDelay).toBe(`${ARRIVAL.clouds + 0.3}s`);
  });
});

describe("the map playing a crossing", () => {
  it("shows the island left behind with its stamp, then the new one, once", () => {
    vi.useFakeTimers();
    const onArrived = vi.fn();
    const { container } = render(<IslandMapScreen path={onMauritius()} {...props} arrival={maldives} onArrived={onArrived} />);
    expect(onArrived).toHaveBeenCalledTimes(1);
    const stage = screen.getByTestId("island-crossing");
    // Behind: the Maldives, every stop ticked, its stamp landing.
    expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Maldives");
    expect(stage.querySelector(".island-crossing__behind .island-stop")).toBeNull();
    expect(screen.getByRole("img", { name: "Earned stamp, Maldives, Indian Ocean" })).toBeTruthy();
    // Ahead: Mauritius under its clouds, the learner's button on its first stop.
    expect(stage.querySelectorAll(".island-crossing__ahead .island-cloud")).toHaveLength(6);
    expect(stage.querySelector(".island-crossing__ahead .island-stop")).not.toBeNull();
    act(() => vi.advanceTimersByTime(ARRIVAL.header * 1000));
    expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Mauritius");
    act(() => vi.advanceTimersByTime((ARRIVAL.end - ARRIVAL.header) * 1000 + 50));
    expect(screen.queryByTestId("island-crossing")).toBeNull();
    expect(container.querySelector(".island-cloud")).toBeNull();
    expect(container.querySelector(".island-stop")).not.toBeNull();
  });

  it("waits while the path still stands on the island crossed, and plays once the new path comes", () => {
    vi.useFakeTimers();
    const onArrived = vi.fn();
    // "See the map" before the learner's new path has come: still the Maldives.
    const { rerender } = render(<IslandMapScreen path={onMauritius({ island: 1, walked: 4 })} {...props} arrival={maldives} onArrived={onArrived} />);
    expect(screen.queryByTestId("island-crossing")).toBeNull();
    expect(onArrived).not.toHaveBeenCalled();
    rerender(<IslandMapScreen path={onMauritius()} {...props} arrival={maldives} onArrived={onArrived} />);
    expect(screen.getByTestId("island-crossing")).toBeTruthy();
    expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Maldives");
    expect(onArrived).toHaveBeenCalledTimes(1);
    // Taken up, the crossing goes on playing to its end.
    rerender(<IslandMapScreen path={onMauritius()} {...props} arrival={null} onArrived={onArrived} />);
    expect(screen.getByTestId("island-crossing")).toBeTruthy();
    act(() => vi.advanceTimersByTime(ARRIVAL.end * 1000 + 50));
    expect(screen.queryByTestId("island-crossing")).toBeNull();
    expect(onArrived).toHaveBeenCalledTimes(1);
  });

  it("plays a crossing that comes while the map is open", () => {
    const onArrived = vi.fn();
    const { rerender } = render(<IslandMapScreen path={onMauritius()} {...props} onArrived={onArrived} />);
    expect(screen.queryByTestId("island-crossing")).toBeNull();
    rerender(<IslandMapScreen path={onMauritius()} {...props} arrival={maldives} onArrived={onArrived} />);
    expect(screen.getByTestId("island-crossing")).toBeTruthy();
    expect(onArrived).toHaveBeenCalledTimes(1);
  });

  it("plays nothing for a lap of Andaman, an island not just behind, or a learner who asks for less motion", () => {
    const onArrived = vi.fn();
    const { unmount } = render(
      <IslandMapScreen path={onMauritius()} {...props} arrival={{ ...maldives, island: 0, name: "Sri Lanka" }} onArrived={onArrived} />,
    );
    expect(screen.queryByTestId("island-crossing")).toBeNull();
    // Still taken up, so it does not wait to play another time.
    expect(onArrived).toHaveBeenCalledTimes(1);
    unmount();

    // A lap of Andaman, or the last island, has nowhere to go on to: taken up at once.
    const andaman = onMauritius({ island: 2, lap: 2 });
    const laps = vi.fn();
    const lap = render(<IslandMapScreen path={andaman} {...props} arrival={{ ...maldives, island: 2, name: "Mauritius", lap: 2 }} onArrived={laps} />);
    expect(screen.queryByTestId("island-crossing")).toBeNull();
    expect(laps).toHaveBeenCalledTimes(1);
    lap.unmount();
    const last = vi.fn();
    const end = render(<IslandMapScreen path={onMauritius({ done: true })} {...props} arrival={{ ...maldives, island: 2, name: "Mauritius" }} onArrived={last} />);
    expect(last).toHaveBeenCalledTimes(1);
    end.unmount();

    const matchMedia = window.matchMedia;
    window.matchMedia = ((query: string) => ({ matches: query.includes("reduce"), media: query })) as unknown as typeof window.matchMedia;
    try {
      const still = vi.fn();
      // Even before the new path comes, it never plays, so it is taken up at once.
      render(<IslandMapScreen path={onMauritius({ island: 1 })} {...props} arrival={maldives} onArrived={still} />);
      expect(still).toHaveBeenCalledTimes(1);
      cleanup();
      render(<IslandMapScreen path={onMauritius()} {...props} arrival={maldives} />);
      expect(screen.queryByTestId("island-crossing")).toBeNull();
      expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Mauritius");
    } finally {
      window.matchMedia = matchMedia;
    }
  });
});
