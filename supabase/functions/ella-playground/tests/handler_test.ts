import { assert, assertEquals } from "@std/assert";
import { createHandler, KEY_HEADER } from "../handler.ts";
import type { Chat } from "../llm.ts";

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
