/**
 * The proxy's books: installs, and how much each has asked for. The tables
 * and the functions that count are in `supabase/migrations/`; each check is
 * one round trip.
 */

import type postgres from "postgres";
import type { Limits } from "./config.ts";
import type { Talk } from "./talks.ts";

export type Sql = postgres.Sql;

export interface Install {
  id: string;
  revoked: boolean;
}

/** What one answered request used, and what that cost. */
export interface Usage {
  hit: number;
  miss: number;
  completion: number;
  costMicroUsd: number;
}

/** Whether a request may go ahead, or which limit stops it. */
export type Admission = "ok" | "minute" | "day" | "cap";

/** A day's news story as it is kept: see `daily_news.ts`. */
export interface KeptNews {
  /** The day it was made for, `YYYY-MM-DD`. */
  day: string;
  /** The story, as JSON (`news.DayNews`). */
  story: string;
}

/**
 * How long the day's story may be in the making before another request
 * takes it over, as from a worker that stopped half way: longer than its
 * sources and the model are ever given.
 */
export const NEWS_CLAIM_SECONDS = 120;

/** How long after a day's story could not be made it is tried again. */
export const NEWS_RETRY_SECONDS = 30 * 60;

/** The day's news story, as `daily_news.ts` makes and reads it. */
export interface NewsStore {
  /**
   * Whether this request may make the story for `day`: none is kept or being
   * made, or the one being made has taken too long, or the last try failed
   * long enough ago.
   */
  claimNews(day: string): Promise<boolean>;
  /** Keeps the story made for `day`, or with null that none could be. */
  keepNews(day: string, story: string | null): Promise<void>;
  /** The story kept for `day`, "making" while it is made, or null. */
  newsOf(day: string): Promise<KeptNews | "making" | null>;
  /** The newest story kept from `since` up to, not including, `before`. */
  latestNews(since: string, before: string): Promise<KeptNews | null>;
}

export interface Store extends NewsStore {
  createInstall(tokenHash: string, appVersion: string | null): Promise<Install>;
  installByTokenHash(tokenHash: string): Promise<Install | null>;
  /** Whether the caller at `ipKey` may make one more install this hour. */
  admitInstall(ipKey: string, perHour: number): Promise<boolean>;
  admit(installId: string, limits: Limits): Promise<Admission>;
  recordUsage(installId: string, usage: Usage): Promise<void>;
  /** What every install has spent today (UTC), in millionths of a dollar: what the cap reads. */
  spentToday(): Promise<number>;
  /**
   * Keeps a finished talk for review, replacing what the same talk sent
   * before; false when the install has sent `perDay` other talks today.
   */
  keepTalk(installId: string, talk: Talk, perDay: number): Promise<boolean>;
}

export class PgStore implements Store {
  readonly #sql: Sql;

  constructor(sql: Sql) {
    this.#sql = sql;
  }

  async createInstall(tokenHash: string, appVersion: string | null): Promise<Install> {
    const [row] = await this.#sql<{ id: string }[]>`
      insert into ella_desktop.installs (token_hash, app_version)
      values (${tokenHash}, ${appVersion})
      returning id`;
    return { id: row.id, revoked: false };
  }

  async installByTokenHash(tokenHash: string): Promise<Install | null> {
    const rows = await this.#sql<{ id: string; revoked: boolean }[]>`
      select id, revoked_at is not null as revoked
        from ella_desktop.installs
       where token_hash = ${tokenHash}`;
    return rows[0] ?? null;
  }

  async admitInstall(ipKey: string, perHour: number): Promise<boolean> {
    const [row] = await this.#sql<{ ok: boolean }[]>`
      select ella_desktop.admit_install(${ipKey}, ${perHour}) as ok`;
    return row.ok;
  }

  async admit(installId: string, limits: Limits): Promise<Admission> {
    const cap = Math.round(limits.dailyUsd * 1_000_000);
    const [row] = await this.#sql<{ admission: Admission }[]>`
      select ella_desktop.admit(
        ${installId}::uuid, ${limits.perMinute}, ${limits.perDay}, ${cap}
      ) as admission`;
    return row.admission;
  }

  async recordUsage(installId: string, usage: Usage): Promise<void> {
    await this.#sql`
      select ella_desktop.record_usage(
        ${installId}::uuid, ${usage.hit}, ${usage.miss}, ${usage.completion},
        ${Math.round(usage.costMicroUsd)}
      )`;
  }

  async spentToday(): Promise<number> {
    const [row] = await this.#sql<{ spent: number }[]>`
      select coalesce(sum(cost_micro_usd), 0)::float8 as spent
        from ella_desktop.daily_usage
       where day = (now() at time zone 'utc')::date`;
    return Number(row.spent);
  }

  async keepTalk(installId: string, talk: Talk, perDay: number): Promise<boolean> {
    const [row] = await this.#sql<{ kept: boolean }[]>`
      select ella_desktop.keep_talk(
        ${installId}::uuid, ${perDay}, ${this.#sql.json(talk as never)}
      ) as kept`;
    return row.kept;
  }
  async claimNews(day: string): Promise<boolean> {
    const rows = await this.#sql`
      insert into ella_desktop.daily_news as kept (day) values (${day}::date)
      on conflict (day) do update set claimed_at = now(), failed_at = null
        where kept.story is null
          and (kept.failed_at is null
                 and kept.claimed_at < now() - make_interval(secs => ${NEWS_CLAIM_SECONDS})
               or kept.failed_at < now() - make_interval(secs => ${NEWS_RETRY_SECONDS}))
      returning day`;
    return rows.length === 1;
  }

  async keepNews(day: string, story: string | null): Promise<void> {
    if (story === null) {
      await this.#sql`
        update ella_desktop.daily_news set failed_at = now()
         where day = ${day}::date and story is null`;
    } else {
      await this.#sql`
        update ella_desktop.daily_news set story = ${story}, failed_at = null
         where day = ${day}::date and story is null`;
    }
  }

  async newsOf(day: string): Promise<KeptNews | "making" | null> {
    const [row] = await this.#sql<{ story: string | null; making: boolean }[]>`
      select story,
             failed_at is null
               and claimed_at >= now() - make_interval(secs => ${NEWS_CLAIM_SECONDS}) as making
        from ella_desktop.daily_news where day = ${day}::date`;
    if (row === undefined) return null;
    if (row.story !== null) return { day, story: row.story };
    return row.making ? "making" : null;
  }

  async latestNews(since: string, before: string): Promise<KeptNews | null> {
    const [row] = await this.#sql<{ day: string; story: string }[]>`
      select to_char(day, 'YYYY-MM-DD') as day, story from ella_desktop.daily_news
       where story is not null and day >= ${since}::date and day < ${before}::date
       order by day desc limit 1`;
    return row ?? null;
  }
}

/** The same books in memory, for tests. */
export class MemoryStore implements Store {
  readonly installs = new Map<string, Install & { tokenHash: string }>();
  readonly minutes = new Map<string, number>();
  readonly days = new Map<string, { requests: number; usage: Usage }>();
  readonly hours = new Map<string, number>();
  /** Kept talks by install and session, with the day each arrived. */
  readonly talks = new Map<string, { talk: Talk; day: string }>();
  /** What `now` reads, so a test can move the clock. */
  now = () => new Date();

  createInstall(tokenHash: string): Promise<Install> {
    const install = { id: crypto.randomUUID(), revoked: false, tokenHash };
    this.installs.set(install.id, install);
    return Promise.resolve({ id: install.id, revoked: false });
  }

  installByTokenHash(tokenHash: string): Promise<Install | null> {
    for (const install of this.installs.values()) {
      if (install.tokenHash === tokenHash) {
        return Promise.resolve({ id: install.id, revoked: install.revoked });
      }
    }
    return Promise.resolve(null);
  }

  admitInstall(ipKey: string, perHour: number): Promise<boolean> {
    const key = `${ipKey}@${this.now().toISOString().slice(0, 13)}`;
    const n = (this.hours.get(key) ?? 0) + 1;
    this.hours.set(key, n);
    return Promise.resolve(n <= perHour);
  }

  async admit(installId: string, limits: Limits): Promise<Admission> {
    if (await this.spentToday() >= Math.round(limits.dailyUsd * 1_000_000)) return "cap";

    const minute = `${installId}@${this.now().toISOString().slice(0, 16)}`;
    const n = (this.minutes.get(minute) ?? 0) + 1;
    this.minutes.set(minute, n);
    if (n > limits.perMinute) return Promise.resolve("minute");

    const day = this.#day(installId);
    day.requests += 1;
    if (day.requests > limits.perDay) return Promise.resolve("day");
    return Promise.resolve("ok");
  }

  recordUsage(installId: string, usage: Usage): Promise<void> {
    const day = this.#day(installId);
    day.usage.hit += usage.hit;
    day.usage.miss += usage.miss;
    day.usage.completion += usage.completion;
    day.usage.costMicroUsd += Math.round(usage.costMicroUsd);
    return Promise.resolve();
  }

  spentToday(): Promise<number> {
    const today = this.#today();
    let spent = 0;
    for (const [key, day] of this.days) {
      if (key.startsWith(`${today}/`)) spent += day.usage.costMicroUsd;
    }
    return Promise.resolve(spent);
  }

  keepTalk(installId: string, talk: Talk, perDay: number): Promise<boolean> {
    const key = `${installId}/${talk.session_id}`;
    const today = this.#today();
    let others = 0;
    for (const [other, kept] of this.talks) {
      if (other.startsWith(`${installId}/`) && other !== key && kept.day === today) others += 1;
    }
    if (others >= perDay) return Promise.resolve(false);
    this.talks.set(key, { talk, day: today });
    return Promise.resolve(true);
  }

  /** The day's news by day: its story, or null while it is made, and when it failed. */
  readonly news = new Map<
    string,
    { story: string | null; claimedAt: number; failedAt: number | null }
  >();

  claimNews(day: string): Promise<boolean> {
    const at = this.now().getTime();
    const kept = this.news.get(day);
    const free = kept === undefined ||
      (kept.story === null &&
        (kept.failedAt === null
          ? at - kept.claimedAt > NEWS_CLAIM_SECONDS * 1000
          : at - kept.failedAt > NEWS_RETRY_SECONDS * 1000));
    if (free) this.news.set(day, { story: null, claimedAt: at, failedAt: null });
    return Promise.resolve(free);
  }

  keepNews(day: string, story: string | null): Promise<void> {
    const kept = this.news.get(day);
    if (kept !== undefined && kept.story === null) {
      if (story === null) kept.failedAt = this.now().getTime();
      else {
        kept.story = story;
        kept.failedAt = null;
      }
    }
    return Promise.resolve();
  }

  newsOf(day: string): Promise<KeptNews | "making" | null> {
    const kept = this.news.get(day);
    if (kept === undefined) return Promise.resolve(null);
    if (kept.story !== null) return Promise.resolve({ day, story: kept.story });
    const making = kept.failedAt === null &&
      this.now().getTime() - kept.claimedAt <= NEWS_CLAIM_SECONDS * 1000;
    return Promise.resolve(making ? "making" : null);
  }

  latestNews(since: string, before: string): Promise<KeptNews | null> {
    const days = [...this.news.entries()]
      .filter(([day, kept]) => kept.story !== null && day >= since && day < before)
      .sort(([a], [b]) => (a < b ? 1 : -1));
    const [day, kept] = days[0] ?? [];
    return Promise.resolve(day === undefined ? null : { day, story: kept!.story! });
  }

  #today(): string {
    return this.now().toISOString().slice(0, 10);
  }

  #day(installId: string) {
    const key = `${this.#today()}/${installId}`;
    let day = this.days.get(key);
    if (day === undefined) {
      day = { requests: 0, usage: { hit: 0, miss: 0, completion: 0, costMicroUsd: 0 } };
      this.days.set(key, day);
    }
    return day;
  }
}
