import { assert, assertEquals, assertThrows } from "@std/assert";
import type { Ask, Chat } from "../llm.ts";
import {
  end,
  LESSON_REPLY,
  prompts,
  readLines,
  readSetup,
  SCORE_JUDGE,
  start,
  TALK_REPLY,
  turn,
} from "../playground.ts";
import type { ChatMessage, Line, Setup } from "../prompts.ts";

/** A stand-in for DeepSeek: writes `answers` in order, and keeps what it was asked. */
function scripted(...answers: string[]) {
  const asked: { messages: ChatMessage[]; how: Ask }[] = [];
  const chat: Chat = (messages, how) => {
    asked.push({ messages, how });
    return Promise.resolve(answers.shift() ?? "");
  };
  return { chat, asked };
}

const TALK: Setup = {
  kind: "talk",
  learnerName: "Asha",
  topicId: "street-food",
  level: "A2",
  step: 1,
};
const LESSON: Setup = {
  ...TALK,
  kind: "lesson",
  learnerName: "Souvik",
  skill: "A2:U1-GRA-01",
  strengths: [],
};

function lines(...said: string[]): Line[] {
  return said.map((content, index) => ({
    speaker: index % 2 === 0 ? "ella" : "learner",
    content,
    id: `line-${index}`,
  }));
}

Deno.test("turn: an unedited talk asks exactly the app's request", async () => {
  const { chat, asked } = scripted("Vada pav sounds tasty. Who were you with?");
  const talk = lines("Hi Asha! What did you eat?");
  const replied = await turn(chat, TALK, {}, talk, "I ate vada pav.", {});
  assertEquals(replied.text, "Vada pav sounds tasty. Who were you with?");
  assertEquals(asked[0].how, TALK_REPLY);
  assertEquals(asked[0].messages[0].content, prompts(TALK).ella);
  assertEquals(replied.sent[0].edited, false);
  assertEquals(replied.over, false);
});

Deno.test("turn: an edited prompt replaces Ella's instructions and nothing else", async () => {
  const { chat, asked } = scripted("Fine.");
  const talk = lines("Hi Asha! What did you eat?", "Vada pav.", "Who were you with?");
  await turn(
    chat,
    { ...TALK, skill: "A2:U1-GRA-01" },
    { ella: "Be brief." },
    talk,
    "Rohan.",
    {},
  );
  const [system, ...rest] = asked[0].messages;
  assertEquals(system, { role: "system", content: "Be brief." });
  assert(rest.some((message) => message.role === "system"), "the aim note is still the app's");
});

Deno.test("turn: a repeat is written again, with the edited prompt too", async () => {
  const { chat, asked } = scripted(
    "Spicy is great. What did it taste like?",
    "Spicy is great! Who were you with?",
  );
  const talk = lines("Hi Asha!", "Vada pav.", "What did it taste like?");
  const replied = await turn(chat, TALK, { ella: "Edited." }, talk, "Very spicy and hot.", {});
  assertEquals(replied.text, "Spicy is great! Who were you with?");
  assertEquals(replied.repeated, "What did it taste like?");
  assertEquals(replied.sent.map((sent) => sent.what), ["reply", "rewrite"]);
  assertEquals(asked[1].messages[0].content, "Edited.");
});

Deno.test("start and turn: a lesson opens with the model and reads her mark", async () => {
  const { chat, asked } = scripted(
    "[USED] Hi Souvik!\n\nWhat did you eat yesterday?",
    "[NOT USED] Chaat is tasty! What did you eat yesterday?",
  );
  const started = await start(chat, LESSON, {});
  assertEquals(started.line, "Hi Souvik! What did you eat yesterday?");
  assertEquals(asked[0].how, LESSON_REPLY);
  const replied = await turn(chat, LESSON, {}, lines(started.line), "I eat chaat.", {});
  assertEquals(replied.used, false);
  assertEquals(replied.over, false);
  assert(replied.notes.pacing?.startsWith("Lesson note: 1 answer so far."));
});

Deno.test("start: a talk opens on its authored line, asking nothing", async () => {
  const { chat, asked } = scripted();
  assert((await start(chat, TALK, {})).line.includes("Asha"));
  assertEquals(asked.length, 0);
});

Deno.test("end: both judges, the score retried once, then the recap", async () => {
  const said = [
    "Yesterday I goed to the market with my mother.",
    "We buyed two kilo of mangoes and some tomatoes.",
    "Then we ate pani puri near the bus stop.",
  ];
  const talk = lines(
    "Hi Asha!",
    said[0],
    "Lovely. What next?",
    said[1],
    "Nice. And then?",
    said[2],
    "That sounds fun!",
  );
  const { chat, asked } = scripted(
    "not JSON",
    JSON.stringify({
      shown: [{ skill: 1, quote: "we ate pani puri near the bus stop", sure: 0.9 }],
    }),
    JSON.stringify({
      lines: [
        "Yesterday I went to the market with my mother.",
        "We bought two kilos of mangoes and some tomatoes.",
        said[2],
      ],
    }),
  );
  const ended = await end(chat, TALK, {}, talk);
  assertEquals(ended.sent.map((sent) => sent.what), ["score", "score", "correct"]);
  assertEquals(asked[0].how, SCORE_JUDGE);
  assertEquals(ended.scores?.length, 1);
  assertEquals(ended.grown?.length, 1);
  assert(ended.notes?.fixes?.some((fix) => fix.said.includes("goed")));
});

Deno.test("readSetup and readLines: what the page sent is checked", () => {
  assertEquals(readSetup(TALK).topicId, "street-food");
  assertThrows(() => readSetup({ ...TALK, kind: "chat" }), Error, "setup.kind");
  assertThrows(() => readSetup({ ...TALK, step: 9 }), Error, "setup.step");
  assertThrows(() => readSetup({ ...LESSON, skill: undefined }), Error, "teaches a skill");
  assertThrows(() => readLines([]), Error, "lines must hold");
  assertThrows(() => readLines([{ speaker: "learner", content: "Hi" }]), Error, "starts with Ella");
});
