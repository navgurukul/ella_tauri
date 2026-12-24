import { act, fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { GoalOnStreak, GoalOptions, StreakGoalSheet, daysLeft, goalSize } from "./StreakGoal";

describe("streak goals, as Mobile shows them", () => {
  it("names each goal by its size, and picks one at a time", () => {
    expect([7, 14, 30, 50, 100, 365].map(goalSize)).toEqual(["Good", "Great", "Amazing", "Brilliant", "Legend", "Champion"]);
    expect(daysLeft(1)).toBe("1 more day");
    expect(daysLeft(3)).toBe("3 more days");
    const onPick = vi.fn();
    render(<GoalOptions choices={[7, 14, 30]} picked={7} onPick={onPick} />);
    const rows = screen.getAllByRole("radio");
    expect(rows.map((row) => row.getAttribute("aria-label"))).toEqual([
      "7 days in a row, Good",
      "14 days in a row, Great",
      "30 days in a row, Amazing",
    ]);
    expect(rows.map((row) => row.getAttribute("aria-checked"))).toEqual(["true", "false", "false"]);
    fireEvent.click(rows[1]);
    expect(onPick).toHaveBeenCalledWith(14);
  });

  it("asks for a goal after a recap, keeps the one picked, and closes", async () => {
    const onSet = vi.fn(async () => undefined);
    const onNotNow = vi.fn();
    const onClose = vi.fn();
    render(
      <StreakGoalSheet standing={{ choices: [7, 14, 30], ask: true }} asked onSet={onSet} onNotNow={onNotNow} onClose={onClose} />,
    );
    expect(screen.getByText("Streak goal")).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Pick a goal" })).toBeInTheDocument();
    expect(screen.getByText("Talk with Ella every day to reach it.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("radio", { name: "14 days in a row, Great" }));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Set my goal" }));
    });
    expect(onSet).toHaveBeenCalledWith(14);
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(onNotNow).not.toHaveBeenCalled();
  });

  it("says when a goal could not be kept, and stays to try again", async () => {
    const onSet = vi.fn().mockRejectedValueOnce(new Error("no")).mockResolvedValueOnce(undefined);
    const onClose = vi.fn();
    render(
      <StreakGoalSheet standing={{ choices: [7, 14, 30], ask: true }} asked onSet={onSet} onNotNow={vi.fn()} onClose={onClose} />,
    );
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Set my goal" }));
    });
    expect(screen.getByRole("alert")).toHaveTextContent("Couldn't save that. Try again.");
    expect(onClose).not.toHaveBeenCalled();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Set my goal" }));
    });
    expect(onSet).toHaveBeenLastCalledWith(7);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("is Not now however else it is closed, once, when it asked; and only closes when the learner opened it", () => {
    for (const close of ["Not now", "Close", "Escape"]) {
      const onNotNow = vi.fn();
      const onClose = vi.fn();
      const view = render(
        <StreakGoalSheet standing={{ choices: [7, 14, 30], ask: true }} asked onSet={vi.fn()} onNotNow={onNotNow} onClose={onClose} />,
      );
      if (close === "Escape") fireEvent.keyDown(window, { key: "Escape" });
      else fireEvent.click(screen.getByRole("button", { name: close }));
      fireEvent.click(screen.getByRole("button", { name: "Not now" }));
      expect(onNotNow).toHaveBeenCalledTimes(1);
      expect(onClose).toHaveBeenCalledTimes(1);
      view.unmount();
    }
    const onNotNow = vi.fn();
    render(<StreakGoalSheet standing={{ choices: [7, 14, 30] }} asked={false} onSet={vi.fn()} onNotNow={onNotNow} onClose={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: "Not now" }));
    expect(onNotNow).not.toHaveBeenCalled();
  });

  it("asks for the next goal once one is reached", () => {
    render(
      <StreakGoalSheet
        standing={{ goal: { days: 7, reached: true }, choices: [14, 30, 50], ask: true }}
        asked
        onSet={vi.fn()}
        onNotNow={vi.fn()}
        onClose={vi.fn()}
      />,
    );
    expect(screen.getByText("Goal reached")).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Pick your next goal" })).toBeInTheDocument();
    expect(screen.getByText("Well done! Keep talking with Ella every day.")).toBeInTheDocument();
    expect(screen.getAllByRole("radio").map((row) => row.textContent)).toEqual(["14 daysGreat", "30 daysAmazing", "50 daysBrilliant"]);
  });

  it("shows the goal that runs on Home's streak card, or offers to pick one", () => {
    const { rerender } = render(<GoalOnStreak standing={{ goal: { days: 7, reached: false } }} days={4} onPick={vi.fn()} />);
    expect(screen.getByTestId("streak-goal")).toHaveTextContent("Your goalDay 4 of 73 more days");
    const onPick = vi.fn();
    rerender(<GoalOnStreak standing={{ choices: [7, 14, 30] }} days={2} onPick={onPick} />);
    fireEvent.click(screen.getByRole("button", { name: "Your goal Pick a goal" }));
    expect(onPick).toHaveBeenCalledTimes(1);
    rerender(<GoalOnStreak standing={{}} days={0} onPick={onPick} />);
    expect(screen.queryByTestId("streak-goal")).toBeNull();
    expect(screen.queryByTestId("streak-goal-pick")).toBeNull();
  });
});
