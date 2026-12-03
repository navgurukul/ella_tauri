// The app's own prompt code (src-tauri/crates/ella-prompts), built for Deno by
// scripts/build-prompts-wasm.sh. Every call into it is JSON text both ways;
// this reads it back as the playground's types.
import * as wasm from "./wasm/ella_prompts_wasm.js";

export interface Skill {
  /** The progress key, `A1:U2-GRA-01`. */
  key: string;
  label: string;
  /** "I can …", as the curriculum words it. */
  text: string;
}

export interface Step {
  number: number;
  title: string;
  focus: string;
  skills: Skill[];
}

export interface Level {
  /** The CEFR code, `A0` to `C1`. */
  code: string;
  name: string;
  goal: string;
  steps: Step[];
}

export interface Topic {
  id: string;
  label: string;
  kind: string;
  levels: string[];
  minAge: number;
}

export interface Catalog {
  levels: Level[];
  topics: Topic[];
  /** The learner turns a free talk is paced over. */
  talkTurns: number;
  /** The answer a lesson starts ending on, and the one it says goodbye by. */
  lessonEndingAt: number;
  lessonGoodbyeBy: number;
}

export function catalog(): Catalog {
  return JSON.parse(wasm.catalog());
}

/** One line of a talk. `id` is what a lesson's marks are kept by. */
export interface Line {
  speaker: "ella" | "learner";
  content: string;
  id?: string;
}

/** Who a talk is with, and what it is on. */
export interface TalkSetup {
  learnerName: string;
  topicId: string;
  /** The CEFR code it is pitched at. */
  level: string;
  /** The progress key of the skill it aims at, if any. */
  skill?: string;
}

/** A free talk's turn: the talk so far, from Ella's opening, and the latest answer. */
export interface TalkTurn extends TalkSetup {
  lines: Line[];
  learnerText: string;
}

/** A chat message, as the cloud's model is asked. */
export interface ChatMessage {
  role: "system" | "user" | "assistant";
  content: string;
}

export interface TalkAsk {
  messages: ChatMessage[];
  /** Which of the learner's answers this is, from 1. */
  turn: number;
  /** The closing note on the talk's last two replies. */
  closing: string | null;
  /** The note on the skill, on the replies that aim at it. */
  aim: string | null;
}

/** What becomes of a reply: the line Ella says, or a rewrite to ask for. */
export type TalkOutcome =
  | { text: string; rewritten: boolean }
  | { repeated: string; rewrite: ChatMessage[] };

export function talkOpening(setup: TalkSetup): string {
  return JSON.parse(wasm.talkOpening(JSON.stringify(setup))).line;
}

export function talkTurn(turn: TalkTurn): TalkAsk {
  return JSON.parse(wasm.talkTurn(JSON.stringify(turn)));
}

/** `rewrite` is the model's second try, once a first `reply` came back as a rewrite. */
export function talkReply(turn: TalkTurn, reply: string, rewrite?: string): TalkOutcome {
  return JSON.parse(wasm.talkReply(JSON.stringify({ ...turn, reply, rewrite })));
}

/** Who a lesson is with, and the skill it teaches. */
export interface LessonSetup {
  learnerName: string;
  age?: number;
  topicId: string;
  /** The CEFR code it is pitched at. */
  level: string;
  /** The progress key of the skill it teaches. */
  skill: string;
  /** What grew in the latest talks, which she opens on. Left out for a stuck skill. */
  strengths?: string[];
}

/** A lesson's turn: the lesson so far, Ella's marks by line id, and the latest answer. */
export interface LessonTurn extends LessonSetup {
  lines: Line[];
  judged?: Record<string, boolean>;
  learnerText: string;
}

export interface LessonOpeningAsk {
  messages: ChatMessage[];
  /** The line the app opens on when the model writes nothing sayable. */
  scripted: string;
}

export interface LessonAsk {
  messages: ChatMessage[];
  /** Which of the learner's answers this is, from 1. */
  turn: number;
  /** This turn's pacing note, just before the answer. */
  pacing: string;
}

export interface LessonOutcome {
  text: string;
  /** Her mark on the answer: whether it used the skill well, `null` for none. */
  used: boolean | null;
  goodbye: boolean;
  /** The lesson closes on this reply. */
  over: boolean;
}

export function lessonOpening(setup: LessonSetup): LessonOpeningAsk {
  return JSON.parse(wasm.lessonOpening(JSON.stringify(setup)));
}

export function lessonOpeningLine(setup: LessonSetup, written: string): string {
  return JSON.parse(wasm.lessonOpeningLine(JSON.stringify(setup), written)).line;
}

export function lessonTurn(turn: LessonTurn): LessonAsk {
  return JSON.parse(wasm.lessonTurn(JSON.stringify(turn)));
}

/** `turn` is the answer the reply is to, from 1. */
export function lessonReply(turn: number, written: string): LessonOutcome {
  return JSON.parse(wasm.lessonReply(turn, written));
}

/** A finished talk, and where the learner stood in the curriculum for it. */
export interface Finished {
  /** The CEFR code of the learner's level, and their step in it. */
  level: string;
  step: number;
  lines: Line[];
}

export interface ScoreAsk {
  /** The skills in play at that step, as the judge is asked about them. */
  skills: { key: string; text: string }[];
  /** `null` when no skills are in play. */
  messages: ChatMessage[] | null;
}

export interface CorrectionAsk {
  /** The answers worth correcting. */
  answers: string[];
  messages: ChatMessage[];
  maxTokens: number;
}

export interface RecapAsk extends Finished {
  topicId: string;
  /** The progress key of the skill the talk aimed at. */
  skill?: string;
  lesson?: boolean;
  /** `scoreRead`'s scores. */
  scores?: Record<string, number> | null;
  /** The correction judge's answer to `correctionAsk`. */
  corrected?: string;
}

export interface Fix {
  said: string;
  better: string;
}

export interface Recap {
  /** `null` for a talk too short for notes. */
  notes: { wentWell: string[]; fixes: Fix[] | null } | null;
  /** The skills that grew, for a learner new to them; `null` when unscored. */
  grown: { label: string; count: number }[] | null;
}

export function scoreAsk(finished: Finished): ScoreAsk {
  return JSON.parse(wasm.scoreAsk(JSON.stringify(finished)));
}

/** The skills the judge's `answer` showed, by progress key; `null` when it could not be read. */
export function scoreRead(finished: Finished, answer: string): Record<string, number> | null {
  return JSON.parse(wasm.scoreRead(JSON.stringify(finished), answer)).scores;
}

/** `null` for a talk too short for notes, which is not corrected. */
export function correctionAsk(finished: Finished): CorrectionAsk | null {
  return JSON.parse(wasm.correctionAsk(JSON.stringify(finished)));
}

export function recap(ask: RecapAsk): Recap {
  return JSON.parse(wasm.recap(JSON.stringify(ask)));
}

/** A playground talk or lesson, as it is set up. */
export interface Setup {
  kind: "talk" | "lesson";
  learnerName: string;
  age?: number;
  topicId: string;
  /** The CEFR code of the learner's level, and their step in it. */
  level: string;
  step: number;
  /** The skill aimed at: required for a lesson, optional for a talk. */
  skill?: string;
  /** A lesson's strengths; left out for a stuck skill. */
  strengths?: string[];
}

/** The prompts a designer edits: what Ella is told, and the two judges. */
export interface Prompts {
  ella: string;
  score: string;
  correct: string;
}

/** The app's own prompts for a setup, to start editing from. */
export function appPrompts(setup: Setup): Prompts {
  return JSON.parse(wasm.appPrompts(JSON.stringify(setup)));
}
