import { assert, assertEquals } from "@std/assert";
import { createHandler, KEY_HEADER } from "../handler.ts";
import type { Chat } from "../llm.ts";
import type { TalkReader } from "../talks.ts";

const SETUP = { kind: "talk", learnerName: "Asha", topicId: "street-food", level: "A2", step: 1 };
const replying: Chat = () => Promise.resolve("Vada pav sounds tasty. Who were you with?");

function handler(options: { passcode?: string; perMinute?: number } = {}) {
  return createHandler({
    passcode: options.passcode ?? "open sesame",
    chat: replying,
    perMinute: options.perMinute ?? 40,
    now: () => 0,
  });
}

function asking(path: string, body?: unknown, key = "open sesame"): Request {
  return new Request(`http://local/functions/v1/ella-playground${path}`, {
    method: body === undefined ? "GET" : "POST",
    headers: { [KEY_HEADER]: key, "content-type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
}

Deno.test("handler: health needs no passcode; everything else does", async () => {
  const serve = handler();
  assertEquals((await serve(new Request("http://local/healthz"))).status, 200);
  assertEquals((await serve(asking("/catalog", undefined, "wrong"))).status, 401);
  assertEquals((await handler({ passcode: "" })(asking("/catalog"))).status, 503);
  const catalog = await serve(asking("/catalog"));
  assertEquals(catalog.status, 200);
  assertEquals(catalog.headers.get("access-control-allow-origin"), "*");
  assert((await catalog.json()).topics.length > 0);
});

Deno.test("handler: prompts, start and a turn, by the app's own routes", async () => {
  const serve = handler();
  const prompts = await (await serve(asking("/prompts", { setup: SETUP }))).json();
  assert(prompts.ella.includes("Asha"));
  const started = await (await serve(asking("/start", { setup: SETUP }))).json();
  const lines = [{ speaker: "ella", content: started.line }];
  const replied = await serve(asking("/turn", { setup: SETUP, lines, learnerText: "Vada pav." }));
  assertEquals(replied.status, 200);
  assertEquals((await replied.json()).text, "Vada pav sounds tasty. Who were you with?");
});

Deno.test("handler: what the page got wrong is a 400 that says what", async () => {
  const serve = handler();
  const lines = [{ speaker: "ella", content: "Hi!" }, { speaker: "learner", content: "Hi." }];
  const early = await serve(asking("/turn", { setup: SETUP, lines, learnerText: "Again." }));
  assertEquals(early.status, 400);
  assert((await early.json()).error.includes("Ella's line"));
  assertEquals((await serve(asking("/turn", { setup: { ...SETUP, kind: "x" } }))).status, 400);
  assertEquals((await serve(asking("/nowhere", {}))).status, 404);
});

Deno.test("handler: too many requests from one address in a minute", async () => {
  const serve = handler({ perMinute: 2 });
  const statuses = [];
  for (let i = 0; i < 3; i++) statuses.push((await serve(asking("/catalog"))).status);
  assertEquals(statuses, [200, 200, 429]);
});

const TALK = {
  id: "0f8fad5b-d9cb-469f-a165-70867728950e~s1",
  laptop: "0f8fad",
  kind: "talk",
  topicLabel: "Street food stories",
  level: "A2",
  step: 1,
  skill: null,
  learnerName: "Asha",
  learnerAge: 14,
  appVersion: "0.1.31",
  startedAt: "2026-12-03T10:00:00.000Z",
  endedAt: "2026-12-03T10:06:00.000Z",
  answers: 1,
  skillsGrown: null,
};

function withTalks(talks: TalkReader | null) {
  return createHandler({
    passcode: "open sesame",
    chat: replying,
    perMinute: 40,
    talks,
    now: () => 0,
  });
}

Deno.test("handler: /me says whether transcripts are set up", async () => {
  assertEquals(await (await withTalks(null)(asking("/me"))).json(), { transcripts: false });
  const reader: TalkReader = {
    list: () => Promise.resolve({ talks: [], next: null }),
    talk: () => Promise.resolve(null),
  };
  assertEquals(await (await withTalks(reader)(asking("/me"))).json(), { transcripts: true });
});

Deno.test("handler: talks, a page and one by id, behind the passcode", async () => {
  const asked: (string | null)[] = [];
  const reader: TalkReader = {
    list: (before) => {
      asked.push(before);
      return Promise.resolve({ talks: [TALK], next: null });
    },
    talk: (id) => Promise.resolve(id === TALK.id ? { ...TALK, lines: [] } : null),
  };
  const serve = withTalks(reader);
  assertEquals((await serve(asking("/talks", undefined, "wrong"))).status, 401);
  assertEquals((await (await serve(asking("/talks"))).json()).talks[0].learnerName, "Asha");
  await serve(asking("/talks?before=2026-12-03T10:00:00Z"));
  assertEquals(asked, [null, "2026-12-03T10:00:00Z"]);
  assertEquals((await serve(asking("/talks?before=yesterday"))).status, 400);
  assertEquals((await serve(asking(`/talks/${encodeURIComponent(TALK.id)}`))).status, 200);
  assertEquals((await serve(asking("/talks/nope"))).status, 404);
});

Deno.test("handler: talks not set up, or their login refused, is a 503", async () => {
  assertEquals((await withTalks(null)(asking("/talks"))).status, 503);
  const refused: TalkReader = {
    list: () =>
      Promise.reject(Object.assign(new Error("password authentication failed"), { code: "28P01" })),
    talk: () => Promise.resolve(null),
  };
  const answer = await withTalks(refused)(asking("/talks"));
  assertEquals(answer.status, 503);
  assert((await answer.json()).error.includes("refused"));
});
