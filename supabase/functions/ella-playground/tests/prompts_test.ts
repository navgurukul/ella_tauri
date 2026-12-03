import { assert, assertEquals } from "@std/assert";
import { catalog } from "../prompts.ts";

Deno.test("catalog: the curriculum and topics, from the app's own code", () => {
  const { levels, topics, talkTurns } = catalog();
  assertEquals(levels.map((level) => level.code), ["A0", "A1", "A2", "B1", "B2", "C1"]);
  assert(levels.every((level) => level.steps.length === 5));
  assert(topics.length > 0);
  assert(topics.every((topic) => topic.levels.length > 0), "every topic is offered at a level");
  assertEquals(talkTurns, 6);
});
