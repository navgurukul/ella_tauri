import { assertEquals, assertThrows } from "@std/assert";
import { createHandler } from "../app.ts";
import { DEFAULT_LIMITS, DEFAULT_PRICES, limitsFrom } from "../config.ts";
import { ApiError } from "../errors.ts";
import { MemoryStore } from "../store.ts";
import { readTalk } from "../talks.ts";

const TALK = {
  session_id: "s-1",
  kind: "talk",
  topic_id: "street-food",
  topic_label: "Street food stories",
  level: "A2",
  step: 1,
  skill: "A2:U1-GRA-01",
  learner_name: "Asha Kumari",
  learner_age: 14,
  app_version: "0.1.30",
  started_at: "2026-12-03T10:00:00Z",
  ended_at: "2026-12-03T10:06:00Z",
  lines: [
    { speaker: "ella", content: "Hi Asha! What did you eat?", turn: 0 },
    { speaker: "learner", content: "Vada pav.", turn: 1 },
  ],
  skills_grown: [{ label: "Past time words", count: 2 }],
  recording: "never kept",
};

function proxy(talksPerDay = DEFAULT_LIMITS.talksPerDay) {
  const store = new MemoryStore();
  const handle = createHandler({
    store,
    chat: { baseUrl: "https://deepseek.test", apiKey: "", model: "m", prices: DEFAULT_PRICES },
    limits: { ...DEFAULT_LIMITS, talksPerDay },
    background: () => {},
  });
  const call = (path: string, init: RequestInit = {}) =>
    handle(new Request(`http://localhost${path}`, init));
  const token = async () =>
    (await (await call("/v1/installs", { method: "POST" })).json()).token as string;
  const send = (token: string | null, body: unknown) =>
    call("/ella-desktop/v1/talks", {
      method: "POST",
      headers: token === null ? {} : { authorization: `Bearer ${token}` },
      body: JSON.stringify(body),
    });
  return { store, token, send };
}

Deno.test("readTalk: keeps what reviewers read, a first name alone, nothing else", () => {
  const talk = readTalk(TALK);
  assertEquals(talk.learner_name, "Asha");
  assertEquals(talk.lines.length, 2);
  assertEquals("recording" in talk, false);
  assertEquals(talk.ended_at, "2026-12-03T10:06:00.000Z");
});

Deno.test("readTalk: a News talk is kept as one", () => {
  assertEquals(
    readTalk({ ...TALK, kind: "news", topic_id: "news-talk", topic_label: "News talk" }).kind,
    "news",
  );
});

Deno.test("readTalk: a Guess it talk is kept as one", () => {
  assertEquals(
    readTalk({ ...TALK, kind: "guess", topic_id: "guess-it", topic_label: "Guess it" }).kind,
    "guess",
  );
});

Deno.test("readTalk: a Word chain talk is kept as one", () => {
  assertEquals(
    readTalk({ ...TALK, kind: "chain", topic_id: "word-chain", topic_label: "Word chain" }).kind,
    "chain",
  );
});

Deno.test("readTalk: what it will not keep, it says", () => {
  const refused = (change: Record<string, unknown>) =>
    assertThrows(() => readTalk({ ...TALK, ...change }), ApiError);
  refused({ kind: "chat" });
  refused({ lines: [] });
  refused({ lines: [{ speaker: "narrator", content: "x", turn: 0 }] });
  refused({ lines: [{ speaker: "ella", content: "x".repeat(4_001), turn: 0 }] });
  refused({ ended_at: "2026-12-03T09:00:00Z" });
  refused({ ended_at: "2999-01-01T00:00:00Z" });
  refused({ learner_age: 300 });
  refused({ session_id: "" });
});

Deno.test("POST /v1/talks: needs the install's token, keeps the talk, replaces it when sent again", async () => {
  const { store, token, send } = proxy();
  assertEquals((await send(null, TALK)).status, 401);
  const mine = await token();
  const sent = await send(mine, TALK);
  assertEquals(sent.status, 200);
  assertEquals(await sent.json(), { kept: true });
  assertEquals((await send(mine, { ...TALK, lines: TALK.lines.slice(0, 1) })).status, 200);
  assertEquals(store.talks.size, 1);
  assertEquals([...store.talks.values()][0].talk.lines.length, 1);
  assertEquals((await send(mine, { ...TALK, kind: "chat" })).status, 400);
});

Deno.test("POST /v1/talks: an install sends only so many talks a day", async () => {
  const { token, send } = proxy(2);
  const mine = await token();
  const statuses = [];
  for (const id of ["a", "b", "c"]) {
    statuses.push((await send(mine, { ...TALK, session_id: id })).status);
  }
  assertEquals(statuses, [200, 200, 429]);
  assertEquals(
    (await send(mine, { ...TALK, session_id: "a" })).status,
    200,
    "a resend still lands",
  );
});

Deno.test("limits: talks per day can be set", () => {
  assertEquals(limitsFrom("talks=5").talksPerDay, 5);
  assertEquals(limitsFrom("").talksPerDay, 100);
});
