import { assert, assertEquals } from "@std/assert";
import { createHandler, type Deps } from "../app.ts";
import { type ChatConfig, DEFAULT_LIMITS, DEFAULT_PRICES, type Limits } from "../config.ts";
import { newsDay } from "../daily_news.ts";
import { MemoryStore } from "../store.ts";
import { METRO } from "./news_fixtures.ts";

const CHAT: ChatConfig = {
  baseUrl: "https://deepseek.test",
  apiKey: "sk-test",
  model: "deepseek-flash",
  prices: DEFAULT_PRICES,
};

/** Noon in India on 10 October 2026. */
const NOW = new Date("2026-10-10T06:30:00Z");

const ok = (body: unknown) =>
  new Response(JSON.stringify(body), { headers: { "content-type": "application/json" } });

/** A proxy over fake feeds, each with one calm item, and a model that picks the first. */
function proxy(options: { apiKey?: string; limits?: Limits } = {}) {
  const store = new MemoryStore();
  const pending: Promise<void>[] = [];
  let asked = 0;
  const deps: Deps = {
    store,
    chat: { ...CHAT, apiKey: options.apiKey ?? CHAT.apiKey },
    limits: options.limits ?? DEFAULT_LIMITS,
    background: (task) => pending.push(task),
    now: () => NOW,
    newsWaitMs: 0,
    newsFetch: () =>
      Promise.resolve(
        new Response(
          "<rss><channel><item><title>Pune opens a new metro line</title></item></channel></rss>",
        ),
      ),
    fetch: () => {
      asked += 1;
      const story = JSON.stringify({ item: 1, ...METRO });
      return Promise.resolve(ok({
        choices: [{ message: { content: story } }],
        usage: { prompt_tokens: 9_000, completion_tokens: 600 },
      }));
    },
  };
  const handle = createHandler(deps);
  const call = (path: string, init: RequestInit = {}) =>
    handle(new Request(`http://localhost${path}`, init));
  const token = async () =>
    (await (await call("/v1/installs", { method: "POST" })).json()).token as string;
  const news = (token: string) =>
    call("/v1/news", { headers: { authorization: `Bearer ${token}` } });
  const settled = () => Promise.all(pending);
  return { store, call, token, news, settled, asked: () => asked };
}

Deno.test("the day's news needs a token the proxy issued", async () => {
  const { call } = proxy();
  assertEquals((await call("/v1/news")).status, 401);
});

Deno.test("the first laptop of the day hears Ella's own story while the day's is made", async () => {
  const { news, token, settled, asked } = proxy();
  const mine = await token();
  const first = await (await news(mine)).json();
  assertEquals(first.day, "");
  assertEquals(first.fresh, false);
  assert(first.news.headline.length > 0);

  await settled();
  assertEquals(asked(), 1);
  const second = await (await news(mine)).json();
  assertEquals(second, { news: { ...METRO, source: "The Hindu" }, day: "2026-10-10", fresh: true });
  await settled();
  assertEquals(asked(), 1, "a day's story is made once");
});

Deno.test("without a key no story is made, and Ella's own is told", async () => {
  const { news, token, settled, asked, store } = proxy({ apiKey: "" });
  const told = await (await news(await token())).json();
  await settled();
  assertEquals(told.day, "");
  assertEquals(asked(), 0);
  assertEquals(await store.newsOf(newsDay(NOW)), null);
});

Deno.test("a day with no story tells the newest of the last two", async () => {
  const { news, token, store } = proxy({ apiKey: "" });
  assert(await store.claimNews("2026-10-08"));
  await store.keepNews("2026-10-08", JSON.stringify(METRO));
  assert(await store.claimNews("2026-10-05"));
  await store.keepNews("2026-10-05", JSON.stringify({ ...METRO, headline: "Too old" }));
  const told = await (await news(await token())).json();
  assertEquals(told, { news: METRO, day: "2026-10-08", fresh: false });
});

Deno.test("a story three days old, which the laptop would drop, is not told: Ella's own is", async () => {
  const { news, token, store } = proxy({ apiKey: "" });
  assert(await store.claimNews("2026-10-07"));
  await store.keepNews("2026-10-07", JSON.stringify({ ...METRO, headline: "Too old" }));
  const told = await (await news(await token())).json();
  assertEquals(told.day, "");
  assertEquals(told.fresh, false);
});

Deno.test("making the day's story counts toward the cap, against the install that asked", async () => {
  const { news, token, store, settled, asked } = proxy();
  await news(await token());
  await settled();
  assertEquals(asked(), 1);
  // 9,000 unseen prompt tokens and 600 written, at the default prices.
  assertEquals(await store.spentToday(), 9_000 * DEFAULT_PRICES.miss + 600 * DEFAULT_PRICES.out);
  const [install] = store.installs.keys();
  const spent = [...store.days].find(([key]) => key.endsWith(`/${install}`))?.[1];
  assertEquals(spent?.usage.completion, 600);
  // It is no request of the install's own, so its requests a day are as they were.
  assertEquals(spent?.requests, 0);
});

Deno.test("past the spend cap no story is made: laptops are told another, and it is tried later", async () => {
  const { news, token, store, settled, asked } = proxy({
    limits: { ...DEFAULT_LIMITS, dailyUsd: 0 },
  });
  const told = await (await news(await token())).json();
  await settled();
  assertEquals(asked(), 0);
  assertEquals(told.day, "");
  // Not claimed, so a request once the cap allows has it made.
  assertEquals(await store.newsOf(newsDay(NOW)), null);
});

Deno.test("a story is claimed by one maker at a time, and a failed day is tried again later", async () => {
  const store = new MemoryStore();
  assert(await store.claimNews("2026-10-10"));
  assert(!await store.claimNews("2026-10-10"));
  assertEquals(await store.newsOf("2026-10-10"), "making");
  await store.keepNews("2026-10-10", null);
  assert(!await store.claimNews("2026-10-10"), "a failure waits before it is tried again");
});

Deno.test("the news day is India's, built from its parts", () => {
  assertEquals(newsDay(NOW), "2026-10-10");
  // Half past midnight in India is still the evening before in UTC.
  assertEquals(newsDay(new Date("2026-10-10T19:00:00Z")), "2026-10-11");
  assertEquals(newsDay(new Date("2026-12-31T18:29:00Z")), "2026-12-31");
});
