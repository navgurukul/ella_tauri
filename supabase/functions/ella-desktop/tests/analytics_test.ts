import { assertEquals, assertThrows } from "@std/assert";
import { type AnalyticsConfig, measurementBody, readAnalytics } from "../analytics.ts";
import { createHandler, type Deps } from "../app.ts";
import { DEFAULT_LIMITS, DEFAULT_PRICES } from "../config.ts";
import { ApiError } from "../errors.ts";
import { MemoryStore } from "../store.ts";

const NOW = Date.UTC(2026, 11, 10, 8, 0, 0);
const CLIENT = "1234567890.1796000000";

const GA: AnalyticsConfig = {
  measurementId: "G-TEST123",
  apiSecret: "secret",
  endpoint: "https://ga.test/mp/collect",
};

Deno.test("a batch keeps names and short values, and drops what GA4 would not take", () => {
  const batch = readAnalytics(
    {
      client_id: CLIENT,
      user_properties: {
        platform: "desktop",
        cefr_level: "B1",
        "Bad Key": "x",
        firebase_x: "y",
        empty: "",
        count: 3,
      },
      events: [
        {
          name: "talk_end",
          at: NOW - 1000,
          params: { turns: 7, how: "done", "no good": 1, long: "x".repeat(150), nested: {} },
        },
        { name: "talk_start", at: NOW - 80 * 60 * 60 * 1000 },
      ],
    },
    NOW,
  );
  assertEquals(batch.user_properties, { platform: "desktop", cefr_level: "B1" });
  assertEquals(batch.events.length, 1);
  assertEquals(batch.events[0].name, "talk_end");
  assertEquals(batch.events[0].timestamp_micros, (NOW - 1000) * 1000);
  assertEquals(batch.events[0].params, { turns: 7, how: "done", long: "x".repeat(100) });
});

Deno.test("a batch with a broken shape is refused whole", () => {
  const event = { name: "talk_end", at: NOW };
  for (
    const body of [
      null,
      { events: [event] },
      { client_id: "abc", events: [event] },
      { client_id: CLIENT, events: [] },
      { client_id: CLIENT, events: Array(26).fill(event) },
      { client_id: CLIENT, events: [{ name: "Talk End", at: NOW }] },
      { client_id: CLIENT, events: [{ name: "ga_thing", at: NOW }] },
      { client_id: CLIENT, events: [{ name: "talk_end" }] },
    ]
  ) {
    assertThrows(() => readAnalytics(body, NOW), ApiError);
  }
});

Deno.test("the Measurement Protocol body wraps each property's value", () => {
  const body = measurementBody({
    client_id: CLIENT,
    user_properties: { platform: "desktop" },
    events: [{ name: "login", params: {}, timestamp_micros: 5 }],
  });
  assertEquals(body, {
    client_id: CLIENT,
    non_personalized_ads: true,
    user_properties: { platform: { value: "desktop" } },
    events: [{ name: "login", params: {}, timestamp_micros: 5 }],
  });
});

function proxy(analytics: AnalyticsConfig | undefined, status = 204) {
  const seen: { url: string; body: Record<string, unknown> }[] = [];
  const deps: Deps = {
    store: new MemoryStore(),
    chat: { baseUrl: "https://deepseek.test", apiKey: "sk", model: "m", prices: DEFAULT_PRICES },
    limits: DEFAULT_LIMITS,
    analytics,
    background: () => {},
    fetch: (input, init) => {
      seen.push({ url: String(input), body: JSON.parse(String(init?.body)) });
      return Promise.resolve(new Response(null, { status }));
    },
  };
  const handle = createHandler(deps);
  const call = (path: string, init: RequestInit = {}) =>
    handle(new Request(`http://localhost${path}`, init));
  const send = async (body: unknown, token?: string) => {
    const bearer = token ?? (await (await call("/v1/installs", { method: "POST" })).json()).token;
    return call("/v1/analytics", {
      method: "POST",
      headers: { authorization: `Bearer ${bearer}`, "content-type": "application/json" },
      body: JSON.stringify(body),
    });
  };
  return { seen, send };
}

const BATCH = {
  client_id: CLIENT,
  user_properties: { platform: "desktop" },
  events: [{ name: "login", at: Date.now() }],
};

Deno.test("POST /v1/analytics passes events to GA4 under the function's secret", async () => {
  const { seen, send } = proxy(GA);
  const response = await send(BATCH);
  assertEquals(response.status, 200);
  assertEquals(await response.json(), { sent: 1 });
  assertEquals(seen.length, 1);
  const url = new URL(seen[0].url);
  assertEquals(url.origin + url.pathname, "https://ga.test/mp/collect");
  assertEquals(url.searchParams.get("measurement_id"), "G-TEST123");
  assertEquals(url.searchParams.get("api_secret"), "secret");
  assertEquals(seen[0].body.client_id, CLIENT);
});

Deno.test("POST /v1/analytics needs an install token", async () => {
  const { seen, send } = proxy(GA);
  const response = await send(BATCH, "0".repeat(64));
  assertEquals(response.status, 401);
  await response.body?.cancel();
  assertEquals(seen.length, 0);
});

Deno.test("with no stream set, analytics are refused and the laptop keeps them", async () => {
  for (const config of [undefined, { ...GA, apiSecret: "" }]) {
    const { seen, send } = proxy(config);
    const response = await send(BATCH);
    assertEquals(response.status, 503);
    assertEquals((await response.json()).error, "not_configured");
    assertEquals(seen.length, 0);
  }
});

Deno.test("a GA4 refusal is an upstream failure, for the laptop to try again", async () => {
  const { send } = proxy(GA, 500);
  const response = await send(BATCH);
  assertEquals(response.status, 502);
  assertEquals((await response.json()).error, "upstream");
});
