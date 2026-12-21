/**
 * A finished talk a laptop sends for review (`POST /v1/talks`), checked. Only
 * these fields are kept (`supabase/migrations/20261203120000_desktop_talks.sql`);
 * anything else in the body is dropped. `news` is a News talk's
 * (`supabase/migrations/20261215120000_desktop_talks_news.sql`).
 */

import { ApiError } from "./errors.ts";

export const KINDS = [
  "talk",
  "lesson",
  "chore",
  "word",
  "placement",
  "news",
  "guess",
  "chain",
] as const;
const MAX_LINES = 120;
const MAX_LINE_CHARS = 4_000;
const MAX_SKILLS = 10;

export interface TalkLine {
  speaker: "ella" | "learner";
  content: string;
  turn: number;
}

export interface Talk {
  session_id: string;
  kind: (typeof KINDS)[number];
  topic_id: string;
  topic_label: string;
  level: string | null;
  step: number | null;
  skill: string | null;
  learner_name: string | null;
  learner_age: number | null;
  app_version: string | null;
  started_at: string;
  ended_at: string;
  lines: TalkLine[];
  skills_grown: { label: string; count: number }[] | null;
}

const bad = (message: string) => new ApiError("bad_request", message);

export function readTalk(body: unknown): Talk {
  if (typeof body !== "object" || body === null || Array.isArray(body)) {
    throw bad("the body must be a JSON object");
  }
  const input = body as Record<string, unknown>;
  const kind = input.kind;
  if (!KINDS.includes(kind as Talk["kind"])) throw bad(`kind must be one of ${KINDS.join(", ")}`);
  const started = time(input.started_at, "started_at");
  const ended = time(input.ended_at, "ended_at");
  if (Date.parse(ended) < Date.parse(started)) throw bad("ended_at is before started_at");
  if (Date.parse(ended) > Date.now() + 10 * 60_000) throw bad("ended_at is in the future");

  const raw = input.lines;
  if (!Array.isArray(raw) || raw.length === 0 || raw.length > MAX_LINES) {
    throw bad(`lines must hold 1 to ${MAX_LINES} lines`);
  }
  const lines = raw.map((line, index): TalkLine => {
    if (typeof line !== "object" || line === null) throw bad(`lines[${index}] must be an object`);
    const { speaker, content, turn } = line as Record<string, unknown>;
    if (speaker !== "ella" && speaker !== "learner") {
      throw bad(`lines[${index}].speaker must be ella or learner`);
    }
    if (typeof content !== "string" || content.length > MAX_LINE_CHARS) {
      throw bad(`lines[${index}].content must be text of at most ${MAX_LINE_CHARS} characters`);
    }
    if (!Number.isInteger(turn) || (turn as number) < 0 || (turn as number) > 1_000) {
      throw bad(`lines[${index}].turn must be a whole number`);
    }
    return { speaker, content, turn: turn as number };
  });

  const grown = input.skills_grown ?? null;
  if (
    grown !== null &&
    (!Array.isArray(grown) || grown.length > MAX_SKILLS ||
      grown.some((skill) =>
        typeof skill?.label !== "string" || skill.label.length > 80 ||
        !Number.isInteger(skill.count)
      ))
  ) {
    throw bad(`skills_grown must be up to ${MAX_SKILLS} {label, count}`);
  }

  const step = input.step ?? null;
  if (step !== null && (!Number.isInteger(step) || (step as number) < 1 || (step as number) > 9)) {
    throw bad("step must be a whole number from 1 to 9");
  }
  const age = input.learner_age ?? null;
  if (age !== null && (!Number.isInteger(age) || (age as number) < 3 || (age as number) > 120)) {
    throw bad("learner_age must be a whole number of years");
  }

  return {
    session_id: text(input.session_id, "session_id", 100),
    kind: kind as Talk["kind"],
    topic_id: text(input.topic_id, "topic_id", 100),
    topic_label: text(input.topic_label, "topic_label", 200),
    level: optional(input.level, "level", 8),
    step: step as number | null,
    skill: optional(input.skill, "skill", 64),
    // A first name: the rest of a name, if one was typed, is not kept.
    learner_name: optional(input.learner_name, "learner_name", 80)?.trim().split(/\s+/)[0] ?? null,
    learner_age: age as number | null,
    app_version: optional(input.app_version, "app_version", 32),
    started_at: started,
    ended_at: ended,
    lines,
    skills_grown: grown as Talk["skills_grown"],
  };
}

function text(raw: unknown, name: string, max: number): string {
  if (typeof raw !== "string" || raw.trim() === "" || raw.length > max) {
    throw bad(`${name} must be text of at most ${max} characters`);
  }
  return raw;
}

function optional(raw: unknown, name: string, max: number): string | null {
  return raw === undefined || raw === null ? null : text(raw, name, max);
}

function time(raw: unknown, name: string): string {
  if (typeof raw !== "string" || Number.isNaN(Date.parse(raw))) {
    throw bad(`${name} must be a date and time`);
  }
  return new Date(raw).toISOString();
}
