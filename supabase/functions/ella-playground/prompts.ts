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
