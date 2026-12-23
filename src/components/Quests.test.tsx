import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  ChestCelebration,
  IslandChestTile,
  QuestsBadge,
  QuestsSheet,
  nextChestAt,
  nextChestShort,
  nextChestWords,
  questsWords,
  recapQuestsHeadline,
  recapQuestsLine,
  RecapQuestsTile,
} from "./Quests";
import type { ChestOpened, DailyQuests, QuestKind, QuestsAfterTalk } from "../types";

/** A day's quests as the backend sends them: one talk, 20 XP, today's word. */
function quests(over: Partial<DailyQuests> = {}): DailyQuests {
  return {
    day: "2026-12-22",
    quests: [
      { kind: "talks", need: 1, title: "Have a talk", have: 1, done: true },
      { kind: "xp", need: 20, title: "Earn 20 XP", have: 8, done: false },
      { kind: "word", need: 1, title: "Do today's word", have: 0, done: false },
    ],
    chest: { state: "locked" },
    ...over,
  };
}

const ALL_DONE = quests().quests.map((quest) => ({ ...quest, have: quest.need, done: true }));

afterEach(() => vi.useRealTimers());

describe("the next chest", () => {
  it("comes at the laptop's midnight after the quests' day", () => {
    expect(nextChestAt("2026-12-22")).toEqual(new Date(2026, 11, 23));
    expect(nextChestAt("2026-12-31")).toEqual(new Date(2027, 0, 1));
    expect(nextChestAt("today")).toBeNull();
  });

  it("is said in hours, and in minutes in the last hour, as Mobile says it", () => {
    expect(nextChestShort(5 * 3_600_000 + 59 * 60_000)).toBe("5h");
    expect(nextChestShort(45 * 60_000 + 30_000)).toBe("45m");
    expect(nextChestShort(10_000)).toBe("1m");
    expect(nextChestWords(5 * 3_600_000)).toBe("5 hours");
    expect(nextChestWords(3_600_000)).toBe("1 hour");
    expect(nextChestWords(45 * 60_000)).toBe("45 minutes");
    expect(nextChestWords(60_000)).toBe("1 minute");
  });
});

describe("the quests' words", () => {
  it("name the next quest to do, with how far along it is", () => {
    expect(questsWords(quests())).toEqual(["Today's quests", "Earn 20 XP · 8 of 20"]);
  });

  it("say a ready chest is to be opened, and an open one what it held and when the next comes", () => {
    expect(questsWords(quests({ quests: ALL_DONE, chest: { state: "ready" } }))).toEqual([
      "Your chest is ready!",
      "All three done. Click to open it!",
    ]);
    const open = quests({ quests: ALL_DONE, chest: { state: "open", shells: 14 } });
    expect(questsWords(open, 5 * 3_600_000, true)).toEqual(["Quests done for today", "+14 shells. New chest in 5h."]);
    expect(questsWords(open, null)[1]).toBe("+14 shells. New quests tomorrow.");
  });
});

describe("QuestsBadge", () => {
  it("shows a dot for each quest, ticked once done, and opens the sheet", () => {
    const onTap = vi.fn();
    render(<QuestsBadge quests={quests()} onTap={onTap} />);
    const badge = screen.getByTestId("quests-badge");
    expect(badge).toHaveAccessibleName("Today's quests. Earn 20 XP · 8 of 20");
    expect(badge.querySelectorAll(".quest-pip")).toHaveLength(3);
    expect(badge.querySelectorAll(".quest-pip.is-done")).toHaveLength(1);
    fireEvent.click(badge);
    expect(onTap).toHaveBeenCalledTimes(1);
  });

  it("stands alone and bigger once the chest is ready, and open says how long until the next", () => {
    const { rerender } = render(<QuestsBadge quests={quests({ quests: ALL_DONE, chest: { state: "ready" } })} onTap={() => {}} />);
    const badge = screen.getByTestId("quests-badge");
    expect(badge).toHaveClass("is-ready");
    expect(badge.querySelector(".quest-pips")).toBeNull();
    expect(badge.querySelector("svg")).toHaveAttribute("width", "56");

    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date(2026, 11, 22, 18, 30));
    rerender(<QuestsBadge quests={quests({ quests: ALL_DONE, chest: { state: "open", shells: 12 } })} onTap={() => {}} />);
    expect(badge).toHaveTextContent("5h");
    expect(badge).toHaveAccessibleName("Quests done for today. +12 shells. New chest in 5 hours.");
  });
});

describe("QuestsSheet", () => {
  function sheet(over: Partial<DailyQuests> = {}, onMode: (kind: QuestKind) => (() => void) | undefined = () => undefined) {
    const props = { onClose: vi.fn(), onStart: vi.fn(), onOpenChest: vi.fn(), onMode };
    render(<QuestsSheet quests={quests(over)} {...props} />);
    return props;
  }

  it("lists each quest with how far along it is, and starts a talk", () => {
    const props = sheet();
    expect(screen.getByRole("dialog", { name: "Today's quests" })).toBeInTheDocument();
    expect(screen.getByText("Do all three today to open the chest.")).toBeInTheDocument();
    expect(screen.getByTestId("quest-row-talks")).toHaveTextContent("Done");
    expect(screen.getByTestId("quest-row-xp")).toHaveTextContent("8 of 20");
    fireEvent.click(screen.getByRole("button", { name: "Start talking" }));
    expect(props.onStart).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("button", { name: "Open the chest" })).not.toBeInTheDocument();
  });

  it("leads a quest still to do to the mode that does it, when Home offers it", () => {
    const word = vi.fn();
    const onMode = vi.fn((kind: QuestKind) => (kind === "word" ? word : undefined));
    sheet({}, onMode);
    expect(onMode).not.toHaveBeenCalledWith("talks");
    expect(screen.queryByRole("button", { name: /Earn 20 XP/ })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Do today's word: 0 of 1" }));
    expect(word).toHaveBeenCalledTimes(1);
  });

  it("opens a ready chest from its button or from the chest itself", () => {
    const props = sheet({ quests: ALL_DONE, chest: { state: "ready" } });
    expect(screen.queryByRole("button", { name: "Start talking" })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Open the chest" }));
    fireEvent.click(screen.getByRole("button", { name: "Open your chest" }));
    expect(props.onOpenChest).toHaveBeenCalledTimes(2);
  });

  it("says what an open chest held, and when the next comes", () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date(2026, 11, 22, 23, 15));
    sheet({ quests: ALL_DONE, chest: { state: "open", shells: 17 } });
    expect(screen.getByText("All three done. You got 17 shells.")).toBeInTheDocument();
    expect(screen.getByTestId("quests-next-chest")).toHaveTextContent("New chest in 45 minutes");
  });
});

describe("ChestCelebration", () => {
  it("rattles the chest until it is open, then counts up what it held, and Collect closes it", async () => {
    vi.useFakeTimers();
    let open: (opened: ChestOpened) => void = () => {};
    const opening = new Promise<ChestOpened | null>((resolve) => (open = resolve));
    const onDone = vi.fn();
    render(<ChestCelebration opening={opening} onDone={onDone} />);
    const stage = screen.getByTestId("chest-celebration");
    expect(stage).toHaveClass("is-rattling");

    await act(async () => open({ shells: 14, total: 44 }));
    expect(stage).toHaveClass("is-rattling"); // the rattle has its time first
    await act(async () => vi.advanceTimersByTime(1100));
    expect(stage).toHaveClass("is-open");
    expect(screen.getByText("Chest opened!")).toBeInTheDocument();
    await act(async () => vi.advanceTimersByTime(1100));
    expect(stage).toHaveTextContent("+14");
    fireEvent.click(screen.getByRole("button", { name: "Collect" }));
    expect(onDone).toHaveBeenCalledTimes(1);
  });

  it("leaves the app behind it inert while it is up, and gives focus back after", () => {
    const root = document.createElement("div");
    root.id = "root";
    const badge = document.createElement("button");
    badge.textContent = "Today's quests";
    root.append(badge);
    document.body.append(root);
    badge.focus();
    const { unmount } = render(<ChestCelebration opening={new Promise(() => {})} onDone={vi.fn()} />);
    // No key reaches the badge, so it cannot open the sheet beneath.
    expect(root).toHaveAttribute("inert");
    expect(screen.getByTestId("chest-celebration")).toHaveFocus();
    unmount();
    expect(root).not.toHaveAttribute("inert");
    expect(badge).toHaveFocus();
    root.remove();
  });

  it("goes at once when the chest could not be opened", async () => {
    vi.useFakeTimers();
    const onDone = vi.fn();
    render(<ChestCelebration opening={Promise.resolve(null)} onDone={onDone} />);
    await act(async () => vi.advanceTimersByTime(1100));
    expect(onDone).toHaveBeenCalledTimes(1);
    expect(screen.queryByText("Chest opened!")).not.toBeInTheDocument();
  });
});

describe("the recap's quests", () => {
  function after(finished: QuestsAfterTalk["finished"], over: Partial<DailyQuests> = {}): QuestsAfterTalk {
    return { ...quests(over), finished };
  }

  it("say what the talk did, as Mobile's card does", () => {
    expect(recapQuestsHeadline(after(["talks"]))).toBe("Quest done!");
    expect(recapQuestsLine(after(["talks"]))).toBe("1 of 3 done today.");
    const two = quests().quests.map((quest, k) => (k < 2 ? { ...quest, have: quest.need, done: true } : quest));
    expect(recapQuestsHeadline(after(["talks", "xp"], { quests: two }))).toBe("Quests done!");
    expect(recapQuestsLine(after(["talks", "xp"], { quests: two }))).toBe("One more for the chest!");
    const all = after(["word"], { quests: ALL_DONE, chest: { state: "ready" } });
    expect(recapQuestsHeadline(all)).toBe("All quests done!");
    expect(recapQuestsLine(all)).toBe("Your chest is waiting on Home.");
  });

  it("tick the quest the talk did in green, the others done or still to do", () => {
    render(<RecapQuestsTile quests={after(["talks"])} />);
    const tile = screen.getByRole("region", { name: "Today's quests" });
    expect(tile).toHaveTextContent("Quest done!");
    expect(screen.getByTestId("recap-quest-talks")).toHaveClass("is-just-done");
    expect(screen.getByTestId("recap-quest-talks")).toHaveAccessibleName("Have a talk: done just now");
    expect(screen.getByTestId("recap-quest-xp")).toHaveAccessibleName("Earn 20 XP: 8 of 20");
    expect(screen.getByTestId("recap-quest-xp")).not.toHaveClass("is-just-done");
  });
});

describe("IslandChestTile", () => {
  const crossing = { island: 0, name: "Sri Lanka", talks: 12, lessons: 6, words: 140, minutes: 55 };

  it("opens once clicked, out come the stamp and the shells with the bonus", () => {
    render(<IslandChestTile crossing={{ ...crossing, chest: { shells: 30, bonus: 4 } }} />);
    const tile = screen.getByTestId("recap-island-chest");
    expect(tile).toHaveAccessibleName("Island chest. Click to open it.");
    expect(tile).toHaveTextContent("Click to open it!");
    expect(screen.queryByTestId("recap-island-chest-shells")).not.toBeInTheDocument();
    fireEvent.click(tile);
    expect(tile).toHaveAccessibleName("Island chest, opened: the Sri Lanka stamp, 34 shells");
    expect(screen.getByTestId("recap-island-chest-stamp")).toHaveTextContent("Stamp");
    expect(screen.getByTestId("recap-island-chest-shells")).toHaveTextContent("+34shells");
  });

  it("hands over the island's souvenir last, for a learner with a pet", () => {
    render(
      <IslandChestTile
        crossing={{ ...crossing, chest: { shells: 30, bonus: 0, souvenir: { id: "tea", name: "Tea leaves" } } }}
      />,
    );
    const tile = screen.getByTestId("recap-island-chest");
    fireEvent.click(tile);
    expect(tile).toHaveAccessibleName("Island chest, opened: the Sri Lanka stamp, 30 shells, and Tea leaves");
    const souvenir = screen.getByTestId("recap-island-chest-souvenir");
    expect(souvenir).toHaveTextContent("Tea leaves");
    expect(souvenir.querySelector('svg[data-thing="tea"]')).not.toBeNull();
  });

  it("is not there for a crossing with no chest, a lap after the first", () => {
    const { container } = render(<IslandChestTile crossing={{ ...crossing, lap: 2 }} />);
    expect(container).toBeEmptyDOMElement();
  });
});
