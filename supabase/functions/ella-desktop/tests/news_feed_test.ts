import { assert, assertEquals } from "@std/assert";
import {
  FEEDS,
  gatherFeeds,
  ITEM_CHARS,
  PER_SOURCE,
  plainXml,
  rssItems,
  USER_AGENT,
} from "../news_feed.ts";

Deno.test("no story is made from a page anyone can edit", () => {
  // Nobody checks a day's story before learners hear it (#149).
  for (const feed of FEEDS) {
    const host = new URL(feed.url).hostname;
    assert(!/wiki|reddit|medium\.com|blogspot|wordpress/i.test(host), host);
    assertEquals(new URL(feed.url).protocol, "https:");
  }
});

const RSS = `<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0"><channel><title>The Hindu - Sport</title>
<item><title><![CDATA[ Comeback man Hoblidhar storms to win in 100m ]]></title>
<description><![CDATA[<p>The sprinter clocked 10.3 seconds &amp; beat the field.</p>]]></description>
<pubDate>Sat, 10 Oct 2026 16:10:39 +0530</pubDate></item>
<item><title>India&#8217;s top-tier league set for a new chapter</title>
<description>India&amp;rsquo;s top-tier league set for a new chapter</description>
<pubDate>Sat, 10 Oct 2026 09:00:00 +0530</pubDate></item>
<item><title>Last week's final</title><pubDate>Sat, 03 Oct 2026 10:00:00 +0530</pubDate></item>
<item><title></title><description>No headline</description></item>
</channel></rss>`;

Deno.test("a feed's items of the last day and a half read as headline and summary", () => {
  const items = rssItems(RSS, "The Hindu", new Date("2026-10-10T12:00:00Z"));
  assertEquals(items, [
    {
      source: "The Hindu",
      text: "Comeback man Hoblidhar storms to win in 100m. The sprinter clocked 10.3 seconds " +
        "& beat the field.",
    },
    // A summary that only says the headline again is left off.
    { source: "The Hindu", text: "India’s top-tier league set for a new chapter" },
  ]);
  assertEquals(plainXml("Tom &amp;amp; Jerry &lt;b&gt;live&lt;/b&gt;"), "Tom & Jerry live");
});

Deno.test("a number that names no character stays as it was, and the feed still reads", () => {
  assertEquals(plainXml("A &#x1F3CF; match &#8217;"), "A \u{1F3CF} match \u2019");
  assertEquals(
    plainXml("Past &#x110000; half &#55296; none &#0; ok"),
    "Past &#x110000; half &#55296; none &#0; ok",
  );
  const xml = "<rss><channel><item><title>Odd &#x110000; headline</title></item>" +
    "<item><title>Calm news</title></item></channel></rss>";
  assertEquals(rssItems(xml, "The Hindu", new Date()).map((i) => i.text), [
    "Odd &#x110000; headline",
    "Calm news",
  ]);
});

Deno.test("the day's news comes from every source that answers, each item once and cut short", async () => {
  const asked: { url: string; agent: string | null }[] = [];
  const long = "Scientists find a new kind of frog in the Western Ghats. " +
    "It sings. ".repeat(60);
  const feed = (title: string) =>
    `<rss><channel>${
      [title, title, ...Array.from({ length: 30 }, (_, i) => `${title} ${i}`)]
        .map((t) => `<item><title>${t}</title></item>`).join("")
    }</channel></rss>`;
  const fetchFn = (input: string | URL | Request, init?: RequestInit) => {
    const url = String(input);
    asked.push({ url, agent: new Headers(init?.headers).get("User-Agent") });
    if (url.includes("sciencedaily")) {
      return Promise.resolve(
        new Response(`<rss><channel><item><title>${long}</title></item></channel></rss>`),
      );
    }
    if (url.includes("sport")) return Promise.reject(new TypeError("connection reset"));
    if (url.includes("hindustantimes")) return Promise.resolve(new Response("", { status: 503 }));
    return Promise.resolve(new Response(feed(`News from ${new URL(url).pathname}`)));
  };
  const { items } = await gatherFeeds(fetchFn as typeof fetch, new Date("2026-10-10T06:00:00Z"));
  // Each feed once, and nothing else.
  assertEquals(asked.map((a) => a.url), FEEDS.map((f) => f.url));
  assert(asked.every((a) => a.agent === USER_AGENT));
  const science = items.filter((i) => i.source === "ScienceDaily");
  assertEquals(science.length, 1);
  assert(science[0].text.length <= ITEM_CHARS + 1);
  assert(science[0].text.startsWith("Scientists find a new kind of frog"));
  assert(science[0].text.endsWith("…"));
  // The feeds that answered, each item once, at most [PER_SOURCE] from each.
  const hindu = items.filter((i) => i.source === "The Hindu");
  // Three of its four feeds answered; each sent one headline twice.
  assertEquals(hindu.length, 3 * (PER_SOURCE - 1));
  assertEquals(new Set(hindu.map((i) => i.text)).size, hindu.length);
});

Deno.test("what each feed gave is counted: nothing to read is 0, and a feed that failed is null", async () => {
  const calm = "<rss><channel><item><title>Calm news</title></item>" +
    "<item><title>More calm news</title></item></channel></rss>";
  const fetchFn = (input: string | URL | Request) => {
    const url = String(input);
    // A page in a feed's place, as a site sends a server it does not trust.
    if (url.includes("sciencedaily")) {
      return Promise.resolve(new Response("<html><body>Just a moment...</body></html>"));
    }
    if (url.includes("bbci")) return Promise.reject(new TypeError("connection reset"));
    if (url.includes("hindustantimes")) return Promise.resolve(new Response("", { status: 403 }));
    return Promise.resolve(new Response(calm));
  };
  const { items, gave } = await gatherFeeds(
    fetchFn as typeof fetch,
    new Date("2026-10-10T06:00:00Z"),
  );
  assertEquals(gave, {
    "thehindu.com/news/national/feeder/default.rss": 2,
    "thehindu.com/sci-tech/feeder/default.rss": 2,
    "thehindu.com/sport/feeder/default.rss": 2,
    "thehindu.com/entertainment/feeder/default.rss": 2,
    "hindustantimes.com/feeds/rss/india-news/rssfeed.xml": null,
    "nasa.gov/news-release/feed/": 2,
    "sciencedaily.com/rss/top/science.xml": 0,
    "feeds.bbci.co.uk/sport/rss.xml": null,
  });
  // A feed is counted by what it gave, before a headline several gave is kept once.
  assertEquals(items.map((item) => item.text), ["Calm news", "More calm news"]);
});
