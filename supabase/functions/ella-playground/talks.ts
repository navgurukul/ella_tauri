/**
 * Learners' finished talks, as reviewers read them in the Transcripts tab.
 * The laptops send them to ella-desktop, which keeps them for 90 days
 * (supabase/migrations/20261203120000_desktop_talks.sql). They are read here
 * through `ella_desktop_reader`, a login that can read that table and nothing
 * else, and only talks still within their 90 days.
 *
 * Nothing read is logged: a read is logged by the talk's id alone.
 */

import postgres from "postgres";

/** The reviewers' login. */
const READER = "ella_desktop_reader";
/** Talks in one page of the list. */
export const PAGE = 30;

/** One line of a talk. */
export interface TalkLine {
  speaker: "ella" | "learner";
  content: string;
  turn: number;
}

/** A talk as the list shows it. */
export interface TalkRow {
  /** `<install>~<session>`: the talk's id here. */
  id: string;
  /** The laptop it came from, by the start of its install id. */
  laptop: string;
  kind: string;
  topicLabel: string;
  level: string | null;
  step: number | null;
  skill: string | null;
  learnerName: string | null;
  learnerAge: number | null;
  appVersion: string | null;
  startedAt: string;
  endedAt: string;
  /** The learner's answers in it. */
  answers: number;
  skillsGrown: { label: string; count: number }[] | null;
}

/** A talk as it is read: the list's row, and every line. */
export interface TalkView extends TalkRow {
  lines: TalkLine[];
}

export interface TalkPage {
  talks: TalkRow[];
  /** What to pass as `before` for the page after; null on the last. */
  next: string | null;
}

export interface TalkReader {
  /** Talks ended before `before` (an ISO time), newest first; the newest without it. */
  list(before: string | null): Promise<TalkPage>;
  /** One talk; null when there is none (or it is past its 90 days). */
  talk(id: string): Promise<TalkView | null>;
}

/** Runs one query with its parameters and gives back its rows. */
export type Query = (text: string, params: unknown[]) => Promise<Record<string, unknown>[]>;

const COLUMNS = `
  install_id::text as install_id, session_id, kind, topic_label, level, step, skill,
  learner_name, learner_age, app_version, started_at, ended_at, skills_grown,
  (select count(*) from jsonb_array_elements(lines) as line
    where line->>'speaker' = 'learner')::int as answers`;

/** A reader over `query`, a connection as `ella_desktop_reader`; for tests and the live one alike. */
export function queryTalks(query: Query): TalkReader {
  return {
    async list(before) {
      const rows = await query(
        `select ${COLUMNS} from ella_desktop.talks
          where $1::timestamptz is null or ended_at < $1::timestamptz
          order by ended_at desc, session_id
          limit ${PAGE + 1}`,
        [before],
      );
      const talks = rows.slice(0, PAGE).map(row);
      return { talks, next: rows.length > PAGE ? talks.at(-1)!.endedAt : null };
    },
    async talk(id) {
      const parts = idParts(id);
      if (parts === null) return null;
      const rows = await query(
        `select ${COLUMNS}, lines from ella_desktop.talks
          where install_id = $1::uuid and session_id = $2`,
        parts,
      );
      if (rows.length === 0) return null;
      return { ...row(rows[0]), lines: rows[0].lines as TalkLine[] };
    },
  };
}

/** `<install>~<session>` read back; null for anything else. */
export function idParts(id: string): [string, string] | null {
  const at = id.indexOf("~");
  const install = id.slice(0, at);
  const session = id.slice(at + 1);
  if (at < 0 || !/^[0-9a-f-]{36}$/.test(install) || session === "" || session.length > 100) {
    return null;
  }
  return [install, session];
}

function row(raw: Record<string, unknown>): TalkRow {
  const time = (value: unknown) => new Date(value as string | Date).toISOString();
  const number = (value: unknown) => (value === null || value === undefined ? null : Number(value));
  return {
    id: `${raw.install_id}~${raw.session_id}`,
    laptop: String(raw.install_id).slice(0, 6),
    kind: raw.kind as string,
    topicLabel: raw.topic_label as string,
    level: (raw.level as string | null) ?? null,
    step: number(raw.step),
    skill: (raw.skill as string | null) ?? null,
    learnerName: (raw.learner_name as string | null) ?? null,
    learnerAge: number(raw.learner_age),
    appVersion: (raw.app_version as string | null) ?? null,
    startedAt: time(raw.started_at),
    endedAt: time(raw.ended_at),
    answers: Number(raw.answers),
    skillsGrown: (raw.skills_grown as TalkRow["skillsGrown"]) ?? null,
  };
}

/**
 * The reader's URL: the database's, with the reader's login in place of the
 * owner's. On Supabase's pooler a login is named with the project after a dot
 * (`postgres.abcd`), so the reader's is too. Null without either part.
 */
export function readerUrl(ownerUrl: string, password: string): string | null {
  if (ownerUrl === "" || password === "") return null;
  let url: URL;
  try {
    url = new URL(ownerUrl);
  } catch {
    return null;
  }
  if (url.protocol !== "postgres:" && url.protocol !== "postgresql:") return null;
  const tenant = decodeURIComponent(url.username).split(".").slice(1).join(".");
  url.username = tenant === "" ? READER : `${READER}.${tenant}`;
  url.password = encodeURIComponent(password);
  return url.toString();
}

/** The live reader, through the reader's login; null when it is not set up. */
export function pgTalks(ownerUrl: string, password: string): TalkReader | null {
  const url = readerUrl(ownerUrl, password);
  if (url === null) return null;
  let sql: postgres.Sql | undefined;
  // Connected when first asked, so a worker that never shows a talk never connects.
  const pool = () => {
    if (sql !== undefined) return sql;
    const host = new URL(url).hostname;
    const local = ["localhost", "127.0.0.1", "[::1]"].includes(host);
    sql = postgres(url, {
      ssl: local ? "prefer" : "require",
      prepare: false,
      max: 2,
      connect_timeout: 10,
      idle_timeout: 20,
      fetch_types: false,
      onnotice: () => {},
    });
    return sql;
  };
  return queryTalks(async (text, params) =>
    await pool().begin(
      "read only",
      (tx) => tx.unsafe(text, params as postgres.ParameterOrJSON<never>[]),
    ) as Record<string, unknown>[]
  );
}

/** Whether `error` says the reader's login is missing, refused or not allowed what it needs. */
export function notSetUp(error: unknown): boolean {
  const { code, message } = (error ?? {}) as { code?: unknown; message?: unknown };
  if (["28P01", "28000", "42501"].includes(code as string)) return true;
  return typeof message === "string" &&
    /user not found|password authentication failed|role "?ella_desktop_reader"? does not exist/i
      .test(message);
}
