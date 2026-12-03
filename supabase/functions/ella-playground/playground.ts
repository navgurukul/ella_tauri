/**
 * A playground talk or lesson, asked of DeepSeek exactly as the app asks it,
 * but for the prompts a designer has edited. Every request is built by the
 * app's own code (`prompts.ts`); an edited prompt replaces only the first
 * system message, what Ella or a judge is told, and everything the app adds
 * on some turns (the aim, the closing and pacing notes, a rewrite) stays the
 * app's. Unedited, a request is the app's byte for byte.
 */

import { type Ask, type Chat, PlaygroundError } from "./llm.ts";
import {
  appPrompts,
  catalog,
  type ChatMessage,
  correctionAsk,
  type Finished,
  lessonOpening,
  lessonOpeningLine,
  lessonReply,
  lessonTurn,
  type Line,
  type Prompts,
  recap,
  scoreAsk,
  scoreRead,
  type Setup,
  talkOpening,
  talkReply,
  talkTurn,
} from "./prompts.ts";

/**
 * How the app asks each request (src-tauri/src/infrastructure/engines.rs):
 * a talk's reply within `CLOUD_REPLY_TOKENS`, a lesson's within
 * `LESSON_BUDGET`, and the judges at 0.1 in JSON, the score judge within 320.
 */
export const TALK_REPLY: Ask = { maxTokens: 80, temperature: 0.65, json: false };
export const LESSON_REPLY: Ask = { maxTokens: 140, temperature: 0.65, json: false };
export const SCORE_JUDGE: Ask = { maxTokens: 320, temperature: 0.1, json: true };
const JUDGE_TEMPERATURE = 0.1;
/** A judge whose answer cannot be read is asked once more, as in the app. */
const JUDGE_ATTEMPTS = 2;

export const MAX_LINES = 80;
export const MAX_LINE_CHARS = 2_000;
export const MAX_PROMPT_CHARS = 40_000;

/** One request the model was asked, for the page to show. */
export interface Sent {
  /** Which request: `opening`, `reply`, `rewrite`, `score` or `correct`. */
  what: string;
  messages: ChatMessage[];
  /** Whether a designer's prompt replaced the app's in it. */
  edited: boolean;
  answer: string;
}

export interface Started {
  line: string;
  sent: Sent[];
}

export interface Replied {
  text: string;
  /** The notes the app added on this turn, as the model was told them. */
  notes: { closing?: string | null; aim?: string | null; pacing?: string };
  /** A talk's: the question its first reply asked again, and so was written again. */
  repeated?: string;
  /** A lesson's: her mark on the answer, and whether the lesson closes on it. */
  used?: boolean | null;
  over: boolean;
  sent: Sent[];
}

export interface Ended {
  /** The skills the score judge saw, with how sure it was. */
  scores: { key: string; text: string; sure: number }[] | null;
  notes: { wentWell: string[]; fixes: { said: string; better: string }[] | null } | null;
  grown: { label: string; count: number }[] | null;
  sent: Sent[];
}

/** The app's own prompts for a setup, to start editing from. */
export function prompts(setup: Setup): Prompts {
  return appPrompts(setup);
}

/** A talk's or a lesson's first line. A lesson's is written by the model. */
export async function start(chat: Chat, setup: Setup, edits: Partial<Prompts>): Promise<Started> {
  if (setup.kind === "talk") return { line: talkOpening(setup), sent: [] };
  const opening = lessonOpening({ ...setup, skill: setup.skill! });
  const sent = [await ask(chat, "opening", opening.messages, edits.ella, LESSON_REPLY)];
  return { line: lessonOpeningLine({ ...setup, skill: setup.skill! }, sent[0].answer), sent };
}

/**
 * Ella's reply to the learner's latest answer. `judged` is her mark on each
 * earlier answer of a lesson, by line id, as `turn` gave it.
 */
export async function turn(
  chat: Chat,
  setup: Setup,
  edits: Partial<Prompts>,
  lines: Line[],
  learnerText: string,
  judged: Record<string, boolean>,
): Promise<Replied> {
  if (setup.kind === "lesson") {
    const asked = lessonTurn({ ...setup, skill: setup.skill!, lines, judged, learnerText });
    const sent = [await ask(chat, "reply", asked.messages, edits.ella, LESSON_REPLY)];
    const { text, used, over } = lessonReply(asked.turn, sent[0].answer);
    return { text, used, over, notes: { pacing: asked.pacing }, sent };
  }
  const talk = { ...setup, lines, learnerText };
  const asked = talkTurn(talk);
  const notes = { closing: asked.closing, aim: asked.aim };
  // As the app: a free talk closes on its last paced answer.
  const over = asked.turn >= catalog().talkTurns;
  const sent = [await ask(chat, "reply", asked.messages, edits.ella, TALK_REPLY)];
  const first = talkReply(talk, sent[0].answer);
  if ("text" in first) return { text: first.text, notes, over, sent };
  sent.push(await ask(chat, "rewrite", first.rewrite, edits.ella, TALK_REPLY));
  const second = talkReply(talk, sent[0].answer, sent[1].answer);
  if (!("text" in second)) throw new PlaygroundError(500, "The rewrite was not settled.");
  return { text: second.text, repeated: first.repeated, notes, over, sent };
}

/** What the app makes of a talk or lesson once it ends: its scores and its recap. */
export async function end(
  chat: Chat,
  setup: Setup,
  edits: Partial<Prompts>,
  lines: Line[],
): Promise<Ended> {
  const finished: Finished = { level: setup.level, step: setup.step, lines };
  const sent: Sent[] = [];

  const score = scoreAsk(finished);
  let scores: Record<string, number> | null = null;
  if (score.messages !== null) {
    for (let attempt = 0; attempt < JUDGE_ATTEMPTS && scores === null; attempt++) {
      sent.push(await ask(chat, "score", score.messages, edits.score, SCORE_JUDGE));
      scores = scoreRead(finished, sent.at(-1)!.answer);
    }
  }

  const correction = correctionAsk(finished);
  const recapOf = (corrected?: string) =>
    recap({
      ...finished,
      topicId: setup.topicId,
      skill: setup.skill,
      lesson: setup.kind === "lesson",
      scores,
      corrected,
    });
  let summary = recapOf();
  if (correction !== null && correction.answers.length > 0) {
    const judge = { maxTokens: correction.maxTokens, temperature: JUDGE_TEMPERATURE, json: true };
    for (let attempt = 0; attempt < JUDGE_ATTEMPTS; attempt++) {
      sent.push(await ask(chat, "correct", correction.messages, edits.correct, judge));
      summary = recapOf(sent.at(-1)!.answer);
      if (summary.notes?.fixes !== null) break;
    }
  }

  return {
    scores: scores === null ? null : score.skills
      .filter((skill) => skill.key in scores!)
      .map((skill) => ({ ...skill, sure: scores![skill.key] })),
    notes: summary.notes,
    grown: summary.grown,
    sent,
  };
}

/** `messages` asked of the model, its instructions replaced by `edit` when there is one. */
async function ask(
  chat: Chat,
  what: string,
  messages: ChatMessage[],
  edit: string | undefined,
  how: Ask,
): Promise<Sent> {
  const edited = edit !== undefined && edit !== messages[0].content;
  const asked = edited ? [{ ...messages[0], content: edit }, ...messages.slice(1)] : messages;
  return { what, messages: asked, edited, answer: await chat(asked, how) };
}

// ---------------------------------------------------------------------------
// Reading what the page sent. Anything wrong is the page's to fix: a 400 that
// says what.

const bad = (message: string) => new PlaygroundError(400, message);

export function readSetup(raw: unknown): Setup {
  const input = object(raw, "setup");
  const kind = input.kind;
  if (kind !== "talk" && kind !== "lesson") throw bad("setup.kind must be talk or lesson");
  const { levels, topics } = catalog();
  const level = levels.find((level) => level.code === input.level);
  if (level === undefined) throw bad("setup.level must be a level the curriculum has");
  const step = input.step;
  if (typeof step !== "number" || !level.steps.some((s) => s.number === step)) {
    throw bad("setup.step must be a step of that level");
  }
  if (!topics.some((topic) => topic.id === input.topicId)) {
    throw bad("setup.topicId must be a topic the catalogue has");
  }
  const skills = levels.flatMap((l) => l.steps.flatMap((s) => s.skills.map((k) => k.key)));
  const skill = input.skill ?? undefined;
  if (skill !== undefined && !skills.includes(skill as string)) {
    throw bad("setup.skill must be a skill the curriculum has");
  }
  if (kind === "lesson" && skill === undefined) throw bad("a lesson teaches a skill");
  const age = input.age ?? undefined;
  if (
    age !== undefined && (!Number.isInteger(age) || (age as number) < 5 || (age as number) > 99)
  ) {
    throw bad("setup.age must be a whole number of years");
  }
  const strengths = input.strengths ?? undefined;
  if (
    strengths !== undefined &&
    (!Array.isArray(strengths) || strengths.some((s) => typeof s !== "string"))
  ) {
    throw bad("setup.strengths must be a list of words");
  }
  return {
    kind,
    learnerName: text(input.learnerName, "setup.learnerName", 40),
    age: age as number | undefined,
    topicId: input.topicId as string,
    level: level.code,
    step,
    skill: skill as string | undefined,
    strengths: strengths as string[] | undefined,
  };
}

/** The designer's prompts; a prompt left out is the app's. */
export function readEdits(raw: unknown): Partial<Prompts> {
  if (raw === undefined || raw === null) return {};
  const input = object(raw, "prompts");
  const edits: Partial<Prompts> = {};
  for (const name of ["ella", "score", "correct"] as const) {
    if (input[name] !== undefined && input[name] !== null) {
      edits[name] = text(input[name], `prompts.${name}`, MAX_PROMPT_CHARS);
    }
  }
  return edits;
}

/** The talk so far: from Ella's first line, at most `MAX_LINES`. */
export function readLines(raw: unknown): Line[] {
  if (!Array.isArray(raw) || raw.length === 0 || raw.length > MAX_LINES) {
    throw bad(`lines must hold 1 to ${MAX_LINES} lines`);
  }
  const lines = raw.map((line, index) => {
    const input = object(line, `lines[${index}]`);
    if (input.speaker !== "ella" && input.speaker !== "learner") {
      throw bad(`lines[${index}].speaker must be ella or learner`);
    }
    const id = input.id ?? undefined;
    if (id !== undefined && (typeof id !== "string" || id.length > 64)) {
      throw bad(`lines[${index}].id must be a short string`);
    }
    return {
      speaker: input.speaker,
      content: text(input.content, `lines[${index}].content`, MAX_LINE_CHARS),
      ...(id === undefined ? {} : { id }),
    } as Line;
  });
  if (lines[0].speaker !== "ella") throw bad("a talk starts with Ella's line");
  return lines;
}

/** A lesson's marks so far, by line id. */
export function readJudged(raw: unknown): Record<string, boolean> {
  if (raw === undefined || raw === null) return {};
  const input = object(raw, "judged");
  for (const [id, used] of Object.entries(input)) {
    if (typeof used !== "boolean") throw bad(`judged.${id} must be true or false`);
  }
  return input as Record<string, boolean>;
}

export function readAnswer(raw: unknown): string {
  return text(raw, "learnerText", MAX_LINE_CHARS);
}

function object(raw: unknown, name: string): Record<string, unknown> {
  if (raw === null || typeof raw !== "object" || Array.isArray(raw)) {
    throw bad(`${name} must be an object`);
  }
  return raw as Record<string, unknown>;
}

function text(raw: unknown, name: string, max: number): string {
  if (typeof raw !== "string" || raw.trim() === "" || raw.length > max) {
    throw bad(`${name} must be text of at most ${max} characters`);
  }
  return raw;
}
