import { assert, assertEquals } from "@std/assert";
import { catalog, type Line, talkOpening, talkReply, type TalkTurn, talkTurn } from "../prompts.ts";

Deno.test("catalog: the curriculum and topics, from the app's own code", () => {
  const { levels, topics, talkTurns } = catalog();
  assertEquals(levels.map((level) => level.code), ["A0", "A1", "A2", "B1", "B2", "C1"]);
  assert(levels.every((level) => level.steps.length === 5));
  assert(topics.length > 0);
  assert(topics.every((topic) => topic.levels.length > 0), "every topic is offered at a level");
  assertEquals(talkTurns, 6);
});

const ASHA = { learnerName: "Asha", topicId: "street-food", level: "A2" };

function talk(...said: string[]): TalkTurn {
  const lines: Line[] = [{ speaker: "ella", content: talkOpening(ASHA) }];
  for (let i = 0; i < said.length - 1; i += 2) {
    lines.push({ speaker: "learner", content: said[i] });
    lines.push({ speaker: "ella", content: said[i + 1] });
  }
  return { ...ASHA, lines, learnerText: said[said.length - 1] };
}

Deno.test("talkOpening: the topic's authored first line, by name", () => {
  assert(talkOpening(ASHA).includes("Asha"));
});

Deno.test("talkTurn: the instructions, the talk, then the answer", () => {
  const ask = talkTurn(talk("I ate vada pav near the station."));
  assertEquals(ask.turn, 1);
  assertEquals(ask.messages[0].role, "system");
  assert(ask.messages[0].content.includes("Asha"));
  assertEquals(ask.messages.at(-1), { role: "user", content: "I ate vada pav near the station." });
  assertEquals([ask.closing, ask.aim], [null, null]);
});

Deno.test("talkTurn: the aim on the second answer, the closing note near the end", () => {
  const aimed = talkTurn({
    ...talk("Vada pav.", "Who were you with?", "Rohan."),
    skill: "A2:U1-GRA-01",
  });
  assertEquals(aimed.turn, 2);
  assert(aimed.aim !== null);
  assertEquals(aimed.messages.at(-2), { role: "system", content: aimed.aim });
  const said = ["a.", "b?", "c.", "d?", "e.", "f?", "g.", "h?", "i."];
  const nearlyOver = talkTurn(talk(...said));
  assertEquals(nearlyOver.turn, 5);
  assert(nearlyOver.closing !== null);
});

Deno.test("talkReply: a repeated question asks for a rewrite, then takes it", () => {
  const turn = talk("Vada pav.", "What did it taste like?", "Very spicy and hot.");
  const repeat = "Spicy is great. What did it taste like?";
  const first = talkReply(turn, repeat);
  assert("rewrite" in first, JSON.stringify(first));
  assertEquals(first.repeated, "What did it taste like?");
  assertEquals(first.rewrite.at(-1)?.role, "system");
  const second = talkReply(turn, repeat, "Spicy is great! Who were you with?");
  assertEquals(second, { text: "Spicy is great! Who were you with?", rewritten: true });
});

Deno.test("talkReply: a fine reply is said as written, its token taken out", () => {
  const turn = talk("Vada pav.");
  assertEquals(talkReply(turn, "Tasty! Who were you with? [DEAL]"), {
    text: "Tasty! Who were you with?",
    rewritten: false,
  });
});
