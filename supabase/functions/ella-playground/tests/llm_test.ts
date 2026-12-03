import { assertEquals, assertRejects } from "@std/assert";
import { configFromEnv, DEFAULT_PER_MINUTE } from "../config.ts";
import { deepSeek, PlaygroundError } from "../llm.ts";

const CONFIG = { baseUrl: "https://deepseek.test/", apiKey: "sk-test", model: "deepseek-flash" };

function answering(status: number, body: unknown, seen: Request[] = []): typeof fetch {
  return (input, init) => {
    seen.push(new Request(input, init));
    return Promise.resolve(new Response(JSON.stringify(body), { status }));
  };
}

Deno.test("config: the desktop's model, the default limit, nothing set", () => {
  const config = configFromEnv(() => undefined);
  assertEquals(config.passcode, "");
  assertEquals(config.llm.model, "deepseek-flash");
  assertEquals(config.perMinute, DEFAULT_PER_MINUTE);
  assertEquals(configFromEnv((key) => key === "PLAYGROUND_PER_MINUTE" ? " 5 " : "").perMinute, 5);
  assertEquals(configFromEnv((key) => key === "PLAYGROUND_PER_MINUTE" ? "x" : "").perMinute, 40);
});

Deno.test("deepSeek: asks as ella-desktop does, thinking off", async () => {
  const seen: Request[] = [];
  const chat = deepSeek(
    CONFIG,
    answering(200, { choices: [{ message: { content: "Hi!" } }] }, seen),
  );
  const answer = await chat([{ role: "user", content: "Hello" }], {
    maxTokens: 80,
    temperature: 0.65,
    json: false,
  });
  assertEquals(answer, "Hi!");
  assertEquals(seen[0].url, "https://deepseek.test/chat/completions");
  assertEquals(seen[0].headers.get("authorization"), "Bearer sk-test");
  assertEquals(await seen[0].json(), {
    model: "deepseek-flash",
    messages: [{ role: "user", content: "Hello" }],
    max_tokens: 80,
    temperature: 0.65,
    thinking: { type: "disabled" },
    stream: false,
  });
});

Deno.test("deepSeek: a judge is asked for JSON", async () => {
  const seen: Request[] = [];
  const chat = deepSeek(
    CONFIG,
    answering(200, { choices: [{ message: { content: "{}" } }] }, seen),
  );
  await chat([], { maxTokens: 320, temperature: 0.1, json: true });
  assertEquals((await seen[0].json()).response_format, { type: "json_object" });
});

Deno.test("deepSeek: no key, a refusal and an unreadable answer are each said plainly", async () => {
  const ask = { maxTokens: 80, temperature: 0.65, json: false };
  const noKey = deepSeek({ ...CONFIG, apiKey: "" }, answering(200, {}));
  const refused = deepSeek(CONFIG, answering(429, { error: { message: "busy" } }));
  const unreadable = deepSeek(CONFIG, answering(200, { choices: [] }));
  const status = async (chat: ReturnType<typeof deepSeek>) =>
    (await assertRejects(() => chat([], ask), PlaygroundError)).status;
  assertEquals(await status(noKey), 503);
  assertEquals(await status(refused), 502);
  assertEquals(await status(unreadable), 502);
});
