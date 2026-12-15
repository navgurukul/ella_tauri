/**
 * How the day's story is made: the model picks one item from the day's news
 * and tells it four times (Ella Mobile's `Tutor.writeNews` and its
 * `storyPrompt`, word for word), through the proxy's own DeepSeek key.
 */

import type { ChatConfig } from "./config.ts";
import { endpoint } from "./config.ts";
import { usageFrom } from "./chat.ts";
import type { Usage } from "./store.ts";
import {
  type DayNews,
  dayNewsFrom,
  NEWS_CATEGORIES,
  offLimits,
  offLimitsWord,
  type Place,
  toldForA2,
  whyNotNews,
} from "./news.ts";
import type { NewsItem } from "./news_feed.ts";
import { field, type Json, splitWhitespace } from "./text.ts";

/** How many times the model is asked for a story Ella can tell. */
export const STORY_TRIES = 2;

/** The most the model may write: four tellings with their questions, and the help. */
const STORY_MAX_TOKENS = 3000;

/**
 * What the model is told to choose and write the day's story with: one item
 * from the day's news (`newsList`) a learner of 12 can talk about calmly,
 * told for A2, B1, B2 and C1 from its own facts alone, with Ella's three
 * questions and an answer to each for a learner who does not know.
 */
export function storyPrompt(place: Place): string {
  const prefer = place === "india"
    ? "Today, choose a story about India if one suits; if none does, the best one from " +
      "the rest of the world."
    : "Today, choose a story from outside India if one suits; if none does, the best one " +
      "about India.";
  return "You choose and write today's news story for Ella, a spoken-English tutor app for " +
    "learners in India aged 12 to 30: some at school, many at college, at work or at " +
    "home. Ella reads the story out loud and asks the learner about it, so they practise " +
    "listening and speaking.\n" +
    "\n" +
    "The user message is today's news, one numbered item a line.\n" +
    "\n" +
    "Choose one item. It must be good for a 12-year-old to hear and calm to talk about. " +
    "Never choose an item about deaths, injuries, accidents or disasters; violence, " +
    "crime, the police or the courts; war, the armed forces or terrorism; politics, " +
    "elections, politicians, parties, protests or government quarrels; religion; " +
    "illness or outbreaks; sex, drugs, alcohol, betting or gambling; job losses; or " +
    "anything sad, frightening or divisive. Good choices: science and space, nature and " +
    "the environment, technology and inventions, sport results and records, films, music " +
    "and the arts, festivals and culture, food, travel and transport, and firsts and " +
    "achievements.\n" +
    prefer + "\n" +
    'If no item is suitable at all, reply {"item":null}.\n' +
    "\n" +
    "Then tell the story four times, for learners at CEFR A2, B1, B2 and C1:\n" +
    "- Use only the facts the item gives. Never add a name, number, date, place or detail " +
    "it does not have. Leave out every politician and anything political.\n" +
    "- A2: about 25 to 30 words, in simple present and past tense, with everyday words. " +
    "Use two or three short sentences, and simple words in its questions.\n" +
    "- B1: two or three short sentences, 35 words at most, everyday words.\n" +
    "- B2: three sentences, 50 words at most.\n" +
    "- C1: three sentences, 60 words at most, with richer words.\n" +
    "- Write it to be read out: plain sentences, no quotes, brackets, lists, abbreviations " +
    "or emoji. Never ask a question in the story.\n" +
    "Each telling has three questions, in this order. The learner has just heard the " +
    "story, so never ask something it already says, but for A2's first question.\n" +
    "1. One that makes them think about the story: who it helps, how people might feel, " +
    "or what might happen next. Its answer is not in the story, such as Who will use the " +
    "new metro line most? At A2 only, ask instead something concrete the story says, " +
    "such as Where does the new metro line go?\n" +
    "2. One asking what the learner thinks, such as Is a metro good for a big city?\n" +
    "3. One about the learner's own life that fits every learner, whatever their age and " +
    "whether they study, work or neither. Never assume they are at school or college, or " +
    "have a job. For example, on a science story, ask What interests you most about " +
    "science?, not What do you enjoy at school? Such as How do you get around your town?\n" +
    "Each question is at most twelve words, at the telling's level, and ends with a " +
    "question mark. With each, write an answer a learner might give, at most twelve words, " +
    "never a question.\n" +
    "The headline: at most seven words, present tense, no full stop, such as Pune opens a " +
    "new metro line. One headline for all four.\n" +
    "Then help a learner who does not understand the headline, in headlineHelp:\n" +
    "- simple: the headline said again in very simple English, CEFR A2, one short " +
    "sentence of at most fourteen everyday words, never a question.\n" +
    "- words: the one or two hardest words or short phrases in the headline, each " +
    "copied exactly as the headline has it, with its meaning in at most eight simple " +
    "words. An empty list when every word in it is easy.\n" +
    "- hindi: the headline in everyday Hindi, in Devanagari script, the words people in " +
    "north India use. Keep names as people say them.\n" +
    "\n" +
    "Reply with JSON:\n" +
    '{"item":3,"place":"india","category":"travel","headline":"...","headlineHelp":' +
    '{"simple":"...","words":[{"word":"...","meaning":"..."}],"hindi":"..."},"tellings":{"A2":' +
    '{"story":"...","questions":[{"ask":"...","example":"..."},{"ask":"...",' +
    '"example":"..."},{"ask":"...","example":"..."}]},"B1":{...},"B2":{...},' +
    '"C1":{...}}}\n' +
    "- item: the number of the item you chose.\n" +
    "- place: india when the story happens in India, else world.\n" +
    "- category: what the story is about, the one of these that fits it best: " +
    Object.keys(NEWS_CATEGORIES).join(", ") + ".";
}

/** The day's news as the model reads it: one numbered item a line, with its source. */
export function newsList(items: readonly NewsItem[]): string {
  return items
    .map((item, i) => `${i + 1}. (${item.source}) ${splitWhitespace(item.text).join(" ")}`)
    .join("\n");
}

/**
 * The day's story, chosen from `items` and told four times, for A2, B1, B2
 * and C1, one about `place` if the news has a good one. Null without a key,
 * when the model fails or runs past `budgetMs`, when no item is one Ella may
 * tell, or when what it wrote is not one she can, after [STORY_TRIES] asks.
 */
export async function writeNews(
  items: readonly NewsItem[],
  place: Place,
  chat: ChatConfig,
  fetchFn: typeof fetch,
  budgetMs: number,
  /** Told what each of the model's answers used, for the proxy's spend. */
  used: (usage: Usage) => void = () => {},
): Promise<DayNews | null> {
  if (chat.apiKey === "" || items.length === 0) return null;
  // The item itself is held to the same line as the story: a disaster told
  // without its victims is still a disaster.
  const chosen = (value: Json) => {
    const at = field(value, "item");
    const item = typeof at === "number" ? items[at - 1] : undefined;
    return item === undefined || offLimits(item.text) ? null : item;
  };
  const turnedDown = (value: Json) => {
    const at = field(value, "item");
    const item = typeof at === "number" ? items[at - 1] : undefined;
    const word = item === undefined ? null : offLimitsWord(item.text);
    const headline = field(value, "headline");
    return {
      why: item === undefined
        ? "item not on the list"
        : word !== null
        ? `item off limits: ${word}`
        : whyNotNews(value) ?? "unknown",
      source: item?.source ?? null,
      item: item?.text.slice(0, 80) ?? null,
      headline: (typeof headline === "string" ? headline : "").slice(0, 80),
    };
  };
  const deadline = AbortSignal.timeout(budgetMs);
  for (let attempt = 1; attempt <= STORY_TRIES; attempt++) {
    const value = await askModel(
      storyPrompt(place),
      newsList(items),
      chat,
      fetchFn,
      deadline,
      used,
    );
    if (value === null) return null;
    // No item at all is an answer: nothing today suits.
    if (field(value, "item") === null) {
      console.info("news", { event: "no item suits" });
      return null;
    }
    const item = chosen(value);
    const news = dayNewsFrom(value);
    if (item === null || news === null) {
      console.info("news", { event: "pick turned down", attempt, ...turnedDown(value) });
      continue;
    }
    if (!toldForA2(value)) console.info("news", { event: "no A2 telling, B1's stands in" });
    if (news.headlineHelp === undefined) console.info("news", { event: "no headline help" });
    return { ...news, source: item.source };
  }
  return null;
}

/** The model's JSON answer to `system` and `user`; null when it fails or is not JSON. */
async function askModel(
  system: string,
  user: string,
  chat: ChatConfig,
  fetchFn: typeof fetch,
  signal: AbortSignal,
  used: (usage: Usage) => void,
): Promise<Json | null> {
  try {
    const response = await fetchFn(endpoint(chat.baseUrl, "chat/completions"), {
      method: "POST",
      headers: {
        "authorization": `Bearer ${chat.apiKey}`,
        "content-type": "application/json",
      },
      body: JSON.stringify({
        model: chat.model,
        messages: [{ role: "system", content: system }, { role: "user", content: user }],
        max_tokens: STORY_MAX_TOKENS,
        // Reasoning over a day's news runs past the reply's tokens.
        thinking: { type: "disabled" },
        response_format: { type: "json_object" },
        stream: false,
        user_id: "ella-desktop-news",
      }),
      signal,
    });
    if (!response.ok) {
      await response.body?.cancel();
      console.warn("news", { event: "model refused", status: response.status });
      return null;
    }
    const answer = await response.json() as Json;
    // Counted toward the day's cap even when the answer will not do.
    const spent = usageFrom(field(answer, "usage"), chat.prices);
    if (spent !== null) used(spent);
    const choices = field(answer, "choices");
    const message = Array.isArray(choices) ? field(choices[0] ?? null, "message") : undefined;
    const content = field(message ?? null, "content");
    if (typeof content !== "string") return null;
    const usage = field(answer, "usage");
    console.info("news", {
      event: "model answered",
      prompt: field(usage ?? null, "prompt_tokens") ?? null,
      completion: field(usage ?? null, "completion_tokens") ?? null,
    });
    return JSON.parse(content) as Json;
  } catch (error) {
    const detail = String(error).replaceAll(chat.apiKey, "[key]").slice(0, 200);
    console.warn("news", { event: "model unavailable", detail });
    return null;
  }
}
