import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SummaryScreen, recapShowsCrossing } from "./SummaryScreen";
import { bridge } from "../lib/bridge";
import { dayKey } from "../lib/days";
import type { Assessment, ChoreRecap, LearnerBadge, LearnerProgress, SessionSummary, Standing } from "../types";

/** A badge a talk has just earned, as `newlyEarned` reads it. */
function earnedBadge(id: string, name: string): LearnerBadge {
  return {
    id,
    name,
    level: null,
    color: "#FF7A00",
    glyph: "flame",
    how: "",
    where: "",
    place: "",
    line: "",
    partner: null,
    minutes: null,
    start: { kind: "topic", topicId: null },
    earned: true,
    earnedOn: "2026-09-25",
    locked: false,
    tries: 0,
    goal: null,
  };
}

const standing: Standing = {
  level_number: 3,
  level_count: 6,
  level_name: "Finding My Voice",
  step: 2,
  step_count: 5,
  step_title: "Talking about my day",
  percent: 30,
  placed: true,
};

const nothingYet: LearnerProgress = {
  days: [],
  talks_finished: 0,
  answers: 0,
  finished_topics: [],
  chores_met: [],
  talks: [],
  spoken_ms: 0,
  spoken_answers: 0,
};

function summaryOf(overrides: Partial<SessionSummary> = {}): SessionSummary {
  return {
    session_id: "talk-1",
    topic_label: "Welcoming campus visitors",
    turns: 4,
    headline: "You kept that conversation going",
    encouragement: "",
    short: false,
    chore: null,
    ...overrides,
  };
}

function assessed(overrides: Partial<Assessment> = {}): Assessment {
  return {
    session_id: "talk-1",
    kind: "talk",
    standing,
    advanced: null,
    skills: [
      { label: "Greeting", count: 4 },
      { label: "Directions", count: 1 },
    ],
    scored: true,
    notes: {
      went_well: ["Warm greeting", "Gave reasons"],
      fix: { said: "Myself Aarav", better: "I'm Aarav" },
      checked: true,
    },
    ...overrides,
  };
}

const stall: ChoreRecap = {
  chore_id: "market-cloth-price",
  character_id: "stall-owner",
  unit: "Rs",
  direction: "down",
  target: 400,
  figure: 380,
  agreed: true,
  met: true,
  times_met: 1,
  last_line: "Okay, okay. Rs 380, final!",
};

function renderRecap(props: Partial<Parameters<typeof SummaryScreen>[0]> = {}) {
  const handlers = {
    onRetry: vi.fn(),
    onCelebrated: vi.fn(),
    onDone: vi.fn(),
    onTryAgain: vi.fn(),
    onLevels: vi.fn(),
  };
  const view = render(
    <SummaryScreen
      summary={summaryOf()}
      assessment={null}
      assessError={null}
      before={nothingYet}
      learnerName="Aarav Sharma"
      standing={standing}
      nextTopic="Sunday vegetable run"
      {...handlers}
      {...props}
    />,
  );
  return { ...view, ...handlers };
}

/** The learner's figures with a talk on each of the `count` days before
 * today, and none today yet. */
function talkedDaysBefore(count: number): LearnerProgress {
  const days = Array.from({ length: count }, (_, k) => {
    const day = new Date();
    day.setDate(day.getDate() - (k + 1));
    return { day: dayKey(day), talks: 1, answers: 3, spoken_ms: 60_000 };
  });
  return { ...nothingYet, days, talks_finished: count };
}

describe("the recap's streak goal, as Mobile's", () => {
  it("says the goal this talk reached, on the day it made count", () => {
    renderRecap({ before: talkedDaysBefore(6), streakGoal: { goal: { days: 7, reached: true }, choices: [14, 30, 50], ask: true } });
    expect(screen.getByRole("region", { name: "Streak" })).toHaveTextContent("7 day streak. Goal reached!");
    expect(screen.getByText("Day 8")).toBeInTheDocument();
  });

  it("counts tomorrow towards the goal that runs, and says nothing reached", () => {
    renderRecap({ before: talkedDaysBefore(3), streakGoal: { goal: { days: 7, reached: false } } });
    expect(screen.getByRole("region", { name: "Streak" })).not.toHaveTextContent("Goal reached!");
    expect(screen.getByText("Day 5 of 7")).toBeInTheDocument();
  });

  it("says no goal reached by a talk on a day already counted, nor one with none", () => {
    const today = talkedDaysBefore(6);
    today.days.unshift({ day: dayKey(new Date()), talks: 1, answers: 3, spoken_ms: 60_000 });
    const { unmount } = renderRecap({ before: today, streakGoal: { goal: { days: 7, reached: true } } });
    expect(screen.getByRole("region", { name: "Streak" })).not.toHaveTextContent("Goal reached!");
    unmount();
    renderRecap({ before: talkedDaysBefore(3) });
    expect(screen.getByText("Day 5")).toBeInTheDocument();
  });
});

describe("the recap", () => {
  afterEach(() => {
    delete (bridge as { speakFix?: unknown }).speakFix;
  });

  it("holds a place for every note while Ella looks back, then fills them in", () => {
    const { rerender, onDone, onTryAgain, onRetry, onCelebrated, onLevels } = renderRecap();
    expect(screen.getByRole("heading", { name: "Nice talking, Aarav!" })).toBeInTheDocument();
    expect(screen.getAllByRole("status", { name: "Ella is looking back over your talk…" })).toHaveLength(3);

    rerender(
      <SummaryScreen
        summary={summaryOf()}
        assessment={assessed()}
        assessError={null}
        before={nothingYet}
        learnerName="Aarav Sharma"
        standing={standing}
        nextTopic="Sunday vegetable run"
        {...{ onDone, onTryAgain, onRetry, onCelebrated, onLevels }}
      />,
    );
    expect(screen.queryByRole("status", { name: "Ella is looking back over your talk…" })).not.toBeInTheDocument();
    const well = screen.getByRole("region", { name: "Went well" });
    expect(well).toHaveTextContent("Warm greeting");
    expect(well).toHaveTextContent("Gave reasons");
    expect(well).not.toHaveTextContent("Nothing to fix");
    const fix = screen.getByRole("region", { name: "One fix" });
    expect(fix).toHaveTextContent("You said: Myself Aarav");
    expect(fix).toHaveTextContent("Better: I'm Aarav");
    expect(screen.getByLabelText("Greeting: 4 talks")).toBeInTheDocument();
    expect(screen.getByLabelText("Directions: first time")).toBeInTheDocument();
    // Three notes and the streak.
    expect(document.querySelector(".recap__tiles")?.getAttribute("style")).toContain("--columns: 4");
    expect(onCelebrated).not.toHaveBeenCalled();
  });

  it("shows what went well at once, the skills once scored, and the fix once looked for", () => {
    const summary = summaryOf({ went_well: ["Warm greeting", "Gave reasons"] });
    const { rerender, onDone, onTryAgain, onRetry, onCelebrated, onLevels } = renderRecap({ summary });
    const recap = (props: Partial<Parameters<typeof SummaryScreen>[0]>) => (
      <SummaryScreen
        summary={summary}
        assessment={null}
        assessError={null}
        before={nothingYet}
        learnerName="Aarav Sharma"
        standing={standing}
        nextTopic="Sunday vegetable run"
        {...{ onDone, onTryAgain, onRetry, onCelebrated, onLevels }}
        {...props}
      />
    );
    const waiting = () => screen.queryAllByRole("status", { name: "Ella is looking back over your talk…" });

    // Read off the learner's words as the talk closed: no model needed.
    const well = screen.getByRole("region", { name: "Went well" });
    expect(well).toHaveTextContent("Warm greeting");
    expect(well).toHaveTextContent("Gave reasons");
    expect(waiting()).toHaveLength(2);

    // Scored: the skills are in, and the fix keeps its place, still waiting.
    const scored = assessed({ notes: { went_well: ["Warm greeting", "Gave reasons"], fix: null, checked: false } });
    rerender(recap({ assessment: scored, fixPending: true }));
    expect(screen.getByLabelText("Greeting: 4 talks")).toBeInTheDocument();
    expect(waiting()).toHaveLength(1);
    expect(screen.getByRole("region", { name: "One fix" })).toContainElement(waiting()[0]);
    expect(screen.getByRole("region", { name: "Went well" })).not.toHaveTextContent("Nothing to fix");

    rerender(recap({ assessment: assessed() }));
    expect(waiting()).toHaveLength(0);
    expect(screen.getByRole("region", { name: "One fix" })).toHaveTextContent("Better: I'm Aarav");

    // Or the model looked and found nothing: the fix gives up its place.
    rerender(recap({ assessment: assessed({ notes: { went_well: ["Warm greeting", "Gave reasons"], fix: null, checked: true } }) }));
    expect(screen.queryByRole("region", { name: "One fix" })).not.toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Went well" })).toHaveTextContent("Nothing to fix");
  });

  it("says there was nothing to fix only when a model looked", () => {
    renderRecap({ assessment: assessed({ notes: { went_well: ["Gave reasons", "Full sentences"], fix: null, checked: true } }) });
    expect(screen.getByRole("region", { name: "Went well" })).toHaveTextContent("Nothing to fix");
    expect(screen.queryByRole("region", { name: "One fix" })).not.toBeInTheDocument();
  });

  it("says the better line in Ella's own voice when she can", async () => {
    const speakFix = vi.fn().mockResolvedValue({ audio: null, speech_words: [], streamed_segments: 0 });
    (bridge as { speakFix?: unknown }).speakFix = speakFix;
    renderRecap({ assessment: assessed() });
    fireEvent.click(screen.getByRole("button", { name: "Hear it" }));
    await waitFor(() => expect(speakFix).toHaveBeenCalledWith("talk-1", 0));
    expect(screen.queryByRole("button", { name: "Next fix" })).not.toBeInTheDocument();
  });

  it("turns over up to three fixes, the best first, and says the one shown", async () => {
    const speakFix = vi.fn().mockResolvedValue({ audio: null, speech_words: [], streamed_segments: 0 });
    (bridge as { speakFix?: unknown }).speakFix = speakFix;
    renderRecap({
      assessment: assessed({
        notes: {
          went_well: ["Warm greeting", "Gave reasons"],
          fix: { said: "Myself Aarav", better: "I'm Aarav" },
          more_fixes: [
            { said: "Yesterday I go to market", better: "Yesterday I went to market" },
            { said: "We plays cricket", better: "We play cricket" },
          ],
          checked: true,
        },
      }),
    });
    const fixes = screen.getByRole("region", { name: "Three fixes" });
    expect(fixes).toHaveTextContent("Better: I'm Aarav");
    expect(fixes).toHaveTextContent("1 of 3");
    expect(screen.getByRole("button", { name: "Previous fix" })).toBeDisabled();

    fireEvent.click(screen.getByRole("button", { name: "Next fix" }));
    expect(fixes).toHaveTextContent("You said: Yesterday I go to market");
    expect(fixes).toHaveTextContent("Better: Yesterday I went to market");
    expect(fixes).toHaveTextContent("2 of 3");
    fireEvent.click(screen.getByRole("button", { name: "Hear it" }));
    await waitFor(() => expect(speakFix).toHaveBeenCalledWith("talk-1", 1));

    fireEvent.click(screen.getByRole("button", { name: "Next fix" }));
    expect(fixes).toHaveTextContent("Better: We play cricket");
    expect(screen.getByRole("button", { name: "Next fix" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "Previous fix" }));
    expect(fixes).toHaveTextContent("2 of 3");
  });

  it("keys today's block and, when a bar has them, the talks before", () => {
    const { rerender, onDone, onTryAgain, onRetry, onCelebrated, onLevels } = renderRecap({ assessment: assessed() });
    const key = () => document.querySelector(".recap-skills__key");
    expect(key()).toHaveTextContent("Today");
    expect(key()).toHaveTextContent("Before");

    rerender(
      <SummaryScreen
        summary={summaryOf()}
        assessment={assessed({ skills: [{ label: "Directions", count: 1 }] })}
        assessError={null}
        before={nothingYet}
        learnerName="Aarav Sharma"
        standing={standing}
        nextTopic="Sunday vegetable run"
        {...{ onDone, onTryAgain, onRetry, onCelebrated, onLevels }}
      />,
    );
    expect(key()).toHaveTextContent("Today");
    expect(key()).not.toHaveTextContent("Before");
  });

  it("suggests the skill the talk aimed at when it counted none", () => {
    const aim = { label: "Used to", text: "I can use ‘used to’ to talk about past habits." };
    const { rerender, onDone, onTryAgain, onRetry, onCelebrated, onLevels } = renderRecap({
      assessment: assessed({ skills: [], aim }),
    });
    const tryNext = screen.getByRole("region", { name: "Try next time" });
    expect(tryNext).toHaveTextContent("Used to");
    expect(tryNext).toHaveTextContent("I can use ‘used to’ to talk about past habits.");
    expect(screen.queryByRole("region", { name: "Skills grew" })).not.toBeInTheDocument();
    // Three notes and the streak.
    expect(document.querySelector(".recap__tiles")?.getAttribute("style")).toContain("--columns: 4");

    const recap = (assessment: Assessment) => (
      <SummaryScreen
        summary={summaryOf()}
        assessment={assessment}
        assessError={null}
        before={nothingYet}
        learnerName="Aarav Sharma"
        standing={standing}
        nextTopic="Sunday vegetable run"
        {...{ onDone, onTryAgain, onRetry, onCelebrated, onLevels }}
      />
    );
    // Nothing judged the talk, so nothing was missed: no suggestion.
    rerender(recap(assessed({ skills: [], aim, scored: false })));
    expect(screen.queryByRole("region", { name: "Try next time" })).not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Skills grew" })).not.toBeInTheDocument();

    // Skills that grew are shown as ever, aim or not.
    rerender(recap(assessed({ aim })));
    expect(screen.getByRole("region", { name: "Skills grew" })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Try next time" })).not.toBeInTheDocument();
  });

  it("offers to try again when the talk could not be read, and still counts the streak", () => {
    const { onRetry } = renderRecap({
      assessError: "Ella could not look back over this talk just now. Try again in a moment.",
    });
    expect(screen.getByRole("alert")).toHaveTextContent("could not look back over this talk");
    expect(screen.getByRole("alert")).toHaveTextContent("Your streak still counts.");
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(onRetry).toHaveBeenCalledOnce();
    expect(screen.getByRole("region", { name: "Streak" })).toHaveTextContent("1 day streak");
  });

  it("celebrates moving on and opens the level map from there and from the footer", () => {
    const { onLevels, onCelebrated } = renderRecap({ assessment: assessed({ advanced: "step" }) });
    expect(onCelebrated).toHaveBeenCalledOnce();
    fireEvent.click(screen.getByRole("button", { name: /Step complete!/ }));
    fireEvent.click(
      screen.getByRole("button", { name: "Level 3: Finding My Voice, Step 2 of 5. See all levels" }),
    );
    expect(onLevels).toHaveBeenCalledTimes(2);
  });

  it("shows a goal met, and the badge it earned for the first time", () => {
    const { onDone } = renderRecap({ summary: summaryOf({ chore: stall }), assessment: assessed() });
    expect(screen.getByRole("heading", { name: "Goal met!" })).toBeInTheDocument();
    expect(screen.getByText("Bippo · STALL PRICE")).toBeInTheDocument();
    const goals = screen.getByRole("list", { name: "Your goal" });
    expect(goals).toHaveTextContent("Rs 400 or less (done)");
    expect(goals).toHaveTextContent("He agrees (done)");
    expect(screen.getByText("New badge")).toBeInTheDocument();
    expect(screen.getByText("Bargainer")).toBeInTheDocument();
    expect(screen.getByText("Okay, okay. Rs 380, final!")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Try again" })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(onDone).toHaveBeenCalledOnce();
  });

  it("says an island was crossed in a talk's band, beside the step it finished, and opens the map", () => {
    const onIslands = vi.fn();
    renderRecap({
      assessment: assessed({ advanced: "step" }),
      crossing: { island: 0, name: "Sri Lanka", talks: 12, lessons: 6, words: 140, minutes: 55 },
      onIslands,
    });
    const band = document.querySelector(".recap-band--talk") as HTMLElement;
    const pill = within(band).getByTestId("island-crossed");
    expect(within(band).getByText("Step complete!")).toBeInTheDocument();
    expect(pill).toHaveTextContent("Island crossed!");
    expect(pill).toHaveTextContent("Sri Lanka");
    // Right after "Step complete!", which is how the styles know to fit both.
    expect(band.querySelector(".recap-moved + .island-crossed")).toBe(pill);
    // Under the band, the tiles keep their room.
    expect(band.nextElementSibling).toHaveClass("recap__tiles");
    fireEvent.click(within(pill).getByText("See the map"));
    expect(onIslands).toHaveBeenCalledOnce();
  });

  it("leaves an island crossed out of a role's band, which has no room for it", () => {
    renderRecap({
      summary: summaryOf({ chore: stall }),
      assessment: assessed({ advanced: "step" }),
      crossing: { island: 0, name: "Sri Lanka", talks: 12, lessons: 6, words: 140, minutes: 55 },
      onIslands: vi.fn(),
    });
    expect(screen.getByRole("heading", { name: "Goal met!" })).toBeInTheDocument();
    expect(screen.queryByTestId("island-crossed")).not.toBeInTheDocument();
    expect(recapShowsCrossing(summaryOf({ chore: stall }))).toBe(false);
    expect(recapShowsCrossing(summaryOf())).toBe(true);
  });

  it("counts a goal met again", () => {
    renderRecap({ summary: summaryOf({ chore: { ...stall, times_met: 3 } }) });
    expect(screen.getByText("Earned again")).toBeInTheDocument();
    expect(screen.getByText("×3")).toBeInTheDocument();
  });

  it("says what a missed goal needed, and offers the chore again", () => {
    const { onTryAgain } = renderRecap({
      summary: summaryOf({ chore: { ...stall, figure: 450, met: false, times_met: 0, last_line: "Rs 450. Last price!" } }),
    });
    expect(screen.getByRole("heading", { name: "So close!" })).toBeInTheDocument();
    expect(screen.getByRole("list", { name: "Your goal" })).toHaveTextContent("Rs 400 or less (not this time)");
    expect(screen.getByText("Get it to Rs 400 or less to earn this badge.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(onTryAgain).toHaveBeenCalledWith("market-cloth-price");
  });

  it("gives the deposit its own badge, by the name the profile lists it under", () => {
    renderRecap({
      summary: summaryOf({
        chore: { ...stall, chore_id: "deposit-refund", character_id: "landlord", direction: "up", target: 3500, figure: 3600 },
      }),
    });
    expect(screen.getByText("Grumble · DEPOSIT")).toBeInTheDocument();
    expect(screen.getByRole("list", { name: "Your goal" })).toHaveTextContent("Rs 3500 or more (done)");
    expect(screen.getByText("New badge")).toBeInTheDocument();
    expect(screen.getByText("Deposit back")).toBeInTheDocument();
  });

  it("thanks nobody for a talk with nothing said in it", () => {
    renderRecap({ summary: summaryOf({ turns: 0, short: true }) });
    expect(screen.getByRole("heading", { name: "Next time, Aarav!" })).toBeInTheDocument();
    expect(screen.getByText("Say a few words next time and it counts.")).toBeInTheDocument();
    const run = screen.getByRole("region", { name: "Streak" });
    expect(run).toHaveTextContent("0 day streak");
    // Tomorrow is not the next day of a streak today has not counted for.
    expect(document.querySelector(".recap-next")).not.toHaveTextContent("Day");
  });
});

describe("News talk's recap", () => {
  it("holds no place for skills while its notes come, since it is never scored", () => {
    const summary = summaryOf({ topic_label: "News talk", went_well: ["Said what you think"], unscored: true });
    renderRecap({ summary });
    expect(screen.getByRole("region", { name: "Went well" })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Skills grew" })).not.toBeInTheDocument();
  });
});

describe("Guess it's recap", () => {
  const CARD = {
    headline: "Ella got your raincoat in 8 questions.",
    games: [{ game: "ella" as const, result: "got" as const, word: "raincoat", asked: 8 }],
    words: ["soft", "long"],
  };
  const SRI_LANKA = { island: 0, name: "Sri Lanka", talks: 18, lessons: 5, words: 1837, minutes: 60 };

  it("leads with the game in a line and the words the learner used, and holds no place for skills", () => {
    renderRecap({ summary: summaryOf({ topic_label: "Guess it", unscored: true, went_well: ["Full sentences"], guess: CARD }) });
    const tile = screen.getByRole("region", { name: "Guess it" });
    expect(tile).toHaveClass("recap-tile--guess");
    expect(tile).toHaveTextContent("Ella got your raincoat in 8 questions.");
    expect(within(tile).getByTestId("recap-guess-words")).toHaveTextContent("Words you used");
    expect(within(tile).getAllByRole("listitem").map((chip) => chip.textContent)).toEqual(["soft", "long"]);
    expect(document.querySelector(".recap__tiles > .recap-tile")).toBe(tile);
    expect(screen.getByRole("region", { name: "Went well" })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Skills grew" })).not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "New on Home" })).not.toBeInTheDocument();
  });

  it("leaves the words' panel out when none were said", () => {
    renderRecap({ summary: summaryOf({ unscored: true, guess: { ...CARD, words: [] } }) });
    expect(screen.getByRole("region", { name: "Guess it" })).toHaveTextContent("Ella got your raincoat");
    expect(screen.queryByTestId("recap-guess-words")).not.toBeInTheDocument();
  });

  it("says Guess it is on Home now after the game that crossed Sri Lanka, and only then", () => {
    const summary = summaryOf({ unscored: true, guess: CARD });
    const { unmount } = renderRecap({ summary, crossing: { ...SRI_LANKA, unlocks: "guess" }, onIslands: vi.fn() });
    const unlocked = screen.getByRole("region", { name: "New on Home" });
    expect(unlocked).toHaveTextContent("Guess it");
    expect(unlocked).toHaveTextContent("Play it any time now.");
    expect(unlocked.querySelector('.goal-tile[data-kind="guess"]')).not.toBeNull();
    expect(unlocked.parentElement).toHaveClass("recap-extras");
    // Alone in its column it is a tile as tall as the others; above new words, a card.
    expect(unlocked).toHaveClass("is-alone");
    expect(unlocked.querySelector(".goal-tile")?.getAttribute("style")).toContain("--goal-tile: 96px");
    expect(screen.getByTestId("island-crossed")).toHaveTextContent("Sri Lanka");
    // An island crossed with no game to put on Home says nothing of one.
    unmount();
    const words = { yours_now: ["lump"], almost_now: [] };
    const beside = renderRecap({ summary: { ...summary, new_words: words }, crossing: { ...SRI_LANKA, unlocks: "guess" }, onIslands: vi.fn() });
    expect(screen.getByRole("region", { name: "New on Home" })).not.toHaveClass("is-alone");
    expect(screen.getByRole("region", { name: "New words" })).toBeInTheDocument();
    beside.unmount();
    renderRecap({ summary, crossing: { ...SRI_LANKA, island: 1, name: "Maldives" }, onIslands: vi.fn() });
    expect(screen.getByTestId("island-crossed")).toHaveTextContent("Maldives");
    expect(screen.queryByRole("region", { name: "New on Home" })).not.toBeInTheDocument();
  });
});

describe("the day's quests on the recap", () => {
  const SRI_LANKA = { island: 0, name: "Sri Lanka", talks: 12, lessons: 6, words: 140, minutes: 55 };
  const QUESTS = {
    day: "2026-12-22",
    quests: [
      { kind: "talks" as const, need: 1, title: "Have a talk", have: 1, done: true },
      { kind: "xp" as const, need: 20, title: "Earn 20 XP", have: 8, done: false },
      { kind: "lesson" as const, need: 1, title: "Do a lesson", have: 0, done: false },
    ],
    chest: { state: "locked" as const },
  };

  it("shows them after a talk that finished one, beside the new words, and not after one that did not", () => {
    const { unmount } = renderRecap({ quests: { ...QUESTS, finished: ["talks"] } });
    const tile = screen.getByRole("region", { name: "Today's quests" });
    expect(tile).toHaveTextContent("Quest done!");
    expect(tile.parentElement).toHaveClass("recap-extras");
    unmount();
    renderRecap({ quests: { ...QUESTS, finished: [] } });
    expect(screen.queryByRole("region", { name: "Today's quests" })).not.toBeInTheDocument();
  });

  it("gives them a column of their own when the new words share theirs with a badge", () => {
    const words = { yours_now: ["lump"], almost_now: [] };
    // Beside one other tile, the new words, they share its column.
    const shared = renderRecap({ summary: summaryOf({ new_words: words }), quests: { ...QUESTS, finished: ["talks"] } });
    expect(screen.getByRole("region", { name: "Today's quests" }).parentElement).toHaveClass("recap-extras");
    shared.unmount();
    renderRecap({
      summary: summaryOf({ new_words: words }),
      badgesEarned: [earnedBadge("streak-3", "3-day streak")],
      quests: { ...QUESTS, finished: ["talks"] },
    });
    const tile = screen.getByRole("region", { name: "Today's quests" });
    expect(tile.parentElement).toHaveClass("recap__tiles");
    // Its column comes before the streak, as Mobile's card comes before the streak's.
    expect(tile.nextElementSibling).toHaveClass("recap-tile--streak");
  });

  it("shares the new words' column, its list only read out, after a first crossing that puts Guess it on Home", () => {
    renderRecap({
      summary: summaryOf({ unscored: true, new_words: { yours_now: ["lump"], almost_now: [] } }),
      crossing: { ...SRI_LANKA, unlocks: "guess", chest: { shells: 30, bonus: 2 } },
      onIslands: vi.fn(),
      quests: { ...QUESTS, finished: ["talks"] },
    });
    const [brought, next, ...more] = document.querySelectorAll(".recap-extras");
    expect(more).toHaveLength(0);
    expect([...brought.children]).toEqual([
      screen.getByTestId("recap-island-chest"),
      screen.getByRole("region", { name: "New on Home" }),
    ]);
    const tile = screen.getByRole("region", { name: "Today's quests" });
    expect([...next.children]).toEqual([tile, screen.getByRole("region", { name: "New words" })]);
    expect(tile).toHaveTextContent("Quest done!");
    expect(within(tile).getByRole("list")).toHaveClass("sr-only");
    expect(next.nextElementSibling).toHaveClass("recap-tile--streak");
  });

  it("puts the island chest of a first crossing beside them, and Guess it's tile is not alone", () => {
    renderRecap({
      summary: summaryOf({ unscored: true }),
      crossing: { ...SRI_LANKA, unlocks: "guess", chest: { shells: 30, bonus: 2 } },
      onIslands: vi.fn(),
    });
    const chest = screen.getByTestId("recap-island-chest");
    expect(chest.parentElement).toHaveClass("recap-extras");
    expect(screen.getByRole("region", { name: "New on Home" })).not.toHaveClass("is-alone");
  });
});

describe("the pet on the recap", () => {
  const MAURITIUS_BEFORE = { island: 1, name: "Maldives", talks: 9, lessons: 5, words: 220, minutes: 40 };
  const PIP = { id: "dodo" as const, name: "Pip", kind: "Dodo", from: "Mauritius" };

  it("says what the talk earned in shells, what earned each, and what the learner has now", () => {
    renderRecap({
      talkPet: {
        shells: {
          earned: [
            { for: "day", shells: 5 },
            { for: "milestone", shells: 15, days: 7 },
            { for: "stop", shells: 10 },
          ],
          total: 70,
        },
      },
    });
    const tile = screen.getByRole("region", { name: "Shells earned" });
    expect(tile.parentElement).toHaveClass("recap-extras");
    expect(tile).toHaveTextContent("Stop cleared!");
    expect(within(tile).getByLabelText("5 shells, First talk today")).toBeInTheDocument();
    expect(within(tile).getByLabelText("15 shells, 7-day streak")).toBeInTheDocument();
    expect(within(tile).getByLabelText("10 shells, Ella’s lesson")).toBeInTheDocument();
    expect(screen.getByTestId("recap-shells-total")).toHaveTextContent("You have 70 shells now");
  });

  it("holds no place for shells after a talk that earned none", () => {
    renderRecap({ talkPet: { pet_next: { animal: "leopard", steps: 2 } } });
    expect(screen.queryByRole("region", { name: "Shells earned" })).not.toBeInTheDocument();
  });

  it("counts what the island's chest held once it is opened", () => {
    renderRecap({
      summary: summaryOf({ unscored: true }),
      crossing: { ...MAURITIUS_BEFORE, chest: { shells: 30, bonus: 2 } },
      onIslands: vi.fn(),
      talkPet: { shells: { earned: [{ for: "day", shells: 5 }], total: 25 } },
    });
    const total = screen.getByTestId("recap-shells-total");
    expect(total).toHaveTextContent("You have 25 shells now");
    fireEvent.click(screen.getByTestId("recap-island-chest"));
    expect(total).toHaveTextContent("You have 57 shells now");
    // Clicked again, opened already: counted once.
    fireEvent.click(screen.getByTestId("recap-island-chest"));
    expect(total).toHaveTextContent("You have 57 shells now");
  });

  it("counts the island's chest at once on a role's recap, which shows no chest to open", () => {
    renderRecap({
      summary: summaryOf({ chore: stall }),
      crossing: { ...MAURITIUS_BEFORE, chest: { shells: 30, bonus: 2 } },
      onIslands: vi.fn(),
      talkPet: { shells: { earned: [{ for: "day", shells: 5 }], total: 25 } },
    });
    expect(screen.queryByTestId("recap-island-chest")).not.toBeInTheDocument();
    expect(screen.getByTestId("recap-shells-total")).toHaveTextContent("You have 57 shells now");
  });

  it("says how near the pet is to growing under the step the talk finished, and nothing without one", () => {
    const { unmount } = renderRecap({
      assessment: assessed({ advanced: "step" }),
      talkPet: { pet_next: { animal: "leopard", steps: 1 } },
    });
    expect(screen.getByTestId("recap-pet-next")).toHaveTextContent("1 more step and Taru grows up.");
    unmount();
    renderRecap({ assessment: assessed({ advanced: "step" }), talkPet: { pet_next: { animal: "dodo", steps: 3 } } });
    expect(screen.getByTestId("recap-pet-next")).toHaveTextContent("3 more steps and Pip grows up.");
    expect(screen.getByRole("button", { name: /Step complete!/ })).toHaveTextContent("3 more steps");
  });

  it("introduces the friend waiting on the island the talk crossed to, in a talk's recap only", () => {
    const crossing = { ...MAURITIUS_BEFORE, chest: { shells: 30, bonus: 0 }, friend: PIP };
    const { unmount } = renderRecap({ summary: summaryOf({ unscored: true }), crossing, onIslands: vi.fn() });
    const tile = screen.getByRole("region", { name: "New friend: Pip, a dodo from Mauritius, is waiting for you" });
    expect(tile.parentElement).toHaveClass("recap-extras");
    expect(tile).toHaveTextContent("A dodo from Mauritius, waiting for you.");
    unmount();
    renderRecap({ summary: summaryOf({ chore: stall }), assessment: assessed(), crossing });
    expect(screen.queryByTestId("recap-friend-waiting")).not.toBeInTheDocument();
  });
});

describe("the columns beside Ella's notes", () => {
  const WORDS = { yours_now: ["market"], almost_now: ["train"] };
  const BADGE = [earnedBadge("streak-3", "3-day streak")];
  const QUESTS = {
    day: "2026-12-22",
    quests: [{ kind: "talks" as const, need: 1, title: "Have a talk", have: 1, done: true }],
    chest: { state: "locked" as const },
    finished: ["talks" as const],
  };
  const SHELLS = { shells: { earned: [{ for: "day" as const, shells: 5 }], total: 70 } };
  const PIP = { id: "dodo" as const, name: "Pip", kind: "Dodo", from: "Mauritius" };
  const MALDIVES = {
    island: 1,
    name: "Maldives",
    talks: 9,
    lessons: 5,
    words: 220,
    minutes: 40,
    chest: { shells: 30, bonus: 6 },
    friend: PIP,
  };
  /** The tiles in each of them, top first, and how many columns the recap has. */
  const laidOut = () => ({
    extras: [...document.querySelectorAll(".recap__tiles > .recap-extras")].map((column) =>
      [...column.children].map((tile) => /recap-tile--(\w+)/.exec(tile.className)?.[1] ?? "chest"),
    ),
    columns: Number(document.querySelector<HTMLElement>(".recap__tiles")?.style.getPropertyValue("--columns")),
  });

  it("keeps a day's first talk, its new words and a badge in one, so the streak keeps its room", () => {
    renderRecap({ summary: summaryOf({ new_words: WORDS }), badgesEarned: BADGE, talkPet: SHELLS });
    expect(laidOut()).toEqual({ extras: [["shells", "words", "badge"]], columns: 5 });
  });

  it("moves the new words under the day's quests when those need a column too", () => {
    renderRecap({ summary: summaryOf({ new_words: WORDS }), badgesEarned: BADGE, talkPet: SHELLS, quests: QUESTS });
    expect(laidOut()).toEqual({ extras: [["shells", "badge"], ["quests", "words"]], columns: 6 });
  });

  it("puts a badge under the three rows an island brought, and the new words beside them", () => {
    const summary = summaryOf({ new_words: WORDS });
    renderRecap({ summary, crossing: MALDIVES, onIslands: vi.fn(), badgesEarned: BADGE, talkPet: SHELLS });
    expect(laidOut()).toEqual({ extras: [["shells", "chest", "friend", "badge"], ["words"]], columns: 6 });
  });

  it("puts nothing under four rows, and never makes a third", () => {
    renderRecap({
      summary: summaryOf({ new_words: WORDS }),
      crossing: { ...MALDIVES, unlocks: "chain" },
      onIslands: vi.fn(),
      badgesEarned: BADGE,
      talkPet: SHELLS,
      quests: QUESTS,
    });
    expect(laidOut()).toEqual({
      extras: [
        ["shells", "chest", "friend", "unlocked"],
        ["quests", "words", "badge"],
      ],
      columns: 6,
    });
  });

  it("keeps an opened chest open when the shells come in after it and the words move over", () => {
    const summary = summaryOf({ new_words: WORDS });
    const props = { summary, crossing: MALDIVES, onIslands: vi.fn(), assessment: null, assessError: null };
    const rest = { before: nothingYet, learnerName: "Aarav Sharma", standing, nextTopic: null };
    const handlers = { onRetry: vi.fn(), onCelebrated: vi.fn(), onDone: vi.fn(), onTryAgain: vi.fn(), onLevels: vi.fn() };
    const { rerender } = render(<SummaryScreen {...props} {...rest} {...handlers} />);
    expect(laidOut().extras).toEqual([["chest", "friend", "words"]]);
    fireEvent.click(screen.getByTestId("recap-island-chest"));
    rerender(<SummaryScreen {...props} {...rest} {...handlers} talkPet={SHELLS} />);
    expect(laidOut().extras).toEqual([["shells", "chest", "friend"], ["words"]]);
    expect(screen.getByTestId("recap-island-chest")).toHaveClass("is-open");
    expect(screen.getByTestId("recap-shells-total")).toHaveTextContent("You have 106 shells now");
  });

  it("says the shells short beside more than one tile, what each was for only read out", () => {
    const earned = [
      { for: "stop" as const, shells: 10 },
      { for: "day" as const, shells: 5 },
    ];
    const alone = renderRecap({ talkPet: { shells: { earned, total: 70 } } });
    expect(screen.getByRole("region", { name: "Shells earned" })).toHaveTextContent("Stop cleared!");
    alone.unmount();
    renderRecap({
      summary: summaryOf({ new_words: WORDS }),
      badgesEarned: BADGE,
      talkPet: { shells: { earned, total: 70 } },
    });
    const tile = screen.getByRole("region", { name: "Shells earned: 10 shells, Ella’s lesson; 5 shells, First talk today" });
    expect(tile).toHaveTextContent("+15 shells");
    expect(screen.getByTestId("recap-shells-total")).toHaveTextContent("You have 70 shells now");
    expect(tile).not.toHaveTextContent("Stop cleared!");
  });
});

describe("Word chain's recap", () => {
  const CARD = {
    headline: "You beat Ella at Word chain!",
    won: true,
    links: [
      { by: "ella" as const, word: "kite", meaning: "A toy that flies on a string." },
      { by: "you" as const, word: "egg" },
      { by: "ella" as const, word: "goat", meaning: "A farm animal with horns." },
    ],
    games: 2,
  };
  const MALDIVES = { island: 1, name: "Maldives", talks: 25, lessons: 7, words: 2410, minutes: 80, unlocks: "chain" };

  it("shows its best game in place of notes, Ella's words a click from what they mean", () => {
    renderRecap({ summary: summaryOf({ topic_label: "Word chain", unscored: true, chain: CARD }) });
    const tile = screen.getByRole("region", { name: "Word chain" });
    expect(tile).toHaveClass("recap-tile--chain");
    expect(tile).toHaveTextContent("You beat Ella at Word chain!");
    const panel = within(tile).getByTestId("recap-chain-words");
    expect(panel).toHaveTextContent("Your chain");
    expect(panel).toHaveTextContent("Click Ella's words to see what they mean.");
    expect(document.querySelector(".recap__tiles > .recap-tile")).toBe(tile);
    expect(document.querySelector(".recap-tile--notice")).toBeNull();
    expect(screen.queryByRole("region", { name: "Went well" })).not.toBeInTheDocument();
    expect(screen.queryByText("No notes for this talk.")).not.toBeInTheDocument();
    expect(screen.queryByText("A farm animal with horns.")).not.toBeInTheDocument();
    fireEvent.click(within(panel).getByRole("button", { name: /goat/ }));
    expect(screen.getByText("A farm animal with horns.")).toBeInTheDocument();
  });

  it("says Word chain is on Home now after the game that crossed the Maldives", () => {
    renderRecap({ summary: summaryOf({ unscored: true, chain: CARD }), crossing: MALDIVES, onIslands: vi.fn() });
    const unlocked = screen.getByRole("region", { name: "New on Home" });
    expect(unlocked).toHaveTextContent("Word chain");
    expect(unlocked).toHaveTextContent("Play it any time now.");
    expect(unlocked.querySelector('.goal-tile[data-kind="chain"]')).not.toBeNull();
    expect(screen.getByTestId("island-crossed")).toHaveTextContent("Maldives");
  });
});

describe("Word of the day's recap", () => {
  const BRAVE = {
    text: "brave",
    meaning: "Brave means you do something hard or scary, even when you feel afraid.",
    forms: ["brave"],
  };

  it("leads with the word and what it means, and holds no place for skills", () => {
    const summary = summaryOf({ topic_label: "Word of the day", went_well: ["Used brave in your own sentence"], word: BRAVE });
    const { rerender, onDone, onTryAgain, onRetry, onCelebrated, onLevels } = renderRecap({ summary });
    const word = screen.getByRole("region", { name: "Today’s word" });
    expect(word).toHaveTextContent("brave");
    expect(word).toHaveTextContent(BRAVE.meaning);
    expect(screen.queryByRole("region", { name: "Skills grew" })).not.toBeInTheDocument();

    rerender(
      <SummaryScreen
        summary={summary}
        assessment={assessed({
          kind: "word",
          skills: [],
          scored: false,
          aim: null,
          notes: { went_well: ["Used brave in your own sentence", "Answered each question"], fix: null, checked: true },
        })}
        assessError={null}
        before={nothingYet}
        learnerName="Aarav Sharma"
        standing={standing}
        nextTopic="Sunday vegetable run"
        {...{ onDone, onTryAgain, onRetry, onCelebrated, onLevels }}
      />,
    );
    expect(screen.getByRole("region", { name: "Went well" })).toHaveTextContent("Used brave in your own sentence");
    expect(screen.queryByRole("region", { name: "Skills grew" })).not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Try next time" })).not.toBeInTheDocument();
    // The word, what went well, and the streak.
    expect(document.querySelector(".recap__tiles")?.getAttribute("style")).toContain("--columns: 3");
  });

  it("lists today's words by how they went after a talk that revised, with the level's bar", () => {
    const summary = summaryOf({
      topic_label: "Word builder",
      word: BRAVE,
      words_recap: {
        word: "brave",
        level_name: "Finding My Voice",
        knew: ["busy"],
        again: ["happy", "quiet"],
        learned: 12,
        learning: 8,
        to_go: 80,
        of: 100,
        new_learned: 1,
      },
    });
    renderRecap({ summary });
    const tile = screen.getByRole("region", { name: "Today’s words" });
    expect(tile).toHaveTextContent("One new, three revised.");
    expect(tile).toHaveTextContent("New todaybrave");
    expect(tile).toHaveTextContent("You knewbusy");
    expect(tile).toHaveTextContent("Back tomorrowhappyquiet");
    expect(tile).toHaveTextContent("Finding My Voice +1 learned");
    expect(tile).toHaveTextContent("12 learned · 80 to go");
    expect(screen.queryByRole("region", { name: "Today’s word" })).not.toBeInTheDocument();
  });

  it("shows a badge the talk earned, and how many more came with it", () => {
    renderRecap({ badgesEarned: [earnedBadge("streak-3", "3-day streak"), earnedBadge("first-talk", "First talk")] });
    const tile = screen.getByRole("region", { name: "Badge earned" });
    expect(tile).toHaveTextContent("3-day streak");
    expect(tile).toHaveTextContent("and 1 more · Saved to your profile");
  });

  it("holds no place for a badge when the talk earned none", () => {
    renderRecap();
    expect(screen.queryByRole("region", { name: "Badge earned" })).not.toBeInTheDocument();
  });

  it("names the words a talk made the learner's, and those said for the first time", () => {
    renderRecap({ summary: summaryOf({ new_words: { yours_now: ["market"], almost_now: ["teacher", "train"] } }) });
    const tile = screen.getByRole("region", { name: "New words" });
    expect(tile).toHaveTextContent("Yours now");
    expect(tile).toHaveTextContent("market");
    expect(tile).toHaveTextContent("Almost yours");
    expect(tile).toHaveTextContent("teacher");
  });

  it("holds no place for words when the talk made none new", () => {
    renderRecap();
    expect(screen.queryByRole("region", { name: "New words" })).not.toBeInTheDocument();
  });

  it("stacks the new words and a new badge in one column, so the streak keeps its room", () => {
    const first = renderRecap({
      summary: summaryOf({ new_words: { yours_now: ["market"], almost_now: [] } }),
      badgesEarned: [earnedBadge("streak-3", "3-day streak")],
    });
    const column = screen.getByRole("region", { name: "New words" }).parentElement!;
    expect(column).toHaveClass("recap-extras");
    expect(column).toContainElement(screen.getByRole("region", { name: "Badge earned" }));
    const columns = (selector: string) => document.querySelector(selector)?.getAttribute("style");
    // One more column than the recap without them: the pair, not each.
    const withExtras = columns(".recap__tiles");
    first.unmount();
    renderRecap();
    const without = columns(".recap__tiles");
    const count = (style: string | null | undefined) => Number(/--columns: (\d+)/.exec(style ?? "")?.[1]);
    expect(count(withExtras)).toBe(count(without) + 1);
  });
});
