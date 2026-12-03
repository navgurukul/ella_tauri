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
