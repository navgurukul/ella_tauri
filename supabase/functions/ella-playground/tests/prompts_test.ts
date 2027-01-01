import { assert, assertEquals } from "@std/assert";
import {
  appPrompts,
  catalog,
  correctionAsk,
  type Finished,
  lessonOpening,
  lessonOpeningLine,
  lessonReply,
  lessonTurn,
  type Line,
  recap,
  scoreAsk,
  scoreRead,
  talkOpening,
  talkReply,
  type TalkTurn,
  talkTurn,
} from "../prompts.ts";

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

const LESSON = {
  learnerName: "Souvik",
  topicId: "street-food",
  level: "A2",
  skill: "A2:U1-GRA-01",
  strengths: ["Saying hello"],
};

Deno.test("lessonOpening: what the cloud is asked, and the app's own line", () => {
  const ask = lessonOpening(LESSON);
  assertEquals(ask.messages.map((message) => message.role), ["system", "user"]);
  assert(ask.messages[0].content.includes("Souvik"));
  assert(ask.scripted.includes("Souvik"));
  assertEquals(lessonOpeningLine(LESSON, "[USED]"), ask.scripted, "nothing sayable written");
  assertEquals(
    lessonOpeningLine(LESSON, "Hi Souvik!\n\nWhat did you eat?"),
    "Hi Souvik! What did you eat?",
  );
});

Deno.test("lessonTurn: the pacing note just before the answer", () => {
  const ask = lessonTurn({
    ...LESSON,
    lines: [
      { speaker: "ella", content: "Hi Souvik! What did you eat yesterday?" },
      { speaker: "learner", content: "I eat chaat.", id: "a1" },
      { speaker: "ella", content: "Chaat sounds great. Was that yesterday?" },
    ],
    judged: { a1: false },
    learnerText: "Yesterday I ate chaat.",
  });
  assertEquals(ask.turn, 2);
  assert(ask.pacing.startsWith("Lesson note: 2 answers so far."), ask.pacing);
  assertEquals(ask.messages.at(-2), { role: "system", content: ask.pacing });
  assertEquals(ask.messages.at(-1), { role: "user", content: "Yesterday I ate chaat." });
});

Deno.test("lessonReply: her mark read, the line cleaned, the goodbye closing it", () => {
  assertEquals(lessonReply(2, "[USED] You said ate.\n\nWhere was it?"), {
    text: "You said ate. Where was it?",
    used: true,
    goodbye: false,
    over: false,
  });
  assertEquals(lessonReply(8, "[USED] Well done today! [BYE]").over, true);
  assertEquals(lessonReply(3, "[NOT USED] Bye for now! [BYE]").over, true, "her goodbye closes it whenever it comes");
  assertEquals(lessonReply(3, "[NOT USED] What did you do next?").over, false, "before the thirtieth answer only her goodbye does");
  assertEquals(lessonReply(30, "[USED] Well done today!").over, true, "the thirtieth answer closes it whatever she says");
});

const SAID = [
  "Yesterday I goed to the market with my mother.",
  "We buyed two kilo of mangoes and some tomatoes.",
  "Then we ate pani puri near the bus stop.",
];

function finished(): Finished {
  const lines: Line[] = [{ speaker: "ella", content: "Hi Asha! What did you do yesterday?" }];
  for (const answer of SAID) {
    lines.push({ speaker: "learner", content: answer });
    lines.push({ speaker: "ella", content: "That sounds lovely. What happened next?" });
  }
  return { level: "A2", step: 1, lines };
}

Deno.test("scoreAsk and scoreRead: a claim counts only on the learner's own words", () => {
  const ask = scoreAsk(finished());
  assert(ask.skills.length > 0);
  assertEquals(ask.messages?.map((message) => message.role), ["system", "user"]);
  const key = ask.skills[0].key;
  const answer = (quote: string) => JSON.stringify({ shown: [{ skill: 1, quote, sure: 0.9 }] });
  assertEquals(scoreRead(finished(), answer("we ate pani puri near the bus stop")), { [key]: 0.9 });
  assertEquals(scoreRead(finished(), answer("we visited the museum")), {});
  assertEquals(scoreRead(finished(), "not JSON"), null);
});

Deno.test("correctionAsk and recap: the fixes read off the corrections", () => {
  const ask = correctionAsk(finished());
  assert(ask !== null);
  assertEquals(ask.answers, SAID);
  const corrected = JSON.stringify({
    lines: [
      "Yesterday I went to the market with my mother.",
      "We bought two kilos of mangoes and some tomatoes.",
      "Then we ate pani puri near the bus stop.",
    ],
  });
  const { notes, grown } = recap({ ...finished(), topicId: "street-food", corrected });
  assert(notes !== null);
  assertEquals(notes.wentWell.length, 2);
  assert(notes.fixes !== null && notes.fixes.length > 0, JSON.stringify(notes));
  assertEquals(notes.fixes[0].said.includes("goed"), true);
  assertEquals(grown, null, "unscored");
});

Deno.test("recap: a skill the judge saw grows; a short talk has no notes", () => {
  const { skills } = scoreAsk(finished());
  const { grown } = recap({
    ...finished(),
    topicId: "street-food",
    scores: { [skills[0].key]: 0.9 },
  });
  assertEquals(grown?.length, 1);
  const short = { ...finished(), lines: finished().lines.slice(0, 3) };
  assertEquals(correctionAsk(short), null);
  assertEquals(recap({ ...short, topicId: "street-food" }).notes, null);
});

Deno.test("appPrompts: the instructions each request starts with", () => {
  const talkSetup = { kind: "talk" as const, ...ASHA, step: 1 };
  const prompts = appPrompts(talkSetup);
  assertEquals(prompts.ella, talkTurn(talk("Vada pav.")).messages[0].content);
  assertEquals(prompts.score, scoreAsk(finished()).messages?.[0].content);
  assertEquals(prompts.correct, correctionAsk(finished())?.messages[0].content);
  const lesson = appPrompts({ kind: "lesson", ...LESSON, step: 1 });
  assertEquals(lesson.ella, lessonOpening(LESSON).messages[0].content);
});
