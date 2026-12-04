import { assert, assertEquals } from "@std/assert";
import { PGlite } from "@electric-sql/pglite";
import { idParts, PAGE, queryTalks, readerUrl } from "../talks.ts";

/**
 * The reader's queries against the migrations themselves, in PGlite, as
 * `ella_desktop_reader`: what reviewers see is what the table and its policy
 * let that login see.
 */
async function database() {
  const db = new PGlite();
  for (const file of ["20261009180000_desktop_proxy.sql", "20261203120000_desktop_talks.sql"]) {
    await db.exec(await Deno.readTextFile(new URL(`../../../migrations/${file}`, import.meta.url)));
  }
  const [{ id }] = (await db.query<{ id: string }>(
    "insert into ella_desktop.installs (token_hash) values ('h') returning id",
  )).rows;
  const keep = async (session: string, ended: Date, lines = 3) => {
    const talk = {
      session_id: session,
      kind: "talk",
      topic_id: "street-food",
      topic_label: "Street food stories",
      level: "A2",
      step: 1,
      skill: null,
      learner_name: "Asha",
      learner_age: 14,
      app_version: "0.1.31",
      started_at: new Date(ended.getTime() - 300_000).toISOString(),
      ended_at: ended.toISOString(),
      lines: Array.from({ length: lines }, (_, turn) => ({
        speaker: turn % 2 === 0 ? "ella" : "learner",
        content: `line ${turn}`,
        turn,
      })),
      skills_grown: [{ label: "Past time words", count: 1 }],
    };
    await db.query("select ella_desktop.keep_talk($1, 1000, $2::jsonb)", [
      id,
      JSON.stringify(talk),
    ]);
  };
  const reader = queryTalks(async (text, params) => {
    await db.exec("set role ella_desktop_reader");
    try {
      return (await db.query<Record<string, unknown>>(text, params)).rows;
    } finally {
      await db.exec("reset role");
    }
  });
  return { db, install: id, keep, reader };
}

Deno.test("list: newest first, a page at a time, with each talk's answers", async () => {
  const { keep, reader } = await database();
  const now = Date.now();
  for (let i = 0; i < PAGE + 5; i++) await keep(`s${i}`, new Date(now - i * 60_000));
  const first = await reader.list(null);
  assertEquals(first.talks.length, PAGE);
  assertEquals(first.talks[0].learnerName, "Asha");
  assertEquals(first.talks[0].answers, 1, "one learner line of three");
  assert(first.talks[0].endedAt > first.talks[1].endedAt);
  assert(first.next !== null);
  const second = await reader.list(first.next);
  assertEquals(second.talks.length, 5);
  assertEquals(second.next, null);
});

Deno.test("talk: every line, by its id; none past 90 days or for a made-up id", async () => {
  const { db, keep, reader, install } = await database();
  await keep("recent", new Date(), 4);
  await keep("old", new Date());
  await db.exec(
    "update ella_desktop.talks set ended_at = now() - interval '91 days' where session_id = 'old'",
  );
  const talk = await reader.talk(`${install}~recent`);
  assertEquals(talk?.lines.map((line) => line.speaker), ["ella", "learner", "ella", "learner"]);
  assertEquals(talk?.skillsGrown, [{ label: "Past time words", count: 1 }]);
  assertEquals(await reader.talk(`${install}~old`), null);
  assertEquals((await reader.list(null)).talks.map((t) => t.id), [`${install}~recent`]);
  assertEquals(await reader.talk("not-an-id"), null);
});

Deno.test("idParts and readerUrl", () => {
  const install = "0f8fad5b-d9cb-469f-a165-70867728950e";
  assertEquals(idParts(`${install}~abc`), [install, "abc"]);
  assertEquals(idParts("x~abc"), null);
  assertEquals(idParts(`${install}~`), null);
  assertEquals(
    readerUrl("postgres://postgres.abcd:secret@pooler.test:6543/postgres", "p@ss"),
    "postgres://ella_desktop_reader.abcd:p%40ss@pooler.test:6543/postgres",
  );
  assertEquals(
    readerUrl("postgres://postgres:secret@db.test:5432/postgres", "x")?.split("@")[0],
    "postgres://ella_desktop_reader:x",
  );
  assertEquals(readerUrl("", "x"), null);
  assertEquals(readerUrl("postgres://a@b/c", ""), null);
});
