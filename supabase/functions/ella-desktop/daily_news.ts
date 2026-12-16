/**
 * News talk's story of the day, made once for every laptop: Ella Mobile's
 * `daily_news.ts`, served through `GET /v1/news`.
 *
 * The first laptop to ask on a new day has it made after its answer has gone:
 * the day's news is gathered (`news_feed.ts`), the model chooses one story and
 * tells it for each level (`story.ts`), and it is kept for the day. Everyone
 * is told that story that day. The days take turns between India's news and
 * the world's, as far as the news allows.
 *
 * A laptop asking while it is being made waits a moment for it. Without one,
 * as when the news held nothing Ella may tell or the model was down, it is
 * told the latest story of the last few days, and failing that one of Ella's
 * own (`news.ownStory`).
 *
 * Days are India's (Asia/Kolkata), as Mobile's practice days are: every
 * learner of Ella's is there, so a story changes at their midnight.
 */

import type { ChatConfig } from "./config.ts";
import { type DayNews, dayNewsFrom, offLimits, ownStory, type Place } from "./news.ts";
import { gatherFeeds } from "./news_feed.ts";
import type { NewsStore, Usage } from "./store.ts";
import { writeNews } from "./story.ts";

/** How long the model may take over the day's story, well inside a worker's life. */
export const MAKING_MS = 60_000;

/** How long a laptop waits on the day's story still being made, before being told another. */
export const WAIT_MS = 6_000;

/** How often a waiting request looks again for the story. */
const LOOK_EVERY_MS = 250;

/**
 * A day without its own story tells the newest of this many days before it:
 * the laptop's `NEWS_KEPT_DAYS` (news.rs), which drops anything older.
 */
export const RECENT_DAYS = 2;

/** The time zone a day is read in. */
export const NEWS_TIME_ZONE = "Asia/Kolkata";

/** What the day's story is made and read with. */
export interface NewsDeps {
  store: NewsStore;
  chat: ChatConfig;
  /** The model's fetch; a fake in tests. */
  fetch?: typeof fetch;
  /** The news feeds' fetch; a fake in tests. */
  newsFetch?: typeof fetch;
  /** Keeps a task running after the answer has gone: see `index.ts`. */
  background: (task: Promise<void>) => void;
  /** The time now; a test moves it. */
  now?: () => Date;
  /** Milliseconds, for timing and waiting; a test moves it. */
  clock?: () => number;
  /** How long to wait for a story being made; a test shortens it. */
  waitMs?: number;
  /**
   * The proxy's spend, which making the story counts toward as a chat does;
   * none, in a test that does not look at it, counts nothing.
   */
  spend?: NewsSpend;
}

/** The proxy's daily spend, as making the day's story sees it. */
export interface NewsSpend {
  /** Whether today's spend is still under the cap: no story is made past it. */
  underCap(): Promise<boolean>;
  /** Counts what one of the model's answers used. */
  record(usage: Usage): void;
}

/** The story a laptop is told, and whether it is today's. */
export interface TalkNews {
  news: DayNews;
  /** The day it was made for, `YYYY-MM-DD`; empty for one of Ella's own. */
  day: string;
  fresh: boolean;
}

/** The day `at` falls on in India, `YYYY-MM-DD`. */
export function newsDay(at: Date): string {
  // From its parts, never a locale's format, which ICU data can change.
  const parts = new Intl.DateTimeFormat("en-US", {
    timeZone: NEWS_TIME_ZONE,
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
  }).formatToParts(at);
  const part = (type: Intl.DateTimeFormatPartTypes) =>
    parts.find((found) => found.type === type)?.value ?? "";
  return `${part("year")}-${part("month")}-${part("day")}`;
}

/** `day` moved by `days`, `YYYY-MM-DD`. */
export function dayFrom(day: string, days: number): string {
  const at = new Date(`${day}T00:00:00Z`);
  at.setUTCDate(at.getUTCDate() + days);
  return at.toISOString().slice(0, 10);
}

/**
 * Which news the day's story is from, if the news allows: India's and the
 * world's by turns, two days each, as on Mobile, so the place each laptop
 * hears changes as it does on the phone.
 */
export function placeFor(day: string): Place {
  const number = Math.floor(Date.parse(`${day}T00:00:00Z`) / 86_400_000);
  return Math.floor(number / 2) % 2 === 0 ? "india" : "world";
}

/**
 * The story for a laptop asking now: the day's, after waiting up to
 * [WAIT_MS] for one still being made; else the newest of the last
 * [RECENT_DAYS]; else one of Ella's own. A day whose story was never asked
 * for has it made, for the laptops after this one.
 */
export async function newsNow(deps: NewsDeps): Promise<TalkNews> {
  const today = newsDay((deps.now ?? (() => new Date()))());
  const clock = deps.clock ?? (() => performance.now());
  const waitMs = deps.waitMs ?? WAIT_MS;
  const began = clock();
  try {
    let found = await deps.store.newsOf(today);
    if (found === null) {
      prepareNews(deps, today);
      found = await deps.store.newsOf(today);
    }
    while (found === "making" && clock() - began < waitMs) {
      await new Promise((resolve) => setTimeout(resolve, LOOK_EVERY_MS));
      found = await deps.store.newsOf(today);
    }
    const fresh = found === null || found === "making" ? null : readKept(found.story);
    if (fresh !== null) return { news: fresh, day: today, fresh: true };
    const recent = await deps.store.latestNews(dayFrom(today, -RECENT_DAYS), today);
    const earlier = recent === null ? null : readKept(recent.story);
    if (recent !== null && earlier !== null) {
      return { news: earlier, day: recent.day, fresh: false };
    }
  } catch (error) {
    console.warn("news", { event: "could not read the day's news", detail: String(error) });
  }
  console.info("news", { event: "own story told" });
  return { news: ownStory(today), day: "", fresh: false };
}

/**
 * Has the story for `day` made and kept after the answer has gone, unless
 * another request is making it already. Nothing without a key.
 */
export function prepareNews(deps: NewsDeps, day: string): void {
  if (deps.chat.apiKey === "") return;
  deps.background(makeNews(deps, day));
}

async function makeNews(deps: NewsDeps, day: string): Promise<void> {
  const clock = deps.clock ?? (() => performance.now());
  const began = clock();
  try {
    // Past the cap no story is made, as no chat is answered: laptops are told
    // another, and a later request tries again.
    if (deps.spend !== undefined && !await deps.spend.underCap()) {
      console.info("news", { event: "not made: today's spend has reached the cap" });
      return;
    }
    // Many laptops can ask at once: one makes it.
    if (!await deps.store.claimNews(day)) return;
    let news: DayNews | null = null;
    try {
      const { items, gave } = await gatherFeeds(
        deps.newsFetch ?? fetch,
        (deps.now ?? (() => new Date()))(),
      );
      console.info("news", {
        event: "gathered",
        place: placeFor(day),
        items: items.length,
        calm: items.filter((item) => !offLimits(item.text)).length,
        feeds: gave,
      });
      news = await writeNews(
        items,
        placeFor(day),
        deps.chat,
        deps.fetch ?? fetch,
        MAKING_MS,
        (usage) => deps.spend?.record(usage),
      );
    } finally {
      await deps.store.keepNews(day, news === null ? null : JSON.stringify(news));
    }
    console.info("news", {
      event: news === null ? "none made" : "made",
      ...(news === null ? {} : { place: news.place, source: news.source }),
      ms: Math.round(clock() - began),
    });
  } catch (error) {
    // Only ever a head start: a laptop is told another story meanwhile.
    console.warn("news", { event: "could not make the day's news", detail: String(error) });
  }
}

/** A kept story, or null if it is not one Ella can tell, as after a change to the rules. */
function readKept(story: string): DayNews | null {
  try {
    return dayNewsFrom(JSON.parse(story));
  } catch {
    return null;
  }
}
