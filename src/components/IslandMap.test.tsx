import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import {
  IslandCrossedCard,
  IslandMapScreen,
  IslandStrip,
  QUICK_PRACTICE,
  gameOpen,
  islandStatsLine,
  litTo,
  partsOf,
  stepNext,
  stopState,
  waits,
  withStep,
} from "./IslandMap";
import { Sidebar } from "./Sidebar";
import { DEFAULT_AVATAR } from "../lib/avatar";
import { LOOKS, Trail } from "../lib/islandLook";
import type { LessonStep, MentorLesson, PathView, Topic } from "../types";

const TOPIC = { id: "work-life", label: "Work and life", blurb: "", tone: "green" } as unknown as Topic;
const STEP: LessonStep = {
  kind: "written",
  title: "Fill in the blanks",
  skill: "B2:U5-GRA-01",
  ask: "Tap what fits in the blank.",
  questions: [],
};

/** The route as the backend sends it (`islands::ISLANDS`), in its order. */
const ROUTE = [
  "Sri Lanka",
  "Maldives",
  "Mauritius",
  "Madagascar",
  "Venice",
  "Great Britain",
  "Iceland",
  "Greenland",
  "Manhattan",
  "Jamaica",
  "Galápagos",
  "Hawaii",
  "New Zealand",
  "Japan",
  "Komodo",
  "Singapore",
  "Andaman",
];

function path(change: Partial<PathView> = {}): PathView {
  return {
    island: 0,
    islands: ROUTE.map((name, index) => ({ name, stops: index < 2 ? 4 : 5 })),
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

describe("the island map's looks", () => {
  it("draws every island on the backend's route, each with a trail down its land", () => {
    expect(LOOKS.map((look) => look.name)).toEqual(ROUTE);
    for (const look of LOOKS) {
      const trail = new Trail(look);
      const seats = trail.seats(look, look.stopHeights.length);
      expect(seats.length, look.name).toBe(look.stopHeights.length);
      // Stops run down the trail, inside the island's box.
      seats.forEach((seat, k) => {
        const [x, y] = trail.at(seat);
        expect(y, `${look.name} stop ${k}`).toBeCloseTo(look.stopHeights[k], 0);
        expect(x).toBeGreaterThan(look.land[0]);
        expect(x).toBeLessThan(look.land[2]);
        if (k > 0) expect(seat).toBeGreaterThan(seats[k - 1]);
      });
      expect(trail.path()).toMatch(/^M195\.0 /);
    }
  });

  it("spreads a different number of stops evenly between the board's first and last", () => {
    const look = LOOKS[0];
    const trail = new Trail(look);
    const three = trail.seats(look, 3);
    expect(three[0]).toBeCloseTo(trail.reach(look.stopHeights[0]));
    expect(three[2]).toBeCloseTo(trail.reach(look.stopHeights[look.stopHeights.length - 1]));
    expect(three[1]).toBeCloseTo((three[0] + three[2]) / 2);
  });
});

describe("a stop on the trail", () => {
  it("is the learner's while they walk towards it, Ella's once her lesson is ready", () => {
    const walking = path({ walked: 1 });
    expect([0, 1, 2, 3].map((k) => stopState(walking, 4, k))).toEqual(["cleared", "current", "ahead", "ahead"]);
    expect(stopState(path({ walked: 1, ready: true }), 4, 1)).toBe("ready");
  });

  it("stays the learner's while Quick practice comes before Ella's lesson, its ring shared three ways, as Mobile's", () => {
    const lesson: MentorLesson = { title: "Self-correcting", detail: "", topic: TOPIC, overdue: false, step: STEP };
    const ready = withStep(path({ walked: 1, part: 2, ready: true, talks_left: undefined }), lesson);
    expect(ready.step).toBe(QUICK_PRACTICE);
    expect(stepNext(ready)).toBe("Quick practice");
    expect(stopState(ready, 4, 1)).toBe("current");
    expect(partsOf(ready)).toBe(3);
    // Its step done, the lesson holds none, and Ella has the stop.
    const after = withStep(ready, { ...lesson, step: undefined });
    expect(after.step).toBeUndefined();
    expect(stopState(after, 4, 1)).toBe("ready");
    expect(partsOf(after)).toBe(2);
    // Before her lesson is ready there is no word of a step: two talks a stop.
    const walking = withStep(path(), null);
    expect(stepNext({ ...walking, step: QUICK_PRACTICE })).toBeUndefined();
    expect(partsOf({ ...walking, step: QUICK_PRACTICE })).toBe(2);
    // A path given nothing new is the same path.
    expect(withStep(ready, lesson)).toBe(ready);
  });

  it("waits on the last stop once the path is walked, and is cleared once crossed", () => {
    expect([0, 1, 2, 3].map((k) => stopState(path({ walked: 4 }), 4, k))).toEqual([
      "cleared",
      "cleared",
      "cleared",
      "waiting",
    ]);
    expect([0, 3].map((k) => stopState(path({ walked: 4, done: true }), 4, k))).toEqual(["cleared", "cleared"]);
  });

  it("lights the trail's stones as Mobile does: a third of the way on for each talk", () => {
    const seats = [10, 40, 70, 100];
    expect(litTo(path({ walked: 0, part: 0 }), seats, 120, 4)).toBe(-1);
    expect(litTo(path({ walked: 0, part: 1 }), seats, 120, 4)).toBeCloseTo(10 / 3);
    expect(litTo(path({ walked: 1, part: 0 }), seats, 120, 4)).toBe(10);
    expect(litTo(path({ walked: 1, part: 2 }), seats, 120, 4)).toBe(30);
    expect(litTo(path({ walked: 4 }), seats, 120, 4)).toBe(121);
    expect(litTo(path({ walked: 2, done: true }), seats, 120, 4)).toBe(121);
  });
});

describe("the island map on screen", () => {
  it("Home's card names the island and its goals, and opens the map", () => {
    const onOpen = vi.fn();
    render(<IslandStrip path={path()} onOpen={onOpen} />);
    expect(screen.getByText("Sri Lanka")).toBeTruthy();
    expect(screen.getByText("Your words")).toBeTruthy();
    expect(screen.getByText("4/10")).toBeTruthy();
    expect(screen.getByLabelText("Stop 1 of 4 cleared")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Open the map" }));
    expect(onOpen).toHaveBeenCalled();
  });

  it("offers Ella's lesson once it is ready, and a talk until then", () => {
    const onLesson = vi.fn();
    const onTalk = vi.fn();
    const props = { busy: false, onLesson, onTalk, onWord: vi.fn(), wordToday: true, onNews: vi.fn(), newsToday: false };
    const { rerender } = render(<IslandMapScreen path={path()} {...props} />);
    expect(screen.getByText("1 more talk")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Start talking" }));
    expect(onTalk).toHaveBeenCalled();
    // Today's word, still to play, moves its goal.
    expect(screen.getByText("Word builder", { selector: ":not(button)" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Word builder" })).toBeTruthy();

    rerender(<IslandMapScreen path={path({ ready: true, part: 2, talks_left: undefined })} {...props} />);
    // Ella stands on the stop, and its tag says what she has ready.
    expect(screen.getByText("Start the lesson", { selector: ".island-tag__pill" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Start the lesson" }));
    expect(onLesson).toHaveBeenCalled();
  });

  it("offers Quick practice from the learner's stop and the panel while it comes before Ella's lesson", () => {
    const onLesson = vi.fn();
    const onTalk = vi.fn();
    const props = { busy: false, onLesson, onTalk, onWord: vi.fn(), wordToday: false, onNews: vi.fn(), newsToday: false };
    const ready = path({ ready: true, part: 2, talks_left: undefined, step: QUICK_PRACTICE });
    const { container } = render(<IslandMapScreen path={ready} {...props} />);
    const stop = container.querySelector(".island-drawing .island-stop")!;
    // The learner's own button, not Ella: its two talks had, the step to come.
    expect(stop.getAttribute("data-state")).toBe("current");
    expect(screen.getByText("Quick practice", { selector: ".island-tag__pill" })).toBeTruthy();
    expect(stop.querySelector(".island-go")!.getAttribute("aria-label")).toBe("Start quick practice");
    const ring = stop.querySelector(".island-go__ring")!.getAttribute("stroke-dasharray")!.split(" ").map(Number);
    expect(ring[0] / ring[1]).toBeCloseTo(2 / 3);
    // The panel's button names it; both start Ella's lesson, whose step comes first.
    fireEvent.click(screen.getByRole("button", { name: "Quick practice" }));
    fireEvent.click(stop.querySelector(".island-go")!);
    expect(onLesson).toHaveBeenCalledTimes(2);
    expect(onTalk).not.toHaveBeenCalled();
    expect(screen.queryByText("Start the lesson")).toBeNull();
  });

  it("has a stop waiting on the goals start Ella's lesson when one is ready, and say so", () => {
    const onLesson = vi.fn();
    const onTalk = vi.fn();
    const props = { busy: false, onLesson, onTalk, onWord: vi.fn(), wordToday: true, onNews: vi.fn(), newsToday: false };
    // Walked to the last stop, a goal still owed, and a lesson ready.
    const owed = path({ walked: 4, part: 0, ready: true, talks_left: undefined, done: false });
    const { container } = render(<IslandMapScreen path={owed} {...props} />);
    const stop = container.querySelector(".island-drawing .island-stop .island-go")!;
    expect(stop.getAttribute("aria-label")).toBe("Start the lesson");
    expect(screen.getByText("Start the lesson", { selector: ".island-tag__pill" })).toBeTruthy();
    expect(screen.queryByText("Start talking")).toBeNull();
    fireEvent.click(stop);
    expect(onLesson).toHaveBeenCalledTimes(1);
    expect(onTalk).not.toHaveBeenCalled();
  });

  it("says one Word builder talk a day only once today's is played and the goal still open, as Mobile", () => {
    const props = { busy: false, onLesson: vi.fn(), onTalk: vi.fn(), onWord: vi.fn(), onNews: vi.fn(), newsToday: false };
    const ONE_A_DAY = "One a day. A new one comes tomorrow.";
    // Today's word still to play: its button is there, and no line.
    const { rerender } = render(<IslandMapScreen path={path()} {...props} wordToday={true} />);
    expect(screen.getByRole("button", { name: "Word builder" })).toBeTruthy();
    expect(screen.queryByText(ONE_A_DAY)).toBeNull();

    // Played today, the goal still open: the next comes tomorrow.
    rerender(<IslandMapScreen path={path()} {...props} wordToday={false} />);
    expect(screen.queryByRole("button", { name: "Word builder" })).toBeNull();
    expect(screen.getByText(ONE_A_DAY)).toBeTruthy();

    // The goal met: nothing more to say.
    const met = path({
      goals: [
        { kind: "words", have: 4, need: 10 },
        { kind: "word", have: 1, need: 1 },
      ],
    });
    rerender(<IslandMapScreen path={met} {...props} wordToday={false} />);
    expect(screen.queryByText(ONE_A_DAY)).toBeNull();
  });

  it("counts no talks to the next stop where the backend sends no count", () => {
    const props = { busy: false, onLesson: vi.fn(), onTalk: vi.fn(), onWord: vi.fn(), wordToday: true, onNews: vi.fn(), newsToday: false };
    const { rerender } = render(<IslandMapScreen path={path({ part: 0, talks_left: 2 })} {...props} />);
    expect(screen.getByText("2 more talks")).toBeTruthy();

    // No lesson Ella can teach: part 0 is no count of two talks to go.
    rerender(<IslandMapScreen path={path({ part: 0, talks_left: undefined })} {...props} />);
    expect(screen.queryByText(/more talks?$/)).toBeNull();
    expect(screen.getByRole("button", { name: "Start talking" })).toBeTruthy();
  });

  it("draws the island as Mobile's map does: its tide, scenery, trail stones and stops", () => {
    const props = { busy: false, onLesson: vi.fn(), onTalk: vi.fn(), onWord: vi.fn(), wordToday: false, onNews: vi.fn(), newsToday: false };
    const { container } = render(<IslandMapScreen path={path()} {...props} />);
    const drawing = container.querySelector(".island-drawing svg")!;
    expect(drawing.querySelectorAll(".island-tide").length).toBeGreaterThan(1);
    // Shallows, ground and landmark, then the trail's stones and stops.
    expect(drawing.querySelectorAll(".island-art")).toHaveLength(3);
    expect(drawing.querySelectorAll(".island-art path").length).toBeGreaterThan(100);
    expect(drawing.querySelectorAll("clipPath").length).toBeGreaterThan(0);
    // Only the learner's own stop is a button-like disc; the rest are art.
    expect(drawing.querySelectorAll(".island-stop")).toHaveLength(1);
    expect(drawing.querySelector(".island-stop")!.getAttribute("data-state")).toBe("current");
  });

  it("moors the island's boat off its shore till the route is done, but Sri Lanka's always", () => {
    const props = { busy: false, onLesson: vi.fn(), onTalk: vi.fn(), onWord: vi.fn(), wordToday: false, onNews: vi.fn(), newsToday: false };
    const { container, rerender } = render(<IslandMapScreen path={path({ island: 1 })} {...props} />);
    const boat = () => container.querySelector(".island-drawing .island-boat");
    expect(boat()?.getAttribute("data-boat")).toBe("Maldives");
    rerender(<IslandMapScreen path={path({ island: 1, done: true })} {...props} />);
    expect(boat()).toBeNull();
    rerender(<IslandMapScreen path={path({ island: 0, done: true })} {...props} />);
    expect(boat()?.getAttribute("data-boat")).toBe("Sri Lanka");
  });

  it("leads a News talk goal to today's story while Home offers it, as Mobile's goals sheet", () => {
    const onNews = vi.fn();
    const news = path({
      goals: [
        { kind: "words", have: 4, need: 10 },
        { kind: "news", have: 0, need: 1 },
      ],
    });
    const props = { busy: false, onLesson: vi.fn(), onTalk: vi.fn(), onWord: vi.fn(), wordToday: true, onNews };
    const { rerender } = render(<IslandMapScreen path={news} {...props} newsToday={true} />);
    expect(screen.getByText("News talk", { selector: ":not(button)" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "News talk" }));
    expect(onNews).toHaveBeenCalled();
    // Word builder counts towards it too.
    expect(screen.getByText("A News talk or a Word builder talk counts. One of each a day.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Word builder" }));
    expect(props.onWord).toHaveBeenCalled();

    // No story today, as on a laptop that stays offline: Word builder still
    // moves the goal.
    rerender(<IslandMapScreen path={news} {...props} newsToday={false} />);
    expect(screen.queryByRole("button", { name: "News talk" })).toBeNull();
    expect(screen.getByRole("button", { name: "Word builder" })).toBeTruthy();
    const met = path({
      goals: [
        { kind: "words", have: 4, need: 10 },
        { kind: "news", have: 1, need: 1 },
      ],
    });
    rerender(<IslandMapScreen path={met} {...props} newsToday={true} />);
    expect(screen.queryByRole("button", { name: "News talk" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Word builder" })).toBeNull();
  });

  it("keeps Sri Lanka's game grey till the rest is done, then plays it from the map's buttons", () => {
    const words = { kind: "words", have: 10, need: 10 };
    const word = { kind: "word", have: 1, need: 1 };
    const game = { kind: "guess", have: 0, need: 1 };
    const onGuess = vi.fn();
    const onTalk = vi.fn();
    const props = { busy: false, onLesson: vi.fn(), onTalk, onWord: vi.fn(), wordToday: false, onNews: vi.fn(), newsToday: false, onGuess };
    // A stop still to walk: the game waits, grey.
    const walking = path({ goals: [words, word, game] });
    expect([gameOpen(walking), waits(walking, game)]).toEqual([false, true]);
    const { container, rerender } = render(<IslandMapScreen path={walking} {...props} />);
    const row = () => container.querySelector('.island-goal[data-kind="guess"]')!;
    expect(row().textContent).toContain("Guess it");
    expect(row().textContent).toContain("Unlocks when the rest is done.");
    expect(row().querySelector(".goal-tile")).toHaveClass("is-locked");
    expect(row().querySelector(".goal-art--guess")).not.toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Start talking" }));
    expect(onTalk).toHaveBeenCalled();

    // Walked, but a goal short: still waiting.
    const short = path({ walked: 4, part: 0, goals: [{ ...words, have: 9 }, word, game] });
    expect(gameOpen(short)).toBe(false);

    // Walked, every other goal met: the game is open, and the buttons play it.
    const open = path({ walked: 4, part: 0, goals: [words, word, game] });
    expect([gameOpen(open), waits(open, game)]).toEqual([true, false]);
    rerender(<IslandMapScreen path={open} {...props} />);
    expect(row().textContent).toContain("Play one guessing game with Ella.");
    expect(row().querySelector(".goal-tile")).not.toHaveClass("is-locked");
    fireEvent.click(container.querySelector(".island-panel .btn--talk")!);
    expect(container.querySelector(".island-panel .btn--talk")?.textContent).toBe("Play Guess it");
    expect(onGuess).toHaveBeenCalledTimes(1);
    // The stop the learner waits on says so, and plays it too.
    fireEvent.click(container.querySelector(".island-stop .island-go")!);
    expect(onGuess).toHaveBeenCalledTimes(2);
    expect(container.querySelector(".island-stop .island-go")?.getAttribute("aria-label")).toBe("Play Guess it");

    // An island with no game has none to open.
    expect(gameOpen(path({ walked: 4, goals: [words, word] }))).toBe(false);
  });

  it("keeps the Maldives' Word chain grey till the rest is done, then plays it from the map's buttons", () => {
    const words = { kind: "words", have: 25, need: 25 };
    const word = { kind: "word", have: 2, need: 2 };
    const game = { kind: "chain", have: 0, need: 1 };
    const onChain = vi.fn();
    const onGuess = vi.fn();
    const props = { busy: false, onLesson: vi.fn(), onTalk: vi.fn(), onWord: vi.fn(), wordToday: false, onNews: vi.fn(), newsToday: false, onGuess, onChain };
    const walking = path({ island: 1, goals: [words, word, game] });
    expect([gameOpen(walking), waits(walking, game)]).toEqual([false, true]);
    const { container, rerender } = render(<IslandMapScreen path={walking} {...props} />);
    const row = () => container.querySelector('.island-goal[data-kind="chain"]')!;
    expect(row().textContent).toContain("Word chain");
    expect(row().textContent).toContain("Unlocks when the rest is done.");
    expect(row().querySelector(".goal-tile")).toHaveClass("is-locked");
    expect(row().querySelector(".goal-art--chain")).not.toBeNull();

    const open = path({ island: 1, walked: 4, part: 0, goals: [words, word, game] });
    expect([gameOpen(open), waits(open, game)]).toEqual([true, false]);
    rerender(<IslandMapScreen path={open} {...props} />);
    expect(row().textContent).toContain("Play one game of Word chain with Ella.");
    expect(row().querySelector(".goal-tile")).not.toHaveClass("is-locked");
    expect(container.querySelector(".island-panel .btn--talk")?.textContent).toBe("Play Word chain");
    fireEvent.click(container.querySelector(".island-panel .btn--talk")!);
    fireEvent.click(container.querySelector(".island-stop .island-go")!);
    expect(container.querySelector(".island-stop .island-go")?.getAttribute("aria-label")).toBe("Play Word chain");
    expect(onChain).toHaveBeenCalledTimes(2);
    expect(onGuess).not.toHaveBeenCalled();
  });

  it("lists every island, those crossed with what they took", () => {
    const crossed = path({
      island: 1,
      islands: path().islands.map((island, index) =>
        index === 0 ? { ...island, crossed: { talks: 6, lessons: 4, words: 12, minutes: 9 } } : island,
      ),
    });
    render(
      <IslandMapScreen
        path={crossed}
        busy={false}
        onLesson={vi.fn()}
        onTalk={vi.fn()}
        onWord={vi.fn()}
        wordToday={false}
        onNews={vi.fn()}
        newsToday={false}
      />,
    );
    expect(screen.getByRole("heading", { name: "Maldives" })).toBeTruthy();
    expect(screen.getByText("Crossed · 6 talks · 4 lessons · 12 words · 9 min")).toBeTruthy();
    expect(screen.getByText("You are here")).toBeTruthy();
    expect(screen.getAllByText("Ahead")).toHaveLength(15);
  });

  it("the recap says an island was crossed, or a lap of Andaman finished", () => {
    const { rerender } = render(
      <IslandCrossedCard crossing={{ island: 0, name: "Sri Lanka", talks: 1, lessons: 4, words: 10, minutes: 3 }} />,
    );
    expect(screen.getByText("Island crossed!")).toBeTruthy();
    expect(screen.getByText("Sri Lanka", { selector: ".island-crossed__text span" })).toBeTruthy();
    // The island's stamp, earned, in place of its shape.
    expect(screen.getByRole("img", { name: "Earned stamp, Sri Lanka, Indian Ocean" })).toBeTruthy();
    // Without a way to the map, it opens nothing.
    expect(screen.queryByRole("button")).toBeNull();
    rerender(
      <IslandCrossedCard crossing={{ island: 16, name: "Andaman", talks: 6, lessons: 5, words: 10, minutes: 3, lap: 2 }} />,
    );
    expect(screen.getByText("Lap complete!")).toBeTruthy();
    expect(screen.getByText("Andaman · Lap 2")).toBeTruthy();
    // Andaman's first lap crosses it, as any island is crossed.
    rerender(
      <IslandCrossedCard crossing={{ island: 16, name: "Andaman", talks: 6, lessons: 5, words: 10, minutes: 3, lap: 1 }} />,
    );
    expect(screen.getByText("Island crossed!")).toBeTruthy();
    expect(screen.queryByText("Lap complete!")).toBeNull();
    expect(screen.getByText("Andaman · Lap 1")).toBeTruthy();
  });

  it("the sidebar shows the map only where it is switched on", () => {
    const props = {
      active: "home" as const,
      learnerName: "Asha",
      streakDays: 0,
      avatar: DEFAULT_AVATAR,
      onNavigate: vi.fn(),
      onProfile: vi.fn(),
    };
    const { rerender } = render(<Sidebar {...props} />);
    expect(screen.queryByRole("button", { name: "Island map" })).toBeNull();
    rerender(<Sidebar {...props} islandMap />);
    fireEvent.click(screen.getByRole("button", { name: "Island map" }));
    expect(props.onNavigate).toHaveBeenCalledWith("islands");
  });

  it("puts stats in a line", () => {
    expect(islandStatsLine({ talks: 1, lessons: 1, words: 1, minutes: 0 })).toBe("1 talk · 1 lesson · 1 word · 0 min");
  });
});
