import { describe, expect, it, vi } from "vitest";
import {
  ageBand,
  Analytics,
  BATCH,
  isoWeek,
  KEEP,
  learnerTraits,
  levelCode,
  osOf,
  type Outcome,
  type StorageLike,
  streakBand,
  talksBand,
} from "./analytics";
import type { AppSnapshot } from "../types";

function memory(): StorageLike & { data: Map<string, string> } {
  const data = new Map<string, string>();
  return {
    data,
    getItem: (key) => data.get(key) ?? null,
    setItem: (key, value) => void data.set(key, value),
    removeItem: (key) => void data.delete(key),
  };
}

interface Batch {
  client_id: string;
  user_properties: Record<string, string>;
  events: { name: string; params: Record<string, string | number>; at: number }[];
}

/** Lets a send already on its way finish. */
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

function setUp(answer: Outcome = "sent", now = () => Date.UTC(2026, 11, 10, 8)) {
  const storage = memory();
  const sent: Batch[] = [];
  const send = vi.fn(async (batch: unknown) => {
    sent.push(batch as Batch);
    return answer;
  });
  return { storage, sent, send, analytics: new Analytics(storage, send, now) };
}

describe("Analytics", () => {
  it("sends events as Ella Mobile names them, with what GA4 needs to count a session", async () => {
    const { analytics, sent } = setUp();
    analytics.setProperties({ platform: "desktop", cefr_level: "B1", "Bad Key": "x", gone: null });
    analytics.event("talk_end", { turns: 7, short: false, how: "done", missing: null });
    analytics.screen("home");
    await analytics.flush();
    expect(sent).toHaveLength(1);
    expect(sent[0].client_id).toMatch(/^[0-9]+\.[0-9]+$/);
    expect(sent[0].user_properties).toEqual({ platform: "desktop", cefr_level: "B1" });
    const [end, screen] = sent[0].events;
    expect(end.name).toBe("talk_end");
    expect(end.params).toMatchObject({ turns: 7, short: "no", how: "done", engagement_time_msec: 1 });
    expect(end.params).not.toHaveProperty("missing");
    expect(typeof end.params.session_id).toBe("number");
    expect(screen.name).toBe("page_view");
    expect(screen.params).toMatchObject({ page_title: "home", page_location: "app://ella-desktop/home" });
  });

  it("counts a learner's tutorial once, and each learner's apart", async () => {
    const { analytics, sent } = setUp();
    analytics.tutorialComplete("learner-1");
    analytics.tutorialComplete("learner-1");
    analytics.tutorialComplete("learner-2");
    await analytics.flush();
    expect(sent[0].events.map((event) => event.name)).toEqual(["tutorial_complete", "tutorial_complete"]);
  });

  it("refuses names GA4 would not take", async () => {
    const { analytics, sent } = setUp();
    analytics.event("Talk End");
    analytics.event("firebase_thing");
    analytics.event("ok_event", { "Bad Key": 1, ga_x: 2 });
    await analytics.flush();
    expect(sent[0].events.map((event) => event.name)).toEqual(["ok_event"]);
    expect(Object.keys(sent[0].events[0].params).sort()).toEqual(["engagement_time_msec", "session_id"]);
  });

  it("keeps events while they cannot go, and sends them in batches of 25 later", async () => {
    const offline = setUp("later");
    for (let i = 0; i < 30; i += 1) offline.analytics.event("talk_start");
    // Twenty waiting sent the first try on its own; this one sees all 30.
    await settle();
    await offline.analytics.flush();
    expect(offline.sent[0].events).toHaveLength(20);
    expect(offline.sent.at(-1)?.events).toHaveLength(BATCH);

    // The same storage, as on the next launch, now online. On the same clock:
    // on the real one, the events would be too old to send once the day in
    // `setUp` is more than MAX_AGE_MS past.
    const sent: Batch[] = [];
    const online = new Analytics(
      offline.storage,
      async (batch) => {
        sent.push(batch as Batch);
        return "sent";
      },
      () => Date.UTC(2026, 11, 10, 8),
    );
    await online.flush();
    expect(sent.map((batch) => batch.events.length)).toEqual([25, 5]);
    expect(sent[0].client_id).toBe(offline.sent[0].client_id);
    await online.flush();
    expect(sent).toHaveLength(2);
  });

  it("keeps no more than the newest few hundred", async () => {
    const { analytics, sent } = setUp("later");
    for (let i = 0; i < KEEP + 10; i += 1) analytics.event("e", { i });
    await settle();
    await analytics.flush();
    expect(sent.at(-1)?.events[0].params.i).toBe(10);
  });

  it("drops what GA4 would no longer take", async () => {
    let now = Date.UTC(2026, 11, 1);
    const { analytics, sent } = setUp("sent", () => now);
    analytics.event("old");
    now += 4 * 24 * 60 * 60 * 1000;
    analytics.event("new");
    await analytics.flush();
    expect(sent[0].events.map((event) => event.name)).toEqual(["new"]);
  });

  it("a batch refused as written is not sent again", async () => {
    const { analytics, send } = setUp("dropped");
    analytics.event("talk_start");
    await analytics.flush();
    await analytics.flush();
    expect(send).toHaveBeenCalledTimes(1);
  });

  it("with analytics off on this laptop, keeps nothing and sends nothing more", async () => {
    const { analytics, storage, send } = setUp("off");
    analytics.event("talk_start");
    await analytics.flush();
    expect(storage.data.size).toBe(0);
    analytics.event("talk_end");
    await analytics.flush();
    expect(send).toHaveBeenCalledTimes(1);
    expect(storage.data.size).toBe(0);
  });

  it("starts a new session after half an hour with nothing", async () => {
    let now = Date.UTC(2026, 11, 10, 8);
    const { analytics, sent } = setUp("sent", () => now);
    analytics.event("a");
    now += 10 * 60 * 1000;
    analytics.event("b");
    now += 31 * 60 * 1000;
    analytics.event("c");
    await analytics.flush();
    const [a, b, c] = sent[0].events.map((event) => event.params.session_id);
    expect(a).toBe(b);
    expect(c).not.toBe(a);
  });

  it("does nothing in the browser preview", async () => {
    const analytics = new Analytics(null, null);
    analytics.event("talk_start");
    await expect(analytics.flush()).resolves.toBeUndefined();
  });
});

describe("learner traits", () => {
  it("bands like Ella Mobile", () => {
    expect([ageBand(null), ageBand(14), ageBand(17), ageBand(20), ageBand(30), ageBand(45)]).toEqual([
      "unknown",
      "13-15",
      "16-17",
      "18-22",
      "23-30",
      "31+",
    ]);
    expect([0, 1, 3, 7, 12, 40, 80].map(talksBand)).toEqual(["0", "1", "2-4", "5-9", "10-24", "25-49", "50+"]);
    expect([0, 2, 5, 10, 20, 31].map(streakBand)).toEqual(["0", "1-2", "3-6", "7-13", "14-29", "30+"]);
    expect(isoWeek(new Date(2026, 11, 10))).toBe("2026-W50");
    expect(isoWeek(new Date(2027, 0, 1))).toBe("2026-W53");
    expect(levelCode(1)).toMatch(/^[A-C][0-2]/);
    expect(levelCode(null)).toBeNull();
    expect(osOf("Mozilla/5.0 (Windows NT 10.0; Win64; x64)")).toBe("windows");
    expect(osOf("Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)")).toBe("macos");
  });

  it("says nothing about a learner while nobody is signed in, and never their name", () => {
    const signedOut = learnerTraits(null, "0.1.30", "windows");
    expect(signedOut).toMatchObject({ platform: "desktop", build: "0.1.30", os: "windows", cefr_level: null });

    const snapshot = {
      learner: { name: "Asha", age: 15, level_name: "x", created_at: "2026-12-07T10:00:00Z", has_pin: false },
      standing: { level_number: 2, level_count: 6, level_name: "x", step: 3, step_count: 5, step_title: "", percent: 40, placed: true },
      progress: { days: [], talks_finished: 6, answers: 0, finished_topics: [], chores_met: [], talks: [], spoken_ms: 0, spoken_answers: 0 },
    } as unknown as AppSnapshot;
    const traits = learnerTraits(snapshot, "0.1.30", "windows");
    expect(traits).toMatchObject({
      age_band: "13-15",
      joined_week: "2026-W50",
      joined_month: "2026-12",
      talks_band: "5-9",
      streak_band: "0",
      level_step: `${levelCode(2)}-3`,
    });
    expect(Object.values(traits)).not.toContain("Asha");
    // No streak goals shown: nothing said of one.
    expect(traits.streak_goal).toBeNull();
    const goal = (streak_goal: AppSnapshot["streak_goal"]) => learnerTraits({ ...snapshot, streak_goal }, "0.1.30", "windows").streak_goal;
    expect(goal({ goal: { days: 7, reached: false } })).toBe("7");
    expect(goal({ goal: { days: 7, reached: true }, choices: [14, 30, 50], ask: true })).toBe("none");
    expect(goal({ choices: [7, 14, 30] })).toBe("none");
  });
});
