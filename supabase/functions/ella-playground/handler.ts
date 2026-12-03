/**
 * The playground's HTTP side. One passcode, shared by everyone who uses it,
 * comes with every request. CORS is open to any page, since the passcode is
 * what keeps it closed and it holds no cookies. The routes the page calls:
 *
 *   GET  /catalog   the levels, steps, skills and topics to choose from
 *   POST /prompts   the app's own prompts for a setup, to start editing from
 *   POST /start     a talk's or a lesson's first line
 *   POST /turn      Ella's reply to the learner's latest answer
 *   POST /end       what the app makes of it when it ends: scores and recap
 *
 * Nothing said in a talk is logged, nor any prompt: only each request's
 * route, status and time.
 */

import type { Chat } from "./llm.ts";
import { PlaygroundError } from "./llm.ts";
import {
  end,
  prompts,
  readAnswer,
  readEdits,
  readJudged,
  readLines,
  readSetup,
  start,
  turn,
} from "./playground.ts";
import { catalog } from "./prompts.ts";

/** The header the passcode comes in. */
export const KEY_HEADER = "x-playground-key";

/** The largest request taken: a long talk and three long prompts fit well inside. */
const BODY_MAX_BYTES = 256_000;

export interface HandlerOptions {
  /** The one passcode; empty: every request but /healthz is refused. */
  passcode: string;
  chat: Chat;
  /** Requests one address may make in a minute. */
  perMinute: number;
  /** Milliseconds, for the per-minute limit. */
  now?: () => number;
}

export function createHandler(options: HandlerOptions): (request: Request) => Promise<Response> {
  const now = options.now ?? (() => Date.now());
  const seen = new Map<string, number[]>();

  return async (request) => {
    if (request.method === "OPTIONS") return withCors(new Response(null, { status: 204 }));
    const path = routeOf(request);
    if (request.method === "GET" && path === "/healthz") {
      return withCors(new Response("ok", { headers: { "content-type": "text/plain" } }));
    }
    if (options.passcode === "") {
      return failure(
        503,
        "The playground is not set up yet: its passcode is missing on the server.",
      );
    }
    if (!sameText(request.headers.get(KEY_HEADER) ?? "", options.passcode)) {
      return failure(401, "That passcode is not right.");
    }
    if (tooMany(seen, addressOf(request), now(), options.perMinute)) {
      return failure(429, "That is a lot of requests at once. Wait a minute, then try again.");
    }

    const started = now();
    let status = 200;
    try {
      if (request.method === "GET" && path === "/catalog") return json(catalog());
      if (request.method !== "POST" || !["/prompts", "/start", "/turn", "/end"].includes(path)) {
        status = 404;
        return failure(404, "The playground has no such page.");
      }
      const body = await readBody(request);
      const setup = readSetup(body.setup);
      if (path === "/prompts") return json(prompts(setup));
      const edits = readEdits(body.prompts);
      if (path === "/start") return json(await start(options.chat, setup, edits));
      const lines = readLines(body.lines);
      if (path === "/end") return json(await end(options.chat, setup, edits, lines));
      if (lines.at(-1)!.speaker !== "ella") {
        throw new PlaygroundError(400, "Ella's line comes before the learner's next answer.");
      }
      const answer = readAnswer(body.learnerText);
      return json(
        await turn(options.chat, setup, edits, lines, answer, readJudged(body.judged)),
      );
    } catch (e) {
      if (e instanceof PlaygroundError) {
        status = e.status;
        return failure(e.status, e.message);
      }
      status = 500;
      // Only the error's name: its message may quote what was said.
      console.error("playground failed", { path, error: e instanceof Error ? e.name : typeof e });
      return failure(500, "Something went wrong on the server. Try again.");
    } finally {
      console.info("playground", { path, status, ms: Math.round(now() - started) });
    }
  };
}

/**
 * The route asked for, without the function's own name: Supabase passes
 * `/ella-playground/turn`, a local run `/turn`.
 */
function routeOf(request: Request): string {
  const path = new URL(request.url).pathname
    .replace(/^\/functions\/v1/, "")
    .replace(/^\/ella-playground/, "");
  return path.replace(/\/+$/, "") || "/";
}

async function readBody(request: Request): Promise<Record<string, unknown>> {
  const raw = await request.text();
  if (new TextEncoder().encode(raw).length > BODY_MAX_BYTES) {
    throw new PlaygroundError(413, "That request is too large for the playground.");
  }
  let body: unknown;
  try {
    body = JSON.parse(raw);
  } catch {
    throw new PlaygroundError(400, "The request is not JSON.");
  }
  if (body === null || typeof body !== "object" || Array.isArray(body)) {
    throw new PlaygroundError(400, "The request must be a JSON object.");
  }
  return body as Record<string, unknown>;
}

/** Whether `address` has made too many requests in the last minute; counts this one. */
function tooMany(
  seen: Map<string, number[]>,
  address: string,
  at: number,
  perMinute: number,
): boolean {
  const recent = (seen.get(address) ?? []).filter((t) => at - t < 60_000);
  recent.push(at);
  seen.set(address, recent);
  if (seen.size > 1_000) {
    for (const [key, times] of seen) {
      if (times.every((t) => at - t >= 60_000)) seen.delete(key);
    }
  }
  return recent.length > perMinute;
}

function addressOf(request: Request): string {
  return request.headers.get("x-forwarded-for")?.split(",")[0].trim() || "local";
}

/** Whether `a` and `b` are the same, taking as long whichever character differs. */
function sameText(a: string, b: string): boolean {
  const x = new TextEncoder().encode(a);
  const y = new TextEncoder().encode(b);
  let differ = x.length ^ y.length;
  for (let i = 0; i < Math.max(x.length, y.length); i++) differ |= (x[i] ?? 0) ^ (y[i] ?? 0);
  return differ === 0;
}

function json(body: unknown, status = 200): Response {
  return withCors(
    new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } }),
  );
}

function failure(status: number, message: string): Response {
  return json({ error: message }, status);
}

function withCors(response: Response): Response {
  const headers = new Headers(response.headers);
  headers.set("access-control-allow-origin", "*");
  headers.set("access-control-allow-methods", "GET, POST, OPTIONS");
  headers.set("access-control-allow-headers", `content-type, ${KEY_HEADER}`);
  headers.set("access-control-max-age", "600");
  return new Response(response.body, { status: response.status, headers });
}
