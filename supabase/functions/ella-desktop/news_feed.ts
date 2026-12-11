/**
 * The day's news, as News talk's story is chosen from it (`daily_news.ts`):
 * the world's from the science and sport feeds of NASA, ScienceDaily and the
 * BBC, and India's from the RSS feeds of two Indian newspapers. Only headlines
 * and their one-line summaries are read, never whole articles, and the story
 * Ella tells is written afresh from those facts.
 *
 * Every source is a newsroom's own feed. None is a page anyone can edit, such
 * as Wikipedia's Current events: nobody checks a day's story before learners
 * hear it, so a line planted there could steer what Ella tells every learner
 * that day. Add no source that anyone can write to.
 *
 * Ella Mobile's `news_feed.ts`, with the proxy's own User-Agent.
 *
 * Besides DeepSeek and Google Analytics, this is the only place the proxy
 * reaches out to another service. A source that fails or answers late is left out; the
 * others still make a day's news.
 */

import { trim } from "./text.ts";

/** One piece of news a story can be made from. */
export interface NewsItem {
  /** Where it came from: "The Hindu", "NASA". */
  source: string;
  /** The headline and its summary, as plain text. */
  text: string;
}

/** An RSS feed of the day's news. */
interface Feed {
  source: string;
  url: string;
}

/**
 * India's news: the nation's, and science, sport and entertainment, where
 * calm stories are likeliest; and the world's science and sport, since the
 * world's other news is mostly what no story may be about.
 */
export const FEEDS: readonly Feed[] = [
  { source: "The Hindu", url: "https://www.thehindu.com/news/national/feeder/default.rss" },
  { source: "The Hindu", url: "https://www.thehindu.com/sci-tech/feeder/default.rss" },
  { source: "The Hindu", url: "https://www.thehindu.com/sport/feeder/default.rss" },
  { source: "The Hindu", url: "https://www.thehindu.com/entertainment/feeder/default.rss" },
  {
    source: "Hindustan Times",
    url: "https://www.hindustantimes.com/feeds/rss/india-news/rssfeed.xml",
  },
  { source: "NASA", url: "https://www.nasa.gov/news-release/feed/" },
  { source: "ScienceDaily", url: "https://www.sciencedaily.com/rss/top/science.xml" },
  { source: "BBC Sport", url: "https://feeds.bbci.co.uk/sport/rss.xml" },
];

/** Said to every source, so each can tell what reads it. */
export const USER_AGENT = "EllaDesktop/1.0 (https://github.com/navgurukul/ella_tauri)";

/** How long one source may take. */
export const FETCH_MS = 10_000;

/** How old a feed's item may be: the news of the last day and a half. */
export const NEWEST_HOURS = 36;

/** At most this many items from one feed... */
export const PER_SOURCE = 16;

/** ...and this many characters of each, so the model reads the news, not the noise. */
export const ITEM_CHARS = 320;

/**
 * The day's news, from every feed that answers: its items of the last
 * [NEWEST_HOURS], with how many items each feed gave, by its address without
 * the scheme: null for one that failed, and 0 for one that answered with
 * nothing to read, which looks the same as a quiet day but is not. For the
 * log: a feed that stops answering the function's servers is seen there.
 */
export async function gatherFeeds(
  fetchFn: typeof fetch,
  now: Date,
  feeds: readonly Feed[] = FEEDS,
): Promise<{ items: NewsItem[]; gave: Record<string, number | null> }> {
  const got = await Promise.allSettled(
    feeds.map(async (feed) =>
      rssItems(await fetchText(fetchFn, feed.url, "application/rss+xml"), feed.source, now)
    ),
  );
  const items: NewsItem[] = [];
  const gave: Record<string, number | null> = {};
  const seen = new Set<string>();
  got.forEach((result, i) => {
    const address = feeds[i].url.replace(/^https?:\/\/(www\.)?/, "");
    if (result.status === "rejected") {
      gave[address] = null;
      console.warn("news source unavailable", {
        source: feeds[i].source,
        error: String(result.reason),
      });
      return;
    }
    gave[address] = result.value.length;
    for (const item of result.value.slice(0, PER_SOURCE)) {
      const key = item.text.toLowerCase();
      if (seen.has(key)) continue;
      seen.add(key);
      items.push(item);
    }
  });
  return { items, gave };
}

async function fetchText(fetchFn: typeof fetch, url: string, accept: string): Promise<string> {
  const response = await fetchFn(url, {
    headers: { "User-Agent": USER_AGENT, Accept: accept },
    signal: AbortSignal.timeout(FETCH_MS),
  });
  if (!response.ok) {
    await response.body?.cancel();
    throw new Error(`HTTP ${response.status}`);
  }
  return await response.text();
}

// ------------------------------------------------------------------ RSS

/**
 * The items of an RSS feed published in the last [NEWEST_HOURS] before
 * `now`, each its headline and summary as plain text. An item with no date
 * is kept.
 */
export function rssItems(xml: string, source: string, now: Date): NewsItem[] {
  const items: NewsItem[] = [];
  const oldest = now.getTime() - NEWEST_HOURS * 3_600_000;
  for (const [, body] of xml.matchAll(/<item\b[^>]*>([\s\S]*?)<\/item>/g)) {
    const title = plainXml(tag(body, "title"));
    if (title === "") continue;
    const published = Date.parse(tag(body, "pubDate"));
    if (!Number.isNaN(published) && published < oldest) continue;
    const summary = plainXml(tag(body, "description"));
    const text = summary === "" || summary.toLowerCase() === title.toLowerCase()
      ? title
      : `${title}. ${summary}`;
    items.push({ source, text: clip(text) });
  }
  return items;
}

function tag(body: string, name: string): string {
  return body.match(new RegExp(`<${name}\\b[^>]*>([\\s\\S]*?)</${name}>`))?.[1] ?? "";
}

/** An element's text: its CDATA opened, any HTML in it taken out, entities read. */
export function plainXml(text: string): string {
  const opened = text.replace(/<!\[CDATA\[([\s\S]*?)\]\]>/g, "$1");
  // Entities first: a summary's HTML often comes escaped.
  return trim(
    entities(entities(opened))
      .replace(/<[^>]+>/g, " ")
      .replace(/\s+/g, " "),
  );
}

const NAMED: Record<string, string> = {
  amp: "&",
  lt: "<",
  gt: ">",
  quot: '"',
  apos: "'",
  nbsp: " ",
  rsquo: "’",
  lsquo: "‘",
  rdquo: "”",
  ldquo: "“",
  ndash: "–",
  mdash: "—",
  hellip: "…",
};

/**
 * `text` with its entities read. A numbered one that names no character (past
 * U+10FFFF, half a surrogate pair, or nothing at all) stays as it was, rather
 * than throwing and losing the whole feed for the day.
 */
function entities(text: string): string {
  return text.replace(/&(#x[0-9a-f]+|#[0-9]+|[a-z]+);/gi, (whole, name: string) => {
    if (name.startsWith("#")) {
      const hex = name[1] === "x" || name[1] === "X";
      const code = parseInt(name.slice(hex ? 2 : 1), hex ? 16 : 10);
      return isCharacter(code) ? String.fromCodePoint(code) : whole;
    }
    return NAMED[name.toLowerCase()] ?? whole;
  });
}

/** Whether `code` is a character's code point: not NUL, not past U+10FFFF, not a surrogate. */
function isCharacter(code: number): boolean {
  return Number.isInteger(code) && code > 0 && code <= 0x10ffff &&
    !(code >= 0xd800 && code <= 0xdfff);
}

/** `text` cut to [ITEM_CHARS], at a word. */
function clip(text: string): string {
  if (text.length <= ITEM_CHARS) return text;
  const cut = text.slice(0, ITEM_CHARS);
  const space = cut.lastIndexOf(" ");
  return `${space > 0 ? cut.slice(0, space) : cut}…`;
}
