/**
 * Ella Desktop's prompt playground, as one Supabase Edge Function: a prompt
 * designer's page talks to Ella here with prompts they have edited, and every
 * request is the app's own (`playground.ts`, over the app's code built for
 * Deno, `prompts.ts`). The routes are in `handler.ts`.
 */

import { configFromEnv } from "./config.ts";
import { createHandler } from "./handler.ts";
import { deepSeek } from "./llm.ts";
import { pgTalks } from "./talks.ts";

const config = configFromEnv();

if (config.passcode === "") {
  console.warn("PLAYGROUND_PASSCODE is not set — every request is refused.");
}
if (config.llm.apiKey === "") {
  console.warn("DEEPSEEK_API_KEY is not set — the playground can open a talk but not reply.");
} else {
  console.info("DeepSeek configured", { base_url: config.llm.baseUrl, model: config.llm.model });
}

// Learners' talks, through the reviewers' read-only login.
const talks = pgTalks(config.databaseUrl, config.readerPassword);
if (talks === null) {
  console.warn("PLAYGROUND_READER_PASSWORD is not set — transcripts are not set up.");
}

const port = Deno.env.get("PLAYGROUND_PORT");
Deno.serve(
  port === undefined ? {} : { port: Number(port) },
  createHandler({
    passcode: config.passcode,
    chat: deepSeek(config.llm),
    perMinute: config.perMinute,
    talks,
  }),
);
