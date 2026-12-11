/**
 * News talk's story of the day, as the proxy makes and keeps it for every
 * laptop: Ella Mobile's `news.ts` (ella_mobile 3f35c08 onwards), its story
 * half, word for word where it can be. The talk itself, which question Ella
 * asks and what she says between them, is the laptop's (`src-tauri/src/news.rs`).
 *
 * A story is the headline, help with it, and four tellings, for A2, B1, B2
 * and C1, each with Ella's three questions. One that is not in that shape,
 * or touches anything off limits (deaths and harm, war, crime, politics,
 * religion, illness...), is never kept. Mobile also holds every line to its
 * English swear lists (`safety.unsayable`); here only the Hindi ones are read,
 * and the laptop holds every line of a story it is given to its own
 * (`safety::flagged`), dropping a story that fails.
 */

import { field, type Json, splitWhitespace, trim } from "./text.ts";

/** The levels a story is told for, one telling each. */
export const NEWS_LEVELS = ["A2", "B1", "B2", "C1"] as const;
export type NewsLevel = typeof NEWS_LEVELS[number];

export interface NewsQuestion {
  /** What Ella asks, which the app underlines. */
  ask: string;
  /** An answer a learner might give, for one who does not know what to say. */
  example: string;
}

/** The story as one level hears it. */
export interface Telling {
  /** What Ella reads out: two or three sentences. */
  story: string;
  /** About the story, what they think, and their own life, in that order. */
  questions: readonly NewsQuestion[];
}

/** India's news or the world's: the days take turns, as far as the news allows. */
export type Place = "india" | "world";

/**
 * What a day's story is about, as the island map's Home names it in its
 * daily row ("Space news", in Word of the day's place for its word): one of
 * these, which the model picks as it writes the story (`storyPrompt`). A
 * story kept before there were any, or whose pick is not one of them, is
 * named by its place instead ([newsCategoryName]).
 */
export const NEWS_CATEGORIES = {
  space: "Space news",
  science: "Science news",
  nature: "Nature news",
  tech: "Tech news",
  sport: "Sports news",
  film: "Film news",
  music: "Music news",
  arts: "Arts news",
  culture: "Culture news",
  food: "Food news",
  travel: "Travel news",
} as const;
export type NewsCategory = keyof typeof NEWS_CATEGORIES;

/** A day's story, as it is kept for every learner. */
export interface DayNews {
  /** On the card: "Pune opens a new metro line". */
  headline: string;
  /** Where its facts came from, for the record: "The Hindu", "NASA". */
  source: string;
  place: Place;
  /** What it is about; none on a story kept before there were categories. */
  category?: NewsCategory;
  /** Help with the headline; none on a story kept before there was any, or whose help would not do. */
  headlineHelp?: HeadlineHelp;
  tellings: Record<NewsLevel, Telling>;
}

/**
 * Help for a learner who does not understand the headline, which the news
 * card's Meaning and Translate buttons show. The headline is the same for
 * every learner and made once a day, so its help is written with it, by the
 * same call: a tap needs no model, and has no limit.
 */
export interface HeadlineHelp {
  /** The headline said again in very simple English: "Pune starts a new train line in the city." */
  simple: string;
  /** Its hard words, copied from it, each with a short meaning: none to [HEADLINE_HELP_WORDS]. */
  words: HeadlineWord[];
  /** The headline in everyday Hindi, in Devanagari. */
  hindi: string;
}

/** One hard word or short phrase of a headline, and what it means in simple English. */
export interface HeadlineWord {
  word: string;
  meaning: string;
}

/** What Home's daily row names `news` by: "Space news", or else "India news" or "World news". */
export function newsCategoryName(news: DayNews): string {
  if (news.category !== undefined) return NEWS_CATEGORIES[news.category];
  return news.place === "india" ? "India news" : "World news";
}

/**
 * `value` as one of [NEWS_CATEGORIES], in any case and with an `s` more or
 * less ("Sports", "film"); null for anything else, which never costs a story
 * its telling.
 */
function categoryFrom(value: Json | undefined): NewsCategory | null {
  if (typeof value !== "string") return null;
  const word = trim(value).toLowerCase();
  for (const key of [word, word.replace(/s$/, ""), `${word}s`]) {
    if (Object.hasOwn(NEWS_CATEGORIES, key)) return key as NewsCategory;
  }
  return null;
}

// ---------------------------------------------------------- what is unsayable

/**
 * Hindi swear words in Devanagari, read without the nukta: Ella Mobile's
 * `line_help.HINDI_SWEARS`, for the headline's Hindi.
 */
const HINDI_SWEARS = [
  "चूतिया",
  "चुतिया",
  "मादरचोद",
  "बहनचोद",
  "भेनचोद",
  "भोसडी",
  "भोसडा",
  "गांडू",
  "रंडी",
  "हरामी",
  "हरामजादा",
  "हरामजादी",
  "लौडा",
  "लौडे",
  "भडवा",
  "कमीना",
  "कमीनी",
];

/** Whether `text` has a Hindi swear word in it ([HINDI_SWEARS]). */
export function unfitMeaning(text: string): boolean {
  const plain = text.normalize("NFC").replace(/\u093C/g, "");
  return HINDI_SWEARS.some((word) => plain.includes(word));
}

/**
 * What the proxy holds every line to besides [offLimits]: Mobile's
 * `unsayable`, but for its English swear lists, which the laptop applies
 * (see the top of this file).
 */
function unsayable(text: string): boolean {
  return unfitMeaning(text);
}

// ------------------------------------------------------------- a day's story

/** The most words a telling's story may have, by level. */
export const STORY_MAX_WORDS: Record<NewsLevel, number> = { A2: 30, B1: 40, B2: 55, C1: 65 };
const STORY_MIN_WORDS: Record<NewsLevel, number> = { A2: 25, B1: 8, B2: 8, C1: 8 };

/** The most words in a headline, which the card shows in two lines at most. */
export const HEADLINE_MAX_WORDS = 8;

/** The most words in a question, or in its example answer. */
export const QUESTION_MAX_WORDS = 14;

/** Each telling asks this many questions. */
export const QUESTIONS = 3;

/**
 * What Ella may never say, nor any story be about: deaths and harm, war,
 * crime, politics and religion. Her reactions in a News talk are held to it
 * ([offLimitsSaid]), as stories are, with [STORY_OFF_LIMITS] too.
 */
const SAID_OFF_LIMITS = new RegExp(
  "\\b(" + [
    "kill(s|ed|ing)?",
    "dead",
    "deaths?",
    "die(s|d)?",
    "dying",
    "murder\\w*",
    "wars?",
    "attack(s|ed|ing)?",
    "bomb\\w*",
    "terror\\w*",
    "shoot(s|ing|ings)?",
    "guns?",
    "weapons?",
    "missiles?",
    "army",
    "military",
    "troops",
    "soldiers?",
    "rape\\w*",
    "suicide",
    "injur\\w*",
    "wounded",
    "victims?",
    "crash(es|ed)?",
    "collapsed?",
    "earthquakes?",
    "floods?",
    "cyclones?",
    "hurricanes?",
    "tsunamis?",
    "elect(ion|ions|ed|oral)",
    "votes?",
    "voting",
    "politic\\w*",
    "ministers?",
    "parliament",
    "protest\\w*",
    "arrest\\w*",
    "police",
    "prison",
    "jail\\w*",
    "supreme court",
    "high court",
    "religio\\w*",
    "temples?",
    "mosques?",
    "churche?s?",
    "gods?",
    "pope",
    "caste",
    "riots?",
    "hostages?",
    "drugs?",
    "alcohol",
    "betting",
    "gambl\\w*",
    "sex\\w*",
    "abuse\\w*",
  ].join("|") + ")\\b",
  "i",
);

/**
 * What no story may be about besides [SAID_OFF_LIMITS], whatever the model
 * chose: disasters and accidents, illness, crime and the courts, party
 * politics and lost jobs. A backstop for the instructions (`newsPrompt`), so
 * it errs on the side of leaving a story out. Words with a calm everyday
 * sense ("party", "court", "health", "fire", "judges", "rescue", "missing",
 * "accidentally", "infectious", "ill-fated", "government") are listed only
 * in the phrases that mean harm or politics ("fire breaks out", "rescue
 * teams", "went missing", "state government"), and the names that are only political (parties,
 * "govt", "HC") alone. Not held to Ella's own reactions, which say "I hope
 * nobody was hurt" and "I was missing you" kindly.
 */
const STORY_OFF_LIMITS = new RegExp(
  "\\b(" + [
    // Disasters, accidents and harm.
    "disasters?",
    "accidents?",
    "landslides?",
    "stampedes?",
    "fires? (breaks?|broke) out",
    "(house|factory|forest|building|shop|godown|bus|train) fires?",
    "(catch(es)?|caught) fire",
    "blaze",
    "explosions?",
    "blasts?",
    "drown\\w*",
    "(people|persons|workers|miners|labourers|villagers|passengers|families|children) (are |were )?trapped",
    "(missing (people|persons?|villagers|children|child|boys?|girls?|men|man|women|woman|students?|fishermen|climbers?|trekkers?))",
    "(go(es)?|gone|went) missing",
    "rescue (teams?|operations?|ops|workers|efforts?|missions?)",
    "hurt",
    "trag(ic|edy|edies)",
    "mourn\\w*",
    "funerals?",
    // Illness.
    "ill(?!-)",
    "illness(es)?",
    "diseases?",
    "virus(es)?",
    "outbreaks?",
    "infect(ed|ing|ion|ions|s)?",
    "epidemics?",
    "pandemics?",
    "hospitali[sz](ed|ation)",
    "(admitted to|in) hospital",
    "cancer",
    "covid\\w*",
    "nipah",
    "mpox",
    "dengue",
    "malaria",
    "concussions?",
    // Crime, cheating and the courts.
    "crimes?",
    "criminals?",
    "scams?",
    "fraud\\w*",
    "theft",
    "thie(f|ves)",
    "robb\\w*",
    "smuggl\\w*",
    "match[- ]fixing",
    "doping",
    "hc",
    "verdicts?",
    "lawsuits?",
    "sued",
    "quash\\w*",
    // Politics and government.
    "govt",
    "(state|central|union|federal|national|interim|coalition) governments?",
    "government (decisions?|orders?|polic(y|ies)|moves?|bills?|formation|schemes?)",
    "bjp",
    "(?<!science )congress",
    "ncp",
    "tmc",
    "dmk",
    "aiadmk",
    "shiv[-\\s]*sena",
    "lok[-\\s]*sabha",
    "rajya[-\\s]*sabha",
    "mlas?",
    "(?<!(council|club|class|student|school) )president(s|ial)?",
    "modi",
    "trump",
    "tariffs?",
    "sanctions?",
    "polls",
    "(exit|opinion) polls?",
    "poll (body|panel|results?|dates?|campaign)",
    // Lost jobs and money.
    "layoffs?",
    "laid off",
    "lay off",
    "recession",
  ].join("|") + ")\\b",
  "i",
);

/**
 * Whether a story, or the item it came from, touches anything off limits:
 * [SAID_OFF_LIMITS] or [STORY_OFF_LIMITS].
 */
export function offLimits(text: string): boolean {
  return SAID_OFF_LIMITS.test(text) || STORY_OFF_LIMITS.test(text);
}

/**
 * The first word or phrase in `text` that is off limits ([offLimits]); null
 * when none is. For the log, so a story turned down says which word did it.
 */
export function offLimitsWord(text: string): string | null {
  return (SAID_OFF_LIMITS.exec(text) ?? STORY_OFF_LIMITS.exec(text))?.[0] ?? null;
}

/** Whether Ella's own reaction in a News talk says anything she may not ([SAID_OFF_LIMITS]). */
export function offLimitsSaid(text: string): boolean {
  return SAID_OFF_LIMITS.test(text);
}

/**
 * A day's story out of `value`, as the model writes it or as it is kept, or
 * null when it is not one Ella can tell: a telling missing or too long, a
 * question too many or too few, or anything she must not say.
 */
export function dayNewsFrom(value: Json): DayNews | null {
  const news = shapedNews(value);
  return news !== null && sayable(news) ? news : null;
}

/**
 * Why `value` is not a story Ella can tell ([dayNewsFrom] gives null): it is
 * not in a story's shape, or one of its lines has a word she may not say,
 * which is named. Null for one she can tell. For the log.
 */
export function whyNotNews(value: Json): string | null {
  const news = shapedNews(value);
  if (news === null) return "not in a story's shape";
  for (const line of linesOf(news)) {
    const word = offLimitsWord(line);
    if (word !== null) return `off-limits word: ${word}`;
    if (unsayable(line)) return "a line Ella must not say";
  }
  return null;
}

/** A day's story out of `value` when it has a story's shape, whatever it says. */
function shapedNews(value: Json): DayNews | null {
  const headline = cleanLine(field(value, "headline"));
  if (headline === null) return null;
  const headlineWords = splitWhitespace(headline).length;
  if (headlineWords === 0 || headlineWords > HEADLINE_MAX_WORDS) return null;
  const place = field(value, "place");
  const source = field(value, "source");
  const tellings = field(value, "tellings") ?? null;
  const told: Partial<Record<NewsLevel, Telling>> = {};
  for (const level of ["B1", "B2", "C1"] as const) {
    const telling = tellingFrom(field(tellings, level) ?? null, STORY_MAX_WORDS[level]);
    if (telling === null) return null;
    told[level] = telling;
  }
  // A story without an A2 telling Ella can use, as one kept before A2 was
  // told or one the model told too long or too short, is still the day's
  // story for everyone: an A2 learner in the rollout hears B1's telling.
  told.A2 = a2Telling(tellings) ?? told.B1!;
  const category = categoryFrom(field(value, "category"));
  const shown = headline.replace(/[.!]+$/, "");
  return {
    headline: shown,
    source: typeof source === "string" ? trim(source) : "",
    place: place === "india" ? "india" : "world",
    ...(category === null ? {} : { category }),
    ...headlineHelpOf(field(value, "headlineHelp"), shown),
    tellings: told as Record<NewsLevel, Telling>,
  };
}

/** The most words in a headline said simply ([HeadlineHelp.simple]). */
export const HEADLINE_SIMPLE_MAX_WORDS = 16;

/** The most hard words a headline's help explains. */
export const HEADLINE_HELP_WORDS = 2;

/** The most words in a hard word or phrase, and in its meaning. */
const HELP_WORD_MAX_WORDS = 3;
const HELP_MEANING_MAX_WORDS = 10;

/** The longest headline in Hindi, in characters: a headline is a line. */
const HEADLINE_HINDI_MAX_CHARS = 120;

/**
 * The help for `headline` out of `value`, as the model writes it or as it is
 * kept, or null when it will not do: its simple English or its Hindi missing,
 * too long, asking a question, or saying anything Ella may not. A hard word
 * that is not in the headline, or whose meaning will not do, is left out on
 * its own. Help that will not do never costs the day its story: the card just
 * has no buttons.
 */
export function headlineHelpFrom(value: Json | undefined, headline: string): HeadlineHelp | null {
  const simple = cleanLine(field(value ?? null, "simple"));
  if (simple === null || simple.includes("?") || !fits(simple, HEADLINE_SIMPLE_MAX_WORDS)) {
    return null;
  }
  const hindi = cleanLine(field(value ?? null, "hindi"));
  if (
    hindi === null || !/[\u0900-\u097F]/.test(hindi) || hindi.includes("?") ||
    hindi.length > HEADLINE_HINDI_MAX_CHARS || unfitMeaning(hindi) || unsayable(hindi)
  ) {
    return null;
  }
  if (!fine(simple)) return null;
  const raw = field(value ?? null, "words");
  const words: HeadlineWord[] = [];
  for (const entry of Array.isArray(raw) ? raw : []) {
    const word = cleanLine(field(entry, "word"));
    const meaning = cleanLine(field(entry, "meaning"));
    if (word === null || meaning === null || meaning.includes("?")) continue;
    if (!fits(word, HELP_WORD_MAX_WORDS) || !fits(meaning, HELP_MEANING_MAX_WORDS)) continue;
    if (!hasWord(headline, word) || !fine(meaning)) continue;
    if (words.some((w) => w.word.toLowerCase() === word.toLowerCase())) continue;
    words.push({ word, meaning: meaning.replace(/[.!]+$/, "") });
    if (words.length === HEADLINE_HELP_WORDS) break;
  }
  return { simple: /[.!]$/.test(simple) ? simple : `${simple}.`, words, hindi };
}

/**
 * Whether `word` (a word or short phrase) is in `text` as whole words, case
 * aside: "land" is not in "Andaman Islands", but "Mumbai" is in "Mumbai's".
 */
export function hasWord(text: string, word: string): boolean {
  const escaped = word.trim().replace(/[.*+?^${}()|[\]\\]/g, "\\$&").replace(/\s+/g, "\\s+");
  return new RegExp(`(?<![\\p{L}\\p{M}\\p{N}])${escaped}(?![\\p{L}\\p{M}\\p{N}])`, "iu").test(text);
}

/** [headlineHelpFrom] as a field to spread: `{ headlineHelp }`, or nothing. */
function headlineHelpOf(
  value: Json | undefined,
  headline: string,
): { headlineHelp?: HeadlineHelp } {
  const help = headlineHelpFrom(value, headline);
  return help === null ? {} : { headlineHelp: help };
}

/** Whether Ella may show `line`: nothing unsayable, nothing off limits. */
function fine(line: string): boolean {
  return !unsayable(line) && !offLimits(line);
}

/** The A2 telling among `tellings`, or null when there is none Ella can use. */
function a2Telling(tellings: Json): Telling | null {
  return tellingFrom(field(tellings, "A2") ?? null, STORY_MAX_WORDS.A2, STORY_MIN_WORDS.A2);
}

/**
 * Whether the story in `value` has an A2 telling of its own ([dayNewsFrom]
 * gives A2 learners B1's when not). For the log.
 */
export function toldForA2(value: Json): boolean {
  return a2Telling(field(value, "tellings") ?? null) !== null;
}

function tellingFrom(value: Json, maxWords: number, minWords = 8): Telling | null {
  const story = cleanLine(field(value, "story"));
  if (story === null) return null;
  const words = splitWhitespace(story).length;
  // A story is told, never asked: its questions come after it.
  if (words < minWords || words > maxWords || story.includes("?")) return null;
  const raw = field(value, "questions");
  if (!Array.isArray(raw) || raw.length !== QUESTIONS) return null;
  const questions: NewsQuestion[] = [];
  for (const q of raw) {
    const ask = cleanLine(field(q, "ask"));
    const example = cleanLine(field(q, "example"));
    if (ask === null || example === null || !ask.endsWith("?") || example.includes("?")) {
      return null;
    }
    if (!fits(ask, QUESTION_MAX_WORDS) || !fits(example, QUESTION_MAX_WORDS)) return null;
    questions.push({ ask, example: /[.!]$/.test(example) ? example : `${example}.` });
  }
  return { story: /[.!]$/.test(story) ? story : `${story}.`, questions };
}

/** One line of plain text, or null for anything else or nothing. */
function cleanLine(value: Json | undefined): string | null {
  if (typeof value !== "string") return null;
  const line = trim(value.replace(/\s+/g, " "));
  if (line === "" || /[*#_~`<>\[\]{}|\\]/.test(line)) return null;
  return line;
}

function fits(text: string, maxWords: number): boolean {
  const words = splitWhitespace(text).length;
  return words > 0 && words <= maxWords;
}

/** Whether Ella may say every line of `news`. */
function sayable(news: DayNews): boolean {
  return linesOf(news).every((line) => !unsayable(line) && !offLimits(line));
}

/** Every line of `news` that is shown or said: its headline, stories, questions and examples. */
function linesOf(news: DayNews): string[] {
  return [
    news.headline,
    ...NEWS_LEVELS.flatMap((level) => {
      const { story, questions } = news.tellings[level];
      return [story, ...questions.flatMap((q) => [q.ask, q.example])];
    }),
  ];
}

// ----------------------------------------------------- Ella's own stories

/**
 * Stories Ella can always tell, for a day when the news gives none she may:
 * past news, each with its year, so none passes for today's.
 */
export const OWN_STORIES: readonly DayNews[] = [
  {
    headline: "India lands near the Moon's south pole",
    source: "Ella",
    place: "india",
    category: "space",
    headlineHelp: {
      simple: "India's spaceship comes down safely on the Moon, near its south pole.",
      words: [
        { word: "lands", meaning: "comes down safely on the ground" },
        { word: "south pole", meaning: "the part at the very bottom" },
      ],
      hindi: "भारत चाँद के दक्षिणी ध्रुव के पास उतरा",
    },
    tellings: {
      A2: {
        story: "In 2023, Chandrayaan-3 landed on the Moon. It landed near the Moon's south " +
          "pole. India was the first country to land there. Many people in India watched the news.",
        questions: [
          { ask: "What did Chandrayaan-3 land on?", example: "It landed on the Moon." },
          { ask: "Was this good news for India?", example: "Yes, it made many people happy." },
          { ask: "What news do you like to hear?", example: "I like news about sport." },
        ],
      },
      B1: {
        story: "In August 2023, India's Chandrayaan-3 landed on the Moon. " +
          "It landed near the Moon's south pole. India was the first country to land there.",
        questions: [
          {
            ask: "Who do you think felt proudest that day?",
            example: "The scientists who built it, I think.",
          },
          { ask: "Why is space travel important?", example: "It helps us learn new things." },
          { ask: "Would you like to go to space?", example: "Yes, I want to see the Earth." },
        ],
      },
      B2: {
        story: "In August 2023, India's Chandrayaan-3 mission landed gently on the Moon, " +
          "close to its south pole. No country had landed in that area before, " +
          "and people across India celebrated the news.",
        questions: [
          {
            ask: "Why might scientists want to land near the south pole?",
            example: "Maybe they want to find water there.",
          },
          {
            ask: "Should countries spend money on space missions?",
            example: "Yes, because they teach us a lot.",
          },
          {
            ask: "How did you hear about the landing?",
            example: "I watched it live on TV with my family.",
          },
        ],
      },
      C1: {
        story: "In August 2023, India's Chandrayaan-3 mission achieved a soft landing near " +
          "the Moon's south pole, a region no country had reached before. The success made " +
          "India only the fourth nation to land on the Moon and inspired millions of students.",
        questions: [
          {
            ask: "What do you think the mission team felt at that moment?",
            example: "Relief, and huge pride after years of hard work.",
          },
          {
            ask: "What can a mission like this inspire young people to do?",
            example: "It can inspire them to study science.",
          },
          {
            ask: "Which achievement has made you proud recently?",
            example: "Finishing my first long run made me proud.",
          },
        ],
      },
    },
  },
  {
    headline: "Kochi opens India's first water metro",
    source: "Ella",
    place: "india",
    category: "travel",
    headlineHelp: {
      simple: "Kochi starts India's first city service with boats, like a metro train.",
      words: [{ word: "water metro", meaning: "a city service with boats, like a metro" }],
      hindi: "कोच्चि में भारत की पहली वॉटर मेट्रो शुरू हुई",
    },
    tellings: {
      A2: {
        story: "In April 2023, Kochi opened India's first water metro. Electric boats carry " +
          "people across the water. They connect the city to nearby islands each day.",
        questions: [
          { ask: "What carries people across the water?", example: "Electric boats carry people." },
          { ask: "Is a water metro useful?", example: "Yes, it helps people travel." },
          { ask: "How do you travel around your town?", example: "I go by bus." },
        ],
      },
      B1: {
        story: "In April 2023, Kochi in Kerala opened India's first water metro. " +
          "Electric boats take people across the water. They link the city to islands nearby.",
        questions: [
          {
            ask: "Who do you think uses these boats most?",
            example: "People who live on the islands, I think.",
          },
          { ask: "Is a boat better than a bus?", example: "Yes, a boat is quiet and nice." },
          { ask: "How do you get around your town?", example: "I go everywhere by bus." },
        ],
      },
      B2: {
        story: "In April 2023, Kochi in Kerala opened India's first water metro. Its electric " +
          "boats carry passengers between the city and the islands around it, " +
          "giving people a quieter and cleaner way to travel.",
        questions: [
          {
            ask: "How might the boats change life on the islands?",
            example: "People can reach the city much faster.",
          },
          {
            ask: "Could a water metro work in other Indian cities?",
            example: "Yes, in cities with rivers or lakes.",
          },
          {
            ask: "What would make travel in your town easier?",
            example: "More buses would make it much easier.",
          },
        ],
      },
      C1: {
        story: "In April 2023, Kochi in Kerala launched India's first water metro, a network " +
          "of electric boats linking the city with the surrounding islands. For many " +
          "islanders, it turned a long, tiring journey into a short and comfortable ride.",
        questions: [
          {
            ask: "Who else, besides islanders, might enjoy the water metro?",
            example: "Tourists, who can now see the backwaters easily.",
          },
          {
            ask: "Why might cities choose electric boats over diesel ones?",
            example: "Electric boats are cleaner and much quieter.",
          },
          {
            ask: "Which journey in your life would you most like to shorten?",
            example: "My daily trip to the office, definitely.",
          },
        ],
      },
    },
  },
  {
    headline: "Neeraj Chopra wins Olympic gold",
    source: "Ella",
    place: "india",
    category: "sport",
    headlineHelp: {
      simple: "Neeraj Chopra comes first at the Olympic Games and gets the gold medal.",
      words: [{ word: "Olympic gold", meaning: "the medal for first place at the Olympics" }],
      hindi: "नीरज चोपड़ा ने ओलंपिक में गोल्ड मेडल जीता",
    },
    tellings: {
      A2: {
        story: "In 2021, Neeraj Chopra won gold at the Tokyo Olympics. He threw a javelin " +
          "farther than anyone else. It was India's first Olympic athletics gold medal.",
        questions: [
          { ask: "What did Neeraj Chopra win?", example: "He won a gold medal." },
          { ask: "Do you enjoy watching sports?", example: "Yes, I like watching cricket." },
          { ask: "What sport do you like to play?", example: "I like to play badminton." },
        ],
      },
      B1: {
        story: "In 2021, Neeraj Chopra won a gold medal at the Tokyo Olympics. " +
          "He threw the javelin further than everyone. " +
          "It was India's first Olympic gold in athletics.",
        questions: [
          {
            ask: "How do you think he felt after his throw?",
            example: "Very happy and very proud, I think.",
          },
          { ask: "Why do people love sports stars?", example: "Because they work very hard." },
          { ask: "What sport do you like to watch?", example: "I like to watch cricket." },
        ],
      },
      B2: {
        story: "At the Tokyo Olympics in 2021, Neeraj Chopra won the gold medal in the " +
          "javelin. It was India's first ever Olympic gold in athletics, " +
          "and it made him a hero for young athletes across the country.",
        questions: [
          {
            ask: "What do you think he did to train for this?",
            example: "He practised his throws every single day.",
          },
          {
            ask: "Do sports heroes help children follow their dreams?",
            example: "Yes, they show that hard work pays off.",
          },
          {
            ask: "Which sport would you like to be good at?",
            example: "I would like to be good at badminton.",
          },
        ],
      },
      C1: {
        story: "At the Tokyo Olympics in 2021, Neeraj Chopra claimed gold in the javelin, " +
          "ending India's long wait for an Olympic title in athletics. His victory sparked " +
          "fresh interest in field events among young athletes all over the country.",
        questions: [
          {
            ask: "What do you think kept him going through years of training?",
            example: "His dream of winning for India, I believe.",
          },
          {
            ask: "Why might one victory change how a country sees a sport?",
            example: "Because people start believing they can win too.",
          },
          {
            ask: "Who has inspired you to work harder at something?",
            example: "My elder sister inspired me to study harder.",
          },
        ],
      },
    },
  },
];

/** The story of Ella's own told on `day` (`YYYY-MM-DD`): one each day, in turn. */
export function ownStory(day: string, stories: readonly DayNews[] = OWN_STORIES): DayNews {
  const number = Math.floor(Date.parse(`${day}T00:00:00Z`) / 86_400_000);
  return stories[((number % stories.length) + stories.length) % stories.length];
}
