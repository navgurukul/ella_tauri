import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { CONTINUE_MS, PEAK_MS, PetGrew, grewUp, growingLine, growingTitle } from "./PetGrew";

const TARU_GREW = { animal: "leopard" as const, stage: "young" as const, was: "baby" as const };

function stillMotion(still: boolean) {
  window.matchMedia = vi.fn().mockImplementation((query: string) => ({
    matches: still && query.includes("reduce"),
    media: query,
    addEventListener: () => {},
    removeEventListener: () => {},
  }));
}

describe("the pet growing", () => {
  afterEach(() => {
    vi.useRealTimers();
    document.getElementById("root")?.remove();
  });

  it("says what grew, into what, and why", () => {
    expect(growingTitle(TARU_GREW)).toBe("Taru grew!");
    expect(growingTitle({ ...TARU_GREW, stage: "grown", was: "young" })).toBe("Taru is all grown up!");
    expect(growingTitle({ ...TARU_GREW, animal: "dodo", away: 2 })).toBe("Pip grew while you were away!");
    expect(growingLine(TARU_GREW)).toBe("You finished a step, so Taru grew.");
    expect(growingLine({ ...TARU_GREW, away: 1 })).toBe("Every step you finish helps all your friends grow.");
    expect(grewUp(TARU_GREW)).toBe(true);
    expect(grewUp({ stage: "young", was: "young" })).toBe(false);
  });

  it("flickers between its sizes, grows at its peak, proud, and Continue closes it once", () => {
    stillMotion(false);
    vi.useFakeTimers();
    const root = document.createElement("div");
    root.id = "root";
    document.body.append(root);
    const onDone = vi.fn();
    render(<PetGrew growing={TARU_GREW} wears={{ head: "cap" }} onDone={onDone} />);
    const party = screen.getByRole("dialog", { name: "Taru grew!" });
    expect(root).toHaveAttribute("inert");
    const figure = () => party.querySelector(".pet-grew__pet")!;
    expect(figure()).toHaveAttribute("data-stage", "baby");
    expect(figure()).toHaveAttribute("data-face", "happy");
    act(() => vi.advanceTimersByTime(1000));
    expect(figure()).toHaveAttribute("data-face", "excited");
    act(() => vi.advanceTimersByTime(600));
    expect(figure()).toHaveAttribute("data-stage", "young");
    act(() => vi.advanceTimersByTime(160));
    expect(figure()).toHaveAttribute("data-stage", "baby");
    expect(party).not.toHaveClass("is-grown");
    act(() => vi.advanceTimersByTime(PEAK_MS - 1760));
    expect(party).toHaveClass("is-grown");
    expect(figure()).toHaveAttribute("data-stage", "young");
    expect(figure()).toHaveAttribute("data-face", "proud");
    expect(screen.getByTestId("pet-grew-stage")).toHaveTextContent("Young leopard");
    // It wears what it was dressed in.
    expect(figure().innerHTML).toContain("wear-head\">");
    const go = party.querySelector<HTMLButtonElement>(".pet-grew__continue")!;
    expect(go).toHaveAttribute("aria-hidden", "true");
    expect(go).toHaveAttribute("tabindex", "-1");
    act(() => vi.advanceTimersByTime(CONTINUE_MS - PEAK_MS));
    expect(go).toHaveAttribute("tabindex", "0");
    expect(go).not.toHaveAttribute("aria-hidden");
    expect(go).toHaveFocus();
    fireEvent.click(go);
    fireEvent.click(go);
    expect(onDone).toHaveBeenCalledTimes(1);
  });

  it("shows how it ends at once with reduced motion, without the confetti", () => {
    stillMotion(true);
    render(<PetGrew growing={{ ...TARU_GREW, stage: "grown", was: "young" }} onDone={() => {}} />);
    const party = screen.getByRole("dialog", { name: "Taru is all grown up!" });
    expect(party).toHaveClass("is-grown", "is-still");
    expect(party.querySelector(".pet-grew__pet")).toHaveAttribute("data-stage", "grown");
    expect(party.querySelector(".pet-grew__confetti")).toBeNull();
    expect(screen.getByRole("button", { name: "Continue" })).toHaveFocus();
  });
});
