/**
 * Google Analytics for Ella Desktop, into the same property as Ella Mobile:
 * the same event and user-property names as `ella_mobile/app/lib/analytics/`,
 * with `platform` set to `desktop`, so one report can show both apps or
 * either. One name differs: a screen is `page_view` here, where Mobile's is
 * `screen_view`, since Desktop sends to a web stream, which does not take
 * `screen_view` ([Analytics.screen]). A report on screens reads both names;
 * earlier builds of Ella Desktop sent `screen_view` too.
 *
 * Events wait in local storage and go in batches through the backend
 * (`send_analytics` in `src-tauri/src/ipc.rs`) to Ella Desktop's proxy, which
 * holds GA4's secret (`supabase/functions/ella-desktop/analytics.ts`).
 * Offline, they wait; GA4 takes nothing older than three days, so neither
 * does the queue. A development build sends nothing, and drops what it kept,
 * unless `ELLA_ANALYTICS_SEND=1` (`src-tauri/src/analytics.rs`).
 *
 * Never a name, nothing said, and nothing the learner typed: names, counts,
 * levels and bands. A call never throws and never waits.
 */
import curriculum from "../../shared/curriculum.json";
import type { AppSnapshot } from "../types";
import { streak } from "./presentation";

export type Param = string | number | boolean | null | undefined;

/** What the backend did with a batch: see `analytics.rs`. */
export type Outcome = "sent" | "dropped" | "later" | "off";

interface Kept {
  name: string;
  params: Record<string, string | number>;
  at: number;
}

interface Stored {
  clientId: string;
  events: Kept[];
  /** The session GA4 counts, and when an event last went into it. */
  sessionId: number;
  lastAt: number;
}

export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

const KEY = "ella.analytics";
/** The queue holds no more than this; the oldest go first. */
export const KEEP = 300;
/** GA4 takes at most 25 events in one request. */
export const BATCH = 25;
/** GA4 drops events more than 72 hours old. */
const MAX_AGE_MS = 70 * 60 * 60 * 1000;
/** GA4's own: half an hour with nothing starts a new session. */
const SESSION_GAP_MS = 30 * 60 * 1000;
const FLUSH_EVERY_MS = 60 * 1000;
/** Send at once rather than wait for the round once this many wait. */
const FLUSH_AT = 20;

const NAME = /^[a-z][a-z0-9_]*$/;

function isName(name: string, longest: number): boolean {
  return (
    name.length <= longest &&
    NAME.test(name) &&
    !name.startsWith("firebase_") &&
    !name.startsWith("google_") &&
    !name.startsWith("ga_")
  );
}

/** GA4's client id: random digits, then the seconds of the first launch. */
function newClientId(now: number): string {
  const random = Math.floor(Math.random() * 2_147_483_647) + 1;
  return `${random}.${Math.floor(now / 1000)}`;
}

export class Analytics {
  private stored: Stored | null = null;
  private properties: Record<string, string> = {};
  private flushing = false;
  private off = false;
  private timer: ReturnType<typeof setInterval> | null = null;

  constructor(
    private readonly storage: StorageLike | null,
    private readonly send: ((batch: unknown) => Promise<Outcome>) | null,
    private readonly now: () => number = Date.now,
  ) {}

  /** Starts the round that sends what waits, and sends it now. */
  start(): void {
    if (!this.send || this.timer !== null) return;
    this.timer = setInterval(() => void this.flush(), FLUSH_EVERY_MS);
    void this.flush();
  }

  /** `name` with `params`, as Ella Mobile's `Analytics.event`: a flag is
   * `yes` or `no`, an empty value is left out. */
  event(name: string, params: Record<string, Param> = {}): void {
    if (this.off || !this.send || !isName(name, 40)) return;
    const clean: Record<string, string | number> = {};
    for (const [key, value] of Object.entries(params)) {
      if (!isName(key, 40) || value === null || value === undefined) continue;
      if (typeof value === "boolean") clean[key] = value ? "yes" : "no";
      else if (typeof value === "number") {
        if (Number.isFinite(value)) clean[key] = value;
      } else clean[key] = value.slice(0, 100);
    }
    const stored = this.load();
    const at = this.now();
    if (at - stored.lastAt > SESSION_GAP_MS) stored.sessionId = Math.floor(at / 1000);
    stored.lastAt = at;
    // What GA4 needs to count a user active and their session.
    clean.session_id = stored.sessionId;
    clean.engagement_time_msec = 1;
    stored.events.push({ name, params: clean, at });
    if (stored.events.length > KEEP) stored.events.splice(0, stored.events.length - KEEP);
    this.save();
    if (stored.events.length >= FLUSH_AT) void this.flush();
  }

  /** A screen, as GA4 counts a page. Ella Desktop sends to a web stream,
   * which takes `page_view` (Ella Mobile's `screen_view` is for app streams
   * only), and its "Page title and screen name" report reads `page_title`.
   * `page_location` is the screen as an address of the app's own. */
  screen(name: string): void {
    this.event("page_view", { page_title: name, page_location: `app://ella-desktop/${name}`, screen_name: name });
  }

  /** Sends `tutorial_complete` for `learner` (`learnerKey`) the first time
   * only: a learner's tutorial is done once, on this laptop. */
  tutorialComplete(learner: string): void {
    const key = `ella_tutorial_counted_${learner}`;
    try {
      if (this.storage?.getItem(key) === "1") return;
      this.storage?.setItem(key, "1");
    } catch {
      // A window that cannot keep it still counts this one.
    }
    this.event("tutorial_complete");
  }

  /** The user properties sent with every batch; a null one is unset. */
  setProperties(properties: Record<string, string | null | undefined>): void {
    for (const [key, value] of Object.entries(properties)) {
      if (!isName(key, 24)) continue;
      if (value === null || value === undefined || value === "") delete this.properties[key];
      else this.properties[key] = value.slice(0, 36);
    }
  }

  /** Sends what waits, a batch at a time, until it is all gone or the
   * backend says to try later. */
  async flush(): Promise<void> {
    if (this.flushing || this.off || !this.send) return;
    this.flushing = true;
    try {
      for (;;) {
        const stored = this.load();
        const since = this.now() - MAX_AGE_MS;
        stored.events = stored.events.filter((event) => event.at >= since);
        if (stored.events.length === 0) {
          this.save();
          return;
        }
        const batch = stored.events.slice(0, BATCH);
        let outcome: Outcome;
        try {
          outcome = await this.send({
            client_id: stored.clientId,
            user_properties: this.properties,
            events: batch,
          });
        } catch {
          outcome = "later";
        }
        if (outcome === "off") {
          this.off = true;
          this.storage?.removeItem(KEY);
          this.stored = null;
          return;
        }
        if (outcome === "later") return;
        // Sent or dropped: either way it does not go again. Events that came
        // while it was on its way stay.
        const current = this.load();
        current.events = current.events.filter((event) => !batch.includes(event));
        this.save();
      }
    } finally {
      this.flushing = false;
    }
  }

  private load(): Stored {
    if (this.stored) return this.stored;
    const now = this.now();
    let stored: Stored | null = null;
    try {
      const raw = this.storage?.getItem(KEY);
      const parsed = raw ? (JSON.parse(raw) as Partial<Stored>) : null;
      if (parsed && typeof parsed.clientId === "string" && Array.isArray(parsed.events)) {
        stored = {
          clientId: parsed.clientId,
          events: parsed.events,
          sessionId: typeof parsed.sessionId === "number" ? parsed.sessionId : Math.floor(now / 1000),
          lastAt: typeof parsed.lastAt === "number" ? parsed.lastAt : 0,
        };
      }
    } catch {
      stored = null;
    }
    this.stored = stored ?? {
      clientId: newClientId(now),
      events: [],
      sessionId: Math.floor(now / 1000),
      lastAt: 0,
    };
    return this.stored;
  }

  private save(): void {
    try {
      if (this.stored) this.storage?.setItem(KEY, JSON.stringify(this.stored));
    } catch {
      // A full or broken storage loses the queue, never the app.
    }
  }
}

/** Ella Mobile's bands (`learner_traits.dart`), so reports line up. */
export function ageBand(age: number | null | undefined): string {
  if (age === null || age === undefined) return "unknown";
  if (age < 16) return "13-15";
  if (age < 18) return "16-17";
  if (age < 23) return "18-22";
  if (age < 31) return "23-30";
  return "31+";
}

export function talksBand(talks: number): string {
  if (talks <= 0) return "0";
  if (talks === 1) return "1";
  if (talks < 5) return "2-4";
  if (talks < 10) return "5-9";
  if (talks < 25) return "10-24";
  if (talks < 50) return "25-49";
  return "50+";
}

export function streakBand(days: number): string {
  if (days <= 0) return "0";
  if (days < 3) return "1-2";
  if (days < 7) return "3-6";
  if (days < 14) return "7-13";
  if (days < 30) return "14-29";
  return "30+";
}

/** `day`'s ISO week, as `2026-W49`, as Ella Mobile names a cohort. */
export function isoWeek(day: Date): string {
  const date = new Date(Date.UTC(day.getFullYear(), day.getMonth(), day.getDate()));
  const weekday = date.getUTCDay() || 7;
  date.setUTCDate(date.getUTCDate() + 4 - weekday);
  const firstDay = new Date(Date.UTC(date.getUTCFullYear(), 0, 1));
  const week = Math.floor((date.getTime() - firstDay.getTime()) / 86_400_000 / 7) + 1;
  return `${date.getUTCFullYear()}-W${String(week).padStart(2, "0")}`;
}

/** The CEFR code of a level by its number on the ladder, 1 first. */
export function levelCode(levelNumber: number | null | undefined): string | null {
  if (!levelNumber) return null;
  return curriculum.levels[levelNumber - 1]?.code ?? null;
}

/** The user properties Ella Mobile keeps, as far as a laptop knows them.
 * Nothing about a learner while nobody is signed in. */
export function learnerTraits(
  snapshot: AppSnapshot | null,
  build: string | null,
  os: string | null,
): Record<string, string | null> {
  const learner = snapshot?.learner ?? null;
  const standing = learner ? (snapshot?.standing ?? null) : null;
  const joined = learner ? new Date(learner.created_at) : null;
  const known = joined !== null && !Number.isNaN(joined.getTime());
  const level = levelCode(standing?.level_number);
  return {
    platform: "desktop",
    os,
    build,
    cefr_level: level,
    level_step: level && standing ? `${level}-${standing.step}` : null,
    age_band: learner ? ageBand(learner.age) : null,
    joined_week: known ? isoWeek(joined) : null,
    joined_month: known
      ? `${joined.getFullYear()}-${String(joined.getMonth() + 1).padStart(2, "0")}`
      : null,
    talks_band: learner && snapshot ? talksBand(snapshot.progress.talks_finished) : null,
    streak_band: learner && snapshot ? streakBand(streak(snapshot.progress).days) : null,
    // Mobile's `streak_goal`: the days of the goal that runs, or "none";
    // nothing where streak goals are not shown.
    streak_goal: learner && snapshot?.streak_goal ? streakGoalTrait(snapshot.streak_goal) : null,
  };
}

/** The goal that runs, in days, or "none" (Mobile's `streak_goal` trait). */
function streakGoalTrait(standing: NonNullable<AppSnapshot["streak_goal"]>): string {
  const goal = standing.goal;
  return goal && !goal.reached ? String(goal.days) : "none";
}

/** Which OS, as a word, from the browser's own description. */
export function osOf(userAgent: string): string {
  if (/Windows/i.test(userAgent)) return "windows";
  if (/Mac OS X|Macintosh/i.test(userAgent)) return "macos";
  if (/Linux/i.test(userAgent)) return "linux";
  return "other";
}

function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function browserStorage(): StorageLike | null {
  try {
    return typeof window !== "undefined" ? window.localStorage : null;
  } catch {
    return null;
  }
}

/** The app's one instance. The browser preview has no backend, so it sends
 * nothing and keeps nothing. */
export const analytics = new Analytics(
  isTauri() ? browserStorage() : null,
  isTauri()
    ? async (batch) => {
        const { invoke } = await import("@tauri-apps/api/core");
        return invoke<Outcome>("send_analytics", { batch });
      }
    : null,
);
