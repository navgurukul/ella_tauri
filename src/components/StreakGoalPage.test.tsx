import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { FIRST_STREAK_GOALS, StreakGoalPage, flameAt, flameHeight, goalPageChoices, goalPageLine } from "./StreakGoalPage";
import { dropGoalPledge, goalPledge, goalPledgeKey, keepGoalPledge } from "../lib/streakGoalPledge";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

function lessMotion(reduce: boolean) {
  vi.spyOn(window, "matchMedia").mockImplementation(
    (query: string) =>
      ({
        matches: reduce && query.includes("reduce"),
        media: query,
        addEventListener: () => undefined,
        removeEventListener: () => undefined,
      }) as unknown as MediaQueryList,
  );
}

describe("the streak goal page, as Mobile's", () => {
  it("is for a learner with no goal yet, and not after Not now or a talk that turned to support", () => {
    expect(goalPageChoices(undefined)).toBeNull();
    expect(goalPageChoices({})).toEqual(FIRST_STREAK_GOALS);
    expect(goalPageChoices({ choices: [7, 14, 30], ask: true })).toEqual([7, 14, 30]);
    expect(goalPageChoices({ choices: [7, 14, 30] })).toBeNull();
    expect(goalPageChoices({ goal: { days: 7, reached: false } })).toBeNull();
    expect(goalPageChoices({ goal: { days: 7, reached: true }, choices: [14, 30, 50], ask: true })).toBeNull();
  });

  it("says Mobile's line for each goal, its flame orange to pink, a fifth of the page high", () => {
    expect(goalPageLine(7)).toBe("Talk with Ella 7 days in a row. Good!");
    expect(goalPageLine(365)).toBe("Talk with Ella 365 days in a row. Champion!");
    expect(goalPageLine(9)).toBe("Talk with Ella 9 days in a row.");
    expect(flameAt(0)).toEqual({ color: "rgb(255, 122, 0)", core: "rgb(255, 213, 71)" });
    expect(flameAt(1)).toEqual({ color: "rgb(255, 60, 110)", core: "rgb(255, 166, 61)" });
    expect(flameHeight(800)).toEqual({ flame: 168, tight: false });
    expect(flameHeight(1000)).toEqual({ flame: 172, tight: false });
    expect(flameHeight(620)).toEqual({ flame: 130.2, tight: false });
    expect(flameHeight(500)).toEqual({ flame: 50, tight: true });
    expect(flameHeight(300)).toEqual({ flame: 40, tight: true });
  });

  it("picks the first goal, and commits the one picked, once", () => {
    lessMotion(false);
    const done = vi.fn();
    render(<StreakGoalPage choices={[7, 14, 30]} onDone={done} />);
    expect(screen.getByRole("heading", { name: "Commit to a streak goal" })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "7 days in a row, Good" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByTestId("streak-goal-flame")).toHaveAttribute("data-heat", "0.00");

    fireEvent.click(screen.getByRole("radio", { name: "14 days in a row, Great" }));
    expect(screen.getByText("Talk with Ella 14 days in a row. Great!")).toBeInTheDocument();
    expect(screen.getByTestId("streak-goal-flame")).toHaveAttribute("data-heat", "0.50");
    expect(screen.getByTestId("streak-goal-sparks")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Commit to my goal" }));
    expect(done).toHaveBeenCalledWith(14);
    expect(screen.getByRole("button", { name: "Saving…" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Not now" })).toBeDisabled();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(done).toHaveBeenCalledTimes(1);
  });

  it("hands on 0 for Not now, and for Esc, as Android's Back", () => {
    lessMotion(false);
    const later = vi.fn();
    render(<StreakGoalPage choices={[7, 14, 30]} onDone={later} />);
    fireEvent.click(screen.getByRole("button", { name: "Not now" }));
    expect(later).toHaveBeenCalledWith(0);
    cleanup();

    const back = vi.fn();
    render(<StreakGoalPage choices={[7, 14, 30]} onDone={back} />);
    act(() => {
      fireEvent.keyDown(window, { key: "Escape" });
    });
    expect(back).toHaveBeenCalledWith(0);
  });

  it("stands still where the laptop asks for less motion: no sparks, the flame at once as hot as the goal", () => {
    lessMotion(true);
    render(<StreakGoalPage choices={[7, 14, 30]} onDone={() => undefined} />);
    fireEvent.click(screen.getByRole("radio", { name: "30 days in a row, Amazing" }));
    expect(screen.queryByTestId("streak-goal-sparks")).toBeNull();
    const flame = screen.getByTestId("streak-goal-flame");
    expect(flame).toHaveAttribute("data-heat", "1.00");
    expect(flame.querySelector("svg path")).toHaveAttribute("fill", "rgb(255, 60, 110)");
  });
});

describe("the goal kept on the laptop", () => {
  it("is kept by learner, read back in days, and dropped", () => {
    keepGoalPledge("a", 14);
    keepGoalPledge("b", 0);
    expect(goalPledge("a")).toBe(14);
    expect(goalPledge("b")).toBe(0);
    expect(goalPledge("c")).toBeNull();
    window.localStorage.setItem(goalPledgeKey("d"), "soon");
    expect(goalPledge("d")).toBeNull();
    dropGoalPledge("a");
    expect(goalPledge("a")).toBeNull();
    expect(window.localStorage.getItem("ella_streak_goal_pledge_b")).toBe("0");
    window.localStorage.clear();
  });
});
