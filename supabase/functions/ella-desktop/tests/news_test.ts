import { assert, assertEquals } from "@std/assert";
import {
  type DayNews,
  dayNewsFrom,
  hasWord,
  HEADLINE_HELP_WORDS,
  headlineHelpFrom,
  NEWS_LEVELS,
  newsCategoryName,
  offLimits,
  offLimitsSaid,
  offLimitsWord,
  OWN_STORIES,
  ownStory,
  toldForA2,
  whyNotNews,
} from "../news.ts";
import { placeFor } from "../daily_news.ts";
import type { Json } from "../text.ts";
import { METRO } from "./news_fixtures.ts";

/** `METRO` as the model writes it, with `change` made to it. */
function written(change: (news: Record<string, Json>) => void = () => {}): Json {
  const news = JSON.parse(JSON.stringify({ item: 1, ...METRO }));
  change(news);
  return news;
}

// Ella Mobile's story tests (`tests/news_test.ts`), as they are; the talk's
// are the laptop's (`src-tauri/src/news.rs`).

Deno.test("a story is kept as the model writes it, and its headline loses a full stop", () => {
  const news = dayNewsFrom(written((n) => n.headline = "Pune opens a new metro line."))!;
  assertEquals(news.headline, "Pune opens a new metro line");
  assertEquals(news.tellings, METRO.tellings);
  assertEquals([news.place, news.source], ["india", "The Hindu"]);
  // What is kept reads back the same.
  assertEquals(dayNewsFrom(JSON.parse(JSON.stringify(news))), news);
  assertEquals(dayNewsFrom(written((n) => n.place = "mars"))?.place, "world");
  // An example answer without its full stop gets one.
  const bare = dayNewsFrom(written((n) => {
    (((n.tellings as Record<string, Json>).B1 as Record<string, Json>).questions as {
      example: string;
    }[])[0].example = "It goes to the airport";
  }))!;
  assertEquals(bare.tellings.B1.questions[0].example, "It goes to the airport.");
});

Deno.test("a story names what it is about: the model's pick, or else its place", () => {
  // The pick, in any case and with an s more or less.
  for (
    const [pick, category] of [
      ["space", "space"],
      ["Sports", "sport"],
      [" FILM ", "film"],
      ["art", "arts"],
    ] as const
  ) {
    assertEquals(dayNewsFrom(written((n) => n.category = pick))?.category, category, pick);
  }
  const travel = dayNewsFrom(written((n) => n.category = "travel"))!;
  assertEquals(newsCategoryName(travel), "Travel news");
  // What is kept reads back the same.
  assertEquals(dayNewsFrom(JSON.parse(JSON.stringify(travel))), travel);
  // A pick not on the list, or none, never costs the story: it is named by its place.
  for (const pick of ["politics", "", 3, null]) {
    const news = dayNewsFrom(written((n) => n.category = pick))!;
    assert(!("category" in news), String(pick));
  }
  assertEquals(newsCategoryName(dayNewsFrom(written())!), "India news");
  assertEquals(newsCategoryName(dayNewsFrom(written((n) => n.place = "world"))!), "World news");
  // Each of Ella's own stories has its own.
  assertEquals(OWN_STORIES.map(newsCategoryName), ["Space news", "Travel news", "Sports news"]);
});

Deno.test("a story Ella cannot tell is not kept", () => {
  const b1 = (n: Record<string, Json>) =>
    (n.tellings as Record<string, Json>).B1 as Record<string, Json>;
  const broken: [string, (n: Record<string, Json>) => void][] = [
    ["no headline", (n) => delete n.headline],
    ["a long headline", (n) => n.headline = "Pune opens a long new metro line to the airport"],
    ["a level missing", (n) => delete (n.tellings as Record<string, Json>).C1],
    ["a story too long", (n) => b1(n).story = "word ".repeat(41).trim() + "."],
    ["a story too short", (n) => b1(n).story = "Pune has a metro."],
    ["a story that asks", (n) => b1(n).story = "Pune has a new metro line. Do you like trains?"],
    ["two questions", (n) => (b1(n).questions as Json[]).pop()],
    ["a question with no mark", (n) => (b1(n).questions as { ask: string }[])[0].ask = "Tell me"],
    ["markdown", (n) => b1(n).story = "Pune has a **new** metro line to the airport now."],
    [
      "something off limits",
      (n) => b1(n).story = "Pune has a new metro line. The minister opened it on Sunday.",
    ],
    // English swearing is the laptop's to catch (`safety::flagged`): see news.ts.
  ];
  for (const [what, change] of broken) {
    assertEquals(dayNewsFrom(written(change)), null, what);
  }
  assertEquals(dayNewsFrom({ item: null }), null);
  assertEquals(dayNewsFrom(null), null);
});

Deno.test("a story not kept says why, for the log: its shape, or the word that is off limits", () => {
  const b1 = (n: Record<string, Json>) =>
    (n.tellings as Record<string, Json>).B1 as Record<string, Json>;
  assertEquals(whyNotNews(written()), null);
  const why: [string, (n: Record<string, Json>) => void][] = [
    ["not in a story's shape", (n) => delete n.headline],
    ["not in a story's shape", (n) => b1(n).story = "word ".repeat(41).trim() + "."],
    [
      "off-limits word: minister",
      (n) => b1(n).story = "Pune has a new metro line. The minister opened it on Sunday.",
    ],
    [
      "off-limits word: crashed",
      (n) => (b1(n).questions as { example: string }[])[2].example = "My bike crashed once.",
    ],
    ["off-limits word: Fire broke out", (n) => n.headline = "Fire broke out near Pune metro"],
    // English swearing is the laptop's to catch (`safety::flagged`): see news.ts.
  ];
  for (const [reason, change] of why) {
    // Whatever is not kept has a reason, and nothing kept has one.
    assertEquals(dayNewsFrom(written(change)), null, reason);
    assertEquals(whyNotNews(written(change)), reason);
  }
  assertEquals(whyNotNews(null), "not in a story's shape");

  assertEquals(offLimitsWord("NASA crashed a probe into an asteroid."), "crashed");
  assertEquals(offLimitsWord("A dead star spins every eight minutes."), "dead");
  assertEquals(offLimitsWord("An ancient virus shaped the brain."), "virus");
  assertEquals(offLimitsWord("Pune opens a new metro line to the airport."), null);
  for (const line of ["The court of the king.", "They voted on a name for the panda."]) {
    assertEquals(offLimitsWord(line) !== null, offLimits(line), line);
  }
});

Deno.test("off limits: harm, crime, war, politics and religion, but not everyday words", () => {
  for (
    const line of [
      "Five people were killed in a crash.",
      "Police arrest a man in Delhi.",
      "Voting begins in the state election.",
      "The minister visits the temple.",
      "A flood hits the coast.",
      "The army holds a parade.",
      // Disasters and accidents, as a news section names them.
      "Disasters and accidents / Kerala landslides: rescue teams search for missing villagers",
      "Stampede at railway station leaves dozens hurt",
      "Fire breaks out at Mumbai factory, workers trapped",
      "Man drowns in Ganga during festival",
      // Illness.
      "Health and environment: Nipah virus outbreak reported in Kozhikode, schools closed",
      "Mpox cases rise in three states, hospitals put on alert",
      "Devon Conway ruled out owing to the concussion he sustained in training",
      // Crime and the courts, government and party politics: real headlines among them.
      "Law and crime: Cricketer banned for match-fixing scandal",
      "Jharkhand HC quashes State Govt decision to cancel JSSC-CGL exam",
      "BJP and Congress clash over budget",
      "NCP's Praful Patel meets Sharad Pawar at Breach Candy Hospital to inquire about health",
      "President Trump announces new tariffs on India",
      // Lost jobs and money.
      "Company lays off 2,000 employees as layoffs spread",
      "Investors fear a recession",
      // Harm in the phrases that mean it, and party names however spelt.
      "Two boys went missing near the river.",
      "Rescue teams reach the village after the storm.",
      "Miners trapped after the tunnel caved in.",
      "A bus caught fire on the highway.",
      "The singer was hospitalised last night.",
      "Shiv-Sena holds a rally in Mumbai.",
      "Two cars collide in an accident on the highway.",
      "Ten more people infected as the infection spreads.",
      "He fell ill after the match.",
      "The state government cancels the exam.",
      "A government order shuts the schools.",
      "Lok  Sabha passes the bill.",
      "Exit polls give the alliance a lead.",
    ]
  ) {
    assert(offLimits(line), line);
  }
  for (
    const line of [
      "India wins the cricket match by six runs.",
      "A new metro line opens in Chennai.",
      "Scientists find water on a distant planet.",
      "She celebrated her birthday with a party.",
      "The court was ready for the badminton final.",
      "Fireworks light up the sky for Diwali.",
      "Cellophane bees make a plastic that breaks down within a year.",
      "Pune students build a solar car that runs all day.",
      "Kerala boat race draws record crowds.",
      "A new film tells the story of a young chess champion.",
      // Words with a calm everyday sense, in calm stories.
      "The judges loved her dance on the talent show.",
      "Students rescue a stray puppy from the rain.",
      "The science congress opens in Pune today.",
      "Our school elects a new student council president.",
      "A new children's hospital opens with a play garden.",
      "Kids fire up their rockets at the science fair.",
      "The toll plaza now takes payments by phone.",
      "A class poll picks mango as the best fruit.",
      "The museum finds the missing piece of an old map.",
      // Calm stories from the day's feeds, as review found them blocked.
      "Scientists accidentally solve a chemistry mystery that lasted 60 years",
      "‘Scene’ movie review: Suriya redefines mass in Jithu Madhavan’s ‘scene’-tillating " +
      "dark comedy. Suriya’s playful reinvention, Naslen’s wicked charm, and Nazriya’s " +
      "infectious energy",
      "NASA Advanced Mid-Power Electric Rocket Challenge. Mid-power (3-7 kW) Hall effect " +
      "thruster systems have been identified by government and industry stakeholders",
      "Aberdeen hunt yet another manager after ill-fated Robinson reign.",
    ]
  ) {
    assert(!offLimits(line), line);
  }
});

Deno.test("Ella's own reactions are held to what she may never say, not to every story word", () => {
  // Kind words a reaction says, which keep a story out but not her words.
  for (
    const line of [
      "Great answer! I was missing you in class.",
      "Yes! The players were trapped in a tight game, but they won.",
      "I hope nobody was hurt.",
      "Good point! The judges must have loved it.",
      "Yes, a fire engine is red!",
    ]
  ) {
    assert(!offLimitsSaid(line), line);
  }
  // What she may never say, in a reaction as in a story.
  for (
    const line of [
      "Yes, five people were killed.",
      "The police arrested him.",
      "The minister was right.",
      "The army was there too.",
    ]
  ) {
    assert(offLimitsSaid(line), line);
    assert(offLimits(line), line);
  }
});

Deno.test("a story whose A2 telling will not do is still the day's story, B1's told at A2", () => {
  const a2 = (n: Record<string, Json>) =>
    (n.tellings as Record<string, Json>).A2 as Record<string, Json>;
  assertEquals(dayNewsFrom(written())?.tellings.A2, METRO.tellings.A2);
  assert(toldForA2(written()));
  // Too short, too long, missing: the day's story stands for everyone.
  const unfit: [string, (n: Record<string, Json>) => void][] = [
    ["too short", (n) => a2(n).story = "Pune has a new metro line to the airport now."],
    ["too long", (n) => a2(n).story = "word ".repeat(31).trim() + "."],
    ["missing", (n) => delete (n.tellings as Record<string, Json>).A2],
  ];
  for (const [what, change] of unfit) {
    const news = dayNewsFrom(written(change));
    assertEquals(news?.tellings.A2, METRO.tellings.B1, what);
    assertEquals(news?.tellings.B1, METRO.tellings.B1, what);
    assert(!toldForA2(written(change)), what);
    assertEquals(whyNotNews(written(change)), null, what);
  }
});

Deno.test("Ella's own stories can all be told, one a day in turn", () => {
  for (const story of OWN_STORIES) {
    const kept: DayNews | null = dayNewsFrom(JSON.parse(JSON.stringify(story)));
    assertEquals(kept, story, story.headline);
    for (const level of NEWS_LEVELS) {
      // Past news, each with its year, so none passes for today's.
      assert(/\b20\d\d\b/.test(story.tellings[level].story), `${story.headline}: ${level}`);
    }
  }
  const days = ["2026-10-10", "2026-10-11", "2026-10-12", "2026-10-13"];
  const told = days.map((day) => ownStory(day).headline);
  assertEquals(new Set(told.slice(0, 3)).size, 3);
  assertEquals(told[3], told[0]);
});

Deno.test("the days take turns between India's news and the world's, two days each", () => {
  assertEquals(
    ["2026-10-10", "2026-10-11", "2026-10-12", "2026-10-13", "2026-10-14"].map(placeFor),
    ["india", "india", "world", "world", "india"],
  );
});

Deno.test("Ella's own stories ask about a life any learner has, never work or school", () => {
  for (const story of OWN_STORIES) {
    for (const level of NEWS_LEVELS) {
      for (const { ask } of story.tellings[level].questions) {
        assert(
          !/\b(?:work or school|school or work|at (?:work|school|college))\b/i.test(ask) &&
            !/\b(?:to (?:school|college|the office)|your (?:job|school|college|office))\b/i.test(
              ask,
            ),
          ask,
        );
      }
    }
  }
});

Deno.test("a hard word must be a whole word of the headline, not part of one", () => {
  const headline = "Storms hit Andaman Islands";
  const base = { simple: "Big storms reach some islands in India.", hindi: "अंडमान द्वीपों पर तूफ़ान" };
  const words = (...list: Json[]) =>
    headlineHelpFrom({ ...base, words: list }, headline)!.words.map((w) => w.word);
  // "land" is inside "Islands", "is" inside "Islands", "and" inside "Andaman".
  assertEquals(
    words(
      { word: "land", meaning: "ground, not sea" },
      { word: "is", meaning: "a small word" },
      { word: "and", meaning: "also" },
    ),
    [],
  );
  assertEquals(
    words({ word: "islands", meaning: "land with sea all around" }, {
      word: "Storms",
      meaning: "strong wind and rain",
    }),
    ["islands", "Storms"],
  );
});

Deno.test("hasWord matches whole words and phrases, case aside", () => {
  assert(hasWord("Mumbai's sea bridge opens", "Mumbai"));
  assert(hasWord("Mumbai's sea bridge opens", "sea  bridge"));
  assert(hasWord("Pune opens new Metro line", "metro"));
  assert(!hasWord("Storms hit Andaman Islands", "land"));
  assert(!hasWord("Storms hit Andaman Islands", "storm"));
  assert(!hasWord("UPI payments reach 20 billion", "pay"));
  assert(hasWord("Rates rise (again)", "(again)"));
});

Deno.test("a hard word must be in the headline, and at most two are kept", () => {
  const headline = METRO.headline;
  const base = { simple: "Pune starts a new train line.", hindi: "पुणे में नई मेट्रो लाइन" };
  const words = (...list: Json[]) => headlineHelpFrom({ ...base, words: list }, headline)!.words;
  assertEquals(words({ word: "Metro", meaning: "a fast city train." }), [
    { word: "Metro", meaning: "a fast city train" },
  ]);
  // Not in the headline, too long, asking, off limits, or there twice: left out alone.
  assertEquals(
    words(
      { word: "airport", meaning: "where planes fly from" },
      { word: "opens", meaning: "word ".repeat(11).trim() },
      { word: "opens", meaning: "what does it mean?" },
      { word: "opens", meaning: "the minister starts it" },
      { word: "new", meaning: "not old" },
      { word: "NEW", meaning: "just made" },
    ),
    [{ word: "new", meaning: "not old" }],
  );
  assertEquals(
    words(
      { word: "Pune", meaning: "a city in India" },
      { word: "opens", meaning: "starts for the first time" },
      { word: "metro", meaning: "a fast city train" },
    ).length,
    HEADLINE_HELP_WORDS,
  );
  // No list, or nothing in it, is still help.
  assertEquals(headlineHelpFrom(base, headline)?.words, []);
  assertEquals(headlineHelpFrom(null, headline), null);
});

Deno.test("Ella's own stories each have help with their headline", () => {
  for (const story of OWN_STORIES) {
    const help = story.headlineHelp!;
    assertEquals(headlineHelpFrom(JSON.parse(JSON.stringify(help)), story.headline), help);
    assert(help.words.length > 0, story.headline);
  }
});
