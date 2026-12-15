//! News talk: Ella reads the learner one short story from the day's news,
//! then asks three questions: one about the story, one for what they think,
//! and one about their own life. Ella Mobile's `news.ts`, its talk half,
//! word for word where it can be.
//!
//! Every learner hears the same story on a day, told for their level: the
//! proxy makes it once a day from the news and keeps it, four tellings of it,
//! for A2, B1, B2 and C1 (`supabase/functions/ella-desktop/daily_news.ts`).
//! The laptop asks for it (`CloudLlm::day_news`) and holds every line of it
//! to its own filter before Home offers it ([checked]). Ella's questions are
//! written with it, so which one she asks is decided here, never by the
//! model; the model only reacts to each answer in a few words
//! (`infrastructure::news_prompt`).
//!
//! A talk keeps a copy of its story, so a new day's story never changes a
//! talk already under way. A learner who does not know gets an example to
//! follow, and one Ella could not make out gets the question again; the
//! second time, Ella moves on. One who did not understand the story, or asks
//! her to explain it, hears it explained once more simply, then the question
//! again. One who asks what a word means hears it explained, as often as they
//! ask. The talk closes once the third question is answered.

use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::{
    domain::{NewsShown, Topic},
    infrastructure::safety,
    words::{comparable, stuck_on},
};

pub const NEWS_TOPIC_ID: &str = "news-talk";
pub const NEWS_TOPIC_LABEL: &str = "News talk";

/// The levels a story is told for, one telling each.
pub const NEWS_LEVELS: [&str; 4] = ["A2", "B1", "B2", "C1"];

/// The lowest level News talk opens at, as on the phone.
pub const OPENS_AT: &str = "A2";

/// Each telling asks this many questions.
pub const QUESTIONS: usize = 3;

/// The most words in a hard word or phrase of the headline's help.
const HELP_WORD_MAX_WORDS: usize = 3;

/// What Ella says as the talk ends.
pub const LAST_WORDS: &str = "Come back tomorrow for more news.";

/// Her thanks before [LAST_WORDS], which fits whatever the last answer was.
pub const THANKS: &str = "Thanks for talking about the news with me.";

/// What Ella says when she cannot explain a word: no model, and the
/// headline's help has none.
pub const CANT_EXPLAIN_WORD: &str = "Sorry, I can't explain that word right now.";

/// What Ella says before moving on from a question the learner could not answer.
const MOVE_ON: &str = "That's okay.";

/// Ella's few words on an answer without the model: only her thanks, never a judgement.
pub const SCRIPTED_REACTION: &str = "Thank you!";

/// What a day's story is about, as Home names it: "Space news".
const NEWS_CATEGORIES: &[(&str, &str)] = &[
    ("space", "Space news"),
    ("science", "Science news"),
    ("nature", "Nature news"),
    ("tech", "Tech news"),
    ("sport", "Sports news"),
    ("film", "Film news"),
    ("music", "Music news"),
    ("arts", "Arts news"),
    ("culture", "Culture news"),
    ("food", "Food news"),
    ("travel", "Travel news"),
];

/// One of Ella's questions on a story.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NewsQuestion {
    /// What Ella asks.
    pub ask: String,
    /// An answer a learner might give, for one who does not know what to say.
    pub example: String,
}

/// The story as one level hears it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Telling {
    /// What Ella reads out: two or three sentences.
    pub story: String,
    /// About the story, what they think, and their own life, in that order.
    pub questions: Vec<NewsQuestion>,
}

/// Help for a learner who does not understand the headline, which the news
/// card's Meaning and Translate show. Written with the story, by the proxy.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HeadlineHelp {
    /// The headline said again in very simple English.
    pub simple: String,
    /// Its hard words, each with a short meaning.
    #[serde(default)]
    pub words: Vec<HeadlineWord>,
    /// The headline in everyday Hindi, in Devanagari.
    pub hindi: String,
}

/// One hard word or short phrase of a headline, and what it means.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HeadlineWord {
    pub word: String,
    pub meaning: String,
}

/// A day's story, as the proxy keeps it for every learner.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DayNews {
    pub headline: String,
    /// Where its facts came from: "The Hindu".
    #[serde(default)]
    pub source: String,
    /// `india` or `world`.
    #[serde(default)]
    pub place: String,
    /// What it is about; none on a story from before there were categories.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headline_help: Option<HeadlineHelp>,
    /// One telling for each of [NEWS_LEVELS].
    pub tellings: std::collections::BTreeMap<String, Telling>,
}

/// The story the proxy tells a laptop (`GET /v1/news`): the day's, or the
/// newest of the last few days', or one of Ella's own.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TalkNews {
    pub news: DayNews,
    /// The day it was made for, `YYYY-MM-DD`; empty for one of Ella's own.
    #[serde(default)]
    pub day: String,
    /// Whether it is the day's own news.
    #[serde(default)]
    pub fresh: bool,
}

/// A story is offered for at most this many days after the one it was made
/// for: a laptop offline for longer has no news card. The proxy falls back
/// no further (`RECENT_DAYS` in `daily_news.ts`), or every laptop would drop
/// the story it is told.
pub const NEWS_KEPT_DAYS: i64 = 2;

/// Today in India, `YYYY-MM-DD`: the day the proxy makes its stories for.
pub fn india_today() -> String {
    (chrono::Utc::now() + chrono::Duration::minutes(5 * 60 + 30)).format("%Y-%m-%d").to_string()
}

/// `told` as of `today` in India: the day's own news (`fresh`) only on its
/// own day; none once it is more than `NEWS_KEPT_DAYS` old. One of Ella's
/// own, with no day, is as it was.
pub fn as_of(told: TalkNews, today: &str) -> Option<TalkNews> {
    if told.day.is_empty() {
        return Some(told);
    }
    let parse = |day: &str| chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").ok();
    let (Some(day), Some(now)) = (parse(&told.day), parse(today)) else {
        return Some(TalkNews { fresh: false, ..told });
    };
    if (now - day).num_days() > NEWS_KEPT_DAYS {
        return None;
    }
    Some(TalkNews { fresh: told.fresh && day == now, ..told })
}

/// The topic a News talk is kept under.
pub fn topic() -> Topic {
    Topic {
        id: NEWS_TOPIC_ID.into(),
        label: NEWS_TOPIC_LABEL.into(),
        kind: "real_life".into(),
        minutes: 4,
        meta: "NEWS TALK · ~4 MIN".into(),
        blurb: "Hear today's news and say what you think.".into(),
        opener: "Here is today's news.".into(),
    }
}

/// What Home names a story by: "Space news", or else "India news" or "World news".
pub fn category_name(news: &DayNews) -> String {
    let named = news.category.as_deref().and_then(|category| {
        let word = category.trim().to_lowercase();
        let plural = format!("{word}s");
        let single = word.strip_suffix('s').unwrap_or(&word).to_owned();
        NEWS_CATEGORIES
            .iter()
            .find(|(key, _)| [word.as_str(), single.as_str(), plural.as_str()].contains(key))
            .map(|(_, name)| (*name).to_owned())
    });
    named.unwrap_or_else(|| if news.place == "india" { "India news" } else { "World news" }.into())
}

/// The telling for a learner at `level`: A2's below it, C1's at the top, B1's
/// for a level it does not know.
pub fn level_for(level: &str) -> &'static str {
    match level {
        "A0" | "A1" | "A2" => "A2",
        "B2" => "B2",
        "C1" | "C2" => "C1",
        _ => "B1",
    }
}

/// Whether a learner at `level` may have a News talk: from A2, as on the phone.
pub fn opens_for(level: &str) -> bool {
    !matches!(level, "A0" | "A1")
}

// ------------------------------------------------------------ a day's story

/// `told` as the laptop will tell it to a learner at `level`: `None` when it
/// is not one Ella can tell, or a line of it this learner would hear is one
/// she must not say, by the laptop's own filter ([flagged]) or the proxy's
/// lists ([off_limits]). Only their own telling is read: a line of another
/// level's the filter mistakes keeps nobody else from the day's news. The
/// headline's help that will not do is left out, never the story.
pub fn checked(mut told: TalkNews, level: &str) -> Option<TalkNews> {
    let news = &mut told.news;
    let shaped = !news.headline.trim().is_empty()
        && NEWS_LEVELS.iter().all(|level| {
            news.tellings.get(*level).is_some_and(|telling| {
                !telling.story.trim().is_empty()
                    && telling.questions.len() == QUESTIONS
                    && telling
                        .questions
                        .iter()
                        .all(|question| !question.ask.trim().is_empty() && !question.example.trim().is_empty())
            })
        });
    if !shaped {
        return None;
    }
    news.tellings.retain(|level, _| NEWS_LEVELS.contains(&level.as_str()));
    let mut lines = vec![news.headline.as_str()];
    if let Some(telling) = news.tellings.get(level_for(level)) {
        lines.push(&telling.story);
        for question in &telling.questions {
            lines.push(&question.ask);
            lines.push(&question.example);
        }
    }
    if lines.iter().any(|line| flagged(line) || off_limits(line)) {
        return None;
    }
    let help_fits = news.headline_help.as_ref().is_some_and(|help| {
        let mut said = vec![help.simple.as_str()];
        for word in &help.words {
            said.push(&word.word);
            said.push(&word.meaning);
        }
        !help.simple.trim().is_empty()
            && !help.hindi.trim().is_empty()
            && help.words.len() <= 2
            && !said.iter().any(|line| flagged(line) || off_limits(line))
            && !flagged(&help.hindi)
    });
    if !help_fits {
        news.headline_help = None;
    }
    Some(told)
}

// ---------------------------------------------------------------- the talk

/// Where a News talk is, as it is kept on the talk (`sessions.news_talk`), in
/// the shape the phone keeps it (`mode_data`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NewsTalk {
    /// The day its story was made for; empty for a story of Ella's own.
    #[serde(default)]
    pub day: String,
    /// Whether the story is the day's news, made for the day the talk began.
    #[serde(default)]
    pub fresh: bool,
    pub headline: String,
    /// What Home called it: "Space news".
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub source: String,
    /// What Ella read, at the learner's level.
    pub story: String,
    pub questions: Vec<NewsQuestion>,
    /// Which question Ella asked last, from 0.
    pub question: usize,
    /// The answers in a row that did not answer it.
    #[serde(default)]
    pub stuck: u32,
    /// Ella has asked the last question and heard its answer.
    #[serde(default)]
    pub done: bool,
    /// Ella has explained the story more simply once in this talk.
    #[serde(default, skip_serializing_if = "is_false")]
    pub explained: bool,
    /// Help with the headline, from the day's story, when it has any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headline_help: Option<HeadlineHelp>,
}

fn is_false(value: &bool) -> bool {
    !value
}

/// What Ella made of an answer: she could tell what they meant, or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    Answered,
    Unclear,
}

/// A learner's answer, and what Ella made of it when the model judged it:
/// whether she could tell what they meant, and the word they asked the
/// meaning of instead of answering, when the model heard them ask one that
/// [word_asked_about] did not catch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewsAnswer {
    pub said: String,
    pub heard: Option<Heard>,
    pub word: Option<String>,
}

impl NewsAnswer {
    pub fn said(said: &str) -> Self {
        Self { said: said.into(), ..Self::default() }
    }
}

/// What a learner's answer does to the talk, and what Ella says because of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewsMove {
    /// They did not know: an example to follow; or Ella could not make out
    /// their answer (`unclear`): the question again.
    Again { question: NewsQuestion, unclear: bool },
    /// They did not follow the story: Ella explains it more simply, once in a
    /// talk, and asks the same question again.
    Explain { question: NewsQuestion },
    /// They asked what `word` means instead of answering: Ella explains it
    /// and asks the same question again, as often as they ask.
    Word { word: String, question: NewsQuestion },
    /// The next question; `missed` after a second answer that did not answer the last.
    Ask { question: NewsQuestion, missed: bool },
    /// The last question is answered: with this answer (`now`), or before it.
    End { missed: bool, now: bool },
}

/// A talk on `news`, told for a learner at `level`. `day` is the day it was
/// made for, and `fresh` whether that is today.
pub fn plan_news(news: &DayNews, level: &str, day: &str, fresh: bool) -> Option<NewsTalk> {
    let telling = news.tellings.get(level_for(level))?;
    Some(NewsTalk {
        day: day.into(),
        fresh,
        headline: news.headline.clone(),
        category: category_name(news),
        source: news.source.clone(),
        story: telling.story.clone(),
        questions: telling.questions.clone(),
        question: 0,
        stuck: 0,
        done: false,
        explained: false,
        headline_help: news.headline_help.clone(),
    })
}

impl NewsTalk {
    /// The question Ella asked last.
    pub fn asked(&self) -> &NewsQuestion {
        &self.questions[self.question]
    }

    /// The story as the window draws it.
    pub fn shown(&self) -> NewsShown {
        NewsShown {
            headline: self.headline.clone(),
            category: self.category.clone(),
            fresh: self.fresh,
            headline_help: self.headline_help.clone(),
        }
    }
}

/// Ella's first line: the story, then her first question.
pub fn opening_line(talk: &NewsTalk) -> String {
    format!("{} {}", talk.story, talk.questions[0].ask)
}

/// Moves the talk on by one answer to the question Ella asked last. An answer
/// once the talk is done changes nothing.
pub fn after_answer(talk: &NewsTalk, answer: &NewsAnswer) -> (NewsTalk, NewsMove) {
    if talk.done {
        return (talk.clone(), NewsMove::End { missed: false, now: false });
    }
    let said = answer.said.as_str();
    let word = word_asked_about(said, talk).or_else(|| answer.word.as_deref().and_then(|word| model_word(said, word)));
    if let Some(word) = word {
        return (talk.clone(), NewsMove::Word { word, question: talk.asked().clone() });
    }
    let explain = asked_to_explain(said);
    if explain && !talk.explained {
        return (
            NewsTalk { explained: true, ..talk.clone() },
            NewsMove::Explain { question: talk.asked().clone() },
        );
    }
    // Explained once already: as for a learner who does not know.
    let stuck = stuck_on(said) || explain;
    let unclear = answer.heard == Some(Heard::Unclear) && !stuck;
    let missed = stuck || unclear;
    if missed && talk.stuck == 0 {
        return (
            NewsTalk { stuck: 1, ..talk.clone() },
            NewsMove::Again { question: talk.asked().clone(), unclear },
        );
    }
    if talk.question + 1 < talk.questions.len() {
        let next = NewsTalk { question: talk.question + 1, stuck: 0, ..talk.clone() };
        let question = next.asked().clone();
        return (next, NewsMove::Ask { question, missed });
    }
    (NewsTalk { stuck: 0, done: true, ..talk.clone() }, NewsMove::End { missed, now: true })
}

/// Ella's line after `reaction`, her few words on the learner's answer: an
/// example to follow or the question again, the next question, or the end of
/// the talk. For `Explain`, `reaction` is her simpler telling of the story
/// (or [simply_put] without the model); for `Word`, what the word means (or
/// [word_put] without the model).
pub fn move_line(step: &NewsMove, reaction: &str) -> String {
    let words = match step {
        NewsMove::Ask { missed: true, .. } | NewsMove::End { missed: true, .. } => MOVE_ON,
        _ => reaction,
    };
    match step {
        NewsMove::Word { question, .. } | NewsMove::Ask { question, .. } => sentences(&[words, &question.ask]),
        NewsMove::Explain { question } => sentences(&["Let me say it more simply.", words, &question.ask]),
        NewsMove::Again { question, unclear: true } => format!("Sorry, I didn't catch that. {}", question.ask),
        NewsMove::Again { question, unclear: false } => format!("For example: {} Now you try!", question.example),
        NewsMove::End { now, .. } => sentences(&[
            // Her scripted "Thank you!" would only say her thanks twice.
            if *now && words == SCRIPTED_REACTION { "" } else { words },
            if *now { THANKS } else { "" },
            LAST_WORDS,
        ]),
    }
}

/// The story put simply without the model: today's headline, which says what
/// happened. A story from another day, or one of Ella's own, is not today's
/// news, which a headline in the present would make it sound: its first
/// sentence is told instead.
pub fn simply_put(talk: &NewsTalk) -> String {
    if !talk.fresh {
        let first = first_sentence(&talk.story);
        if !first.is_empty() {
            return if first.ends_with(['.', '!']) { first.to_owned() } else { format!("{first}.") };
        }
    }
    let headline = talk.headline.trim_end_matches(|c: char| c.is_whitespace() || ".!:;,".contains(c));
    if headline.ends_with('?') {
        headline.to_owned()
    } else {
        format!("{headline}.")
    }
}

/// The first sentence of `text`, with its stops: one ends at a stop
/// followed by a space or the end, so "2.5 km" stays whole.
fn first_sentence(text: &str) -> &str {
    whole_sentences(text).next().unwrap_or("")
}

/// The sentences of `text`, each with its stops, cut as [first_sentence] cuts
/// them: at a stop before a space or the end, so "2.5 km" stays whole.
pub fn whole_sentences(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text.trim();
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let mut stops = rest.char_indices().peekable();
        let mut end = rest.len();
        while let Some((at, character)) = stops.next() {
            if matches!(character, '.' | '!' | '?' | '।') {
                let next = stops.peek().map(|(_, next)| *next);
                if next.is_none_or(char::is_whitespace) {
                    end = at + character.len_utf8();
                    break;
                }
            }
        }
        let (sentence, after) = rest.split_at(end);
        rest = after.trim_start();
        Some(sentence)
    })
}

/// Whether the laptop's filter ([safety::flagged]) will not have `text`,
/// read a sentence at a time: read whole, it hears a word across the stop
/// between two ("the airport. It is fast").
pub fn flagged(text: &str) -> bool {
    whole_sentences(text).any(safety::flagged)
}

/// What `word` means without the model: the headline's own help, when it
/// explains that word, or that Ella cannot explain it now.
pub fn word_put(talk: &NewsTalk, word: &str) -> String {
    let asked = comparable(word);
    let known = talk
        .headline_help
        .as_ref()
        .and_then(|help| help.words.iter().find(|known| comparable(&known.word) == asked));
    match known {
        None => CANT_EXPLAIN_WORD.into(),
        Some(known) => {
            let mut characters = known.word.chars();
            let named = characters
                .next()
                .map(|first| first.to_uppercase().chain(characters).collect::<String>())
                .unwrap_or_default();
            format!("{named} means {}.", known.meaning.trim_end_matches('.'))
        }
    }
}

/// A kept talk's state, or `None` if what is kept is not one.
pub fn read_news_talk(kept: &str) -> Option<NewsTalk> {
    let mut talk: NewsTalk = serde_json::from_str(kept).ok()?;
    talk.questions.retain(|question| !question.ask.is_empty());
    (!talk.questions.is_empty() && talk.question < talk.questions.len()).then_some(talk)
}

/// A talk's state as it is kept.
pub fn keep(talk: &NewsTalk) -> String {
    serde_json::to_string(talk).expect("a news talk is plain data")
}

/// `parts` that say anything, one after the other.
fn sentences(parts: &[&str]) -> String {
    parts
        .iter()
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

// ------------------------------------------------------ help with the story

/// How a learner says they did not follow the story, or asks Ella to explain
/// it or say it again, in English or in Hindi in English letters. Each is the
/// whole of what they say, with [HELP_WORDS] around it.
const HELP: &[&str] = &[
    // Not "I don't understand why they spend so much", which is their view.
    concat!(
        "(?:(?:i|im|i am) )?(?:still |really )?(?:dont|do not|didnt|did not|cant|cannot|can not|",
        "couldnt|could not|not able to|unable to) (?:really |fully |quite )?(?:understand|",
        "understood|follow|followed|get|got|catch|caught)(?: (?:it|this|that|you|anything|",
        "properly|clearly|well|at all|much|(?:this|that|the) (?:story|news|topic|question|one)|",
        "your (?:question|words)|what (?:you|she) (?:said|say|meant|mean|asked|are saying|is saying)|",
        "what (?:it|this|that) means))*"
    ),
    "(?:(?:i|im|i am) )?(?:still )?not (?:understanding|understood|following|getting it)",
    concat!(
        "(?:(?:can|could|will|would) you |you )?(?:please |pls |plz )?(?:explain|repeat)(?: (?:it|",
        "this|that|again|once more|me|to me|more simply|simply|slowly|in hindi|(?:this|the) ",
        "(?:story|news|topic|question)))*"
    ),
    concat!(
        "(?:(?:can|could|will|would) you |you )?(?:please |pls |plz )?(?:say|tell|read) (?:it |",
        "that |this |the story |the question )?(?:again|once more|slowly)(?: (?:again|slowly))*"
    ),
    "what (?:does|did) (?:it|that|this|the story|this story) mean",
    concat!(
        "what (?:is|was) (?:the |its )?meaning(?: of (?:it|this|that|(?:this|that|the) ",
        "(?:story|news|topic|question|word)))?"
    ),
    concat!(
        "(?:mujhe |muje |mujhko )?(?:kuch |kuchh )?(?:samajh|samjh|samaj|samj)(?: (?:mein|me|mai|main))?",
        " (?:nahi|nahin|nai|nhi|na) (?:aaya|aya|aa raha|aa rha|aa rahi|aa rhi|aayi|ayi)(?: (?:hai|he))?"
    ),
    "(?:mujhe |muje |mujhko )?(?:nahi|nahin|nhi) (?:samajh|samjh|samaj|samjha|samjhi)(?: (?:aaya|aya|paya|payi))?",
    "(?:phir se |fir se |dobara )?(?:samjhao|samjhaiye|samjha do|samjha dijiye)",
];

/// Words that may come with a request for help without making it an answer.
const HELP_WORDS: &str =
    "sorry|please|pls|plz|sir|maam|madam|mam|ella|ji|um|umm|uh|hmm|hm|ok|okay|oh|but|so|actually|again|still|yaar|no|nope";

struct HelpRules {
    only_help: Regex,
    only_help_words: Regex,
    follows_as_habit: Regex,
    sentence: Regex,
    wh_start: Regex,
    word_questions: Vec<(Regex, bool)>,
}

fn rules() -> &'static HelpRules {
    static RULES: OnceLock<HelpRules> = OnceLock::new();
    RULES.get_or_init(|| {
        let help = HELP.join("|");
        HelpRules {
            only_help: Regex::new(&format!("^(?:(?:{HELP_WORDS}|{help})(?: |$))+$")).expect("HELP is a regex"),
            only_help_words: Regex::new(&format!("^(?:(?:{HELP_WORDS})(?: |$))+$")).expect("HELP_WORDS is a regex"),
            follows_as_habit: Regex::new(r"\b(?:dont|do not)(?: really| usually| often)? follow (?:(?:the )?news\b|(?:\w+ ){0,2}much\b)")
                .expect("a regex"),
            sentence: Regex::new(r"[^.!?।]+[.!?।]*").expect("a regex"),
            wh_start: Regex::new(r"^(?:but |so |and )?(?:why|what|how|who|whom|whose|where|when|which)\b").expect("a regex"),
            word_questions: word_questions(),
        }
    })
}

/// Whether `words`, made [comparable], ask for help and say nothing else.
fn help_alone(words: &str) -> bool {
    let rules = rules();
    // Long enough to be an answer.
    if words.is_empty() || words.len() > 120 || rules.follows_as_habit.is_match(words) {
        return false;
    }
    rules.only_help.is_match(words) && !rules.only_help_words.is_match(words)
}

/// The sentences of `said`, each with its stops, as the phone cuts them for help.
fn help_sentences(said: &str) -> Vec<&str> {
    rules().sentence.find_iter(said).map(|found| found.as_str()).collect()
}

/// The word the model heard asked about, when [word_asked_about] caught
/// none: only one that `said` names, in a turn that says nothing else. Every
/// sentence but a "sorry" or an "I don't understand" has to hold it, so an
/// answer given beside the question ("What does metro mean? I think it is a
/// train.") is an answer, as the phrases have it.
fn model_word(said: &str, word: &str) -> Option<String> {
    let word = word_from(word)?;
    let rules = rules();
    let mut named = false;
    for sentence in help_sentences(said) {
        let words = comparable(sentence);
        if words.is_empty() || rules.only_help_words.is_match(&words) || help_alone(&words) {
            continue;
        }
        if !has_word(&words, &word) {
            return None;
        }
        named = true;
    }
    named.then_some(word)
}

/// Whether `said` says they did not follow the story, or asks Ella to explain
/// it: all of it, or its first sentence, so long as nothing after it asks a
/// question of its own.
pub fn asked_to_explain(said: &str) -> bool {
    if help_alone(&comparable(said)) {
        return true;
    }
    let sentences = help_sentences(said);
    let first = sentences.first().copied().unwrap_or("");
    help_alone(&comparable(first)) && !sentences.iter().skip(1).any(|sentence| asks_own_question(sentence))
}

/// A sentence that asks a question of its own, not one more way of asking for help.
fn asks_own_question(sentence: &str) -> bool {
    let words = comparable(sentence);
    if words.is_empty() || help_alone(&words) {
        return false;
    }
    sentence.trim().ends_with('?') || rules().wh_start.is_match(&words)
}

/// Whether `said` asks for help in its first sentence and goes on to say
/// more: what follows may be something Ella must not pass over, so the model
/// still listens for a concern.
pub fn said_more_than_help(said: &str) -> bool {
    asked_to_explain(said) && !help_alone(&comparable(said))
}

// ---------------------------------------------------- a word asked about

/// How a learner asks what a word means, with the word as said in the one
/// group each has; `true` for the loose ones, which hold only for a word of
/// the talk's own.
fn word_questions() -> Vec<(Regex, bool)> {
    let lead = format!(
        "^(?:(?:{HELP_WORDS}) )*(?:(?:(?:i |im |i am )?(?:still |really )?(?:dont|do not|didnt|did not|cant|cannot|\
         can not|couldnt|could not) (?:know|understand|understood|follow|get|got)(?: (?:it|this|\
         that))?|(?:mujhe |muje )?(?:samajh|samjh|samaj|samj)(?: (?:mein|me))? (?:nahi|nahin|nhi) \
         (?:aaya|aya)) )?(?:(?:{HELP_WORDS}) )*\
         (?:(?:(?:can|could|will|would) you |you )?(?:please |pls |plz )?(?:tell|say)(?: (?:me|us))? )?"
    );
    let tail = format!("(?: (?:{HELP_WORDS}|batao|bataiye|bata do|bata dijiye|samjhao|samjhaiye))*$");
    let w = "(?:the word |this word |that word |word )?(.+?)";
    let is = "(?: (?:hai|he|h|hain|hota|hoti|hote|hoga|is))*";
    let strict = [
        format!("(?:what|whats|wat|wht)(?: is| s| was)?(?: the| a)? (?:meaning|meanings|mean|matlab|definition) (?:of )?{w}"),
        format!("what (?:do|does|did) (?:you|we|they|she|it) mean by {w}"),
        format!("what is meant by {w}"),
        format!("(?:the )?(?:meaning|matlab|definition) of {w}"),
        format!("what(?: (?:does|do|did|is|s))? {w} (?:means?|meaning|meant)"),
        "(?:i |im |i am )?(?:still |really )?(?:dont|do not|didnt|did not|cant|cannot|can not|\
         couldnt|could not|not able to) (?:know|understand|understood|get|got|catch|caught) \
         (?:the |this |that )?(?:meaning of (?:the |this |that )?(?:word )?|word )(.+?)"
            .to_owned(),
        format!(
            "(?:i |im |i am )?(?:still |really )?(?:dont|do not|didnt|did not|cant|cannot|can not|\
             couldnt|could not) (?:know|understand|get) (?:what|wat) {w} (?:means?|meant|is)"
        ),
        format!(
            "(.+?)(?: (?:ka|ki|ke|ko))? (?:matlab|matalab|matlb|mtlb|arth|arath|artha|meaning|means?)\
             (?: (?:kya|kiya|kia|kyaa|what))?{is}"
        ),
        format!("(.+?) (?:kya|kiya|kia) (?:hota|hoti|hote){is}"),
        format!("what is {w} in hindi"),
        format!(
            "(.+?)(?: (?:ko|ka|ki|ke))? (?:hindi|in hindi)(?: (?:mein|me|mai|main))?(?: (?:kya|kiya))?\
             (?: (?:kehte|kahte|bolte|bole|kahenge|bolenge|kaha|bola|jata|jaata))*{is}"
        ),
    ];
    let loose = [
        format!("(?:what is|whats|what s|what are|wat is) (?:a |an |the )?{w}"),
        "(.+?) (?:kya|kiya|kia) (?:hai|he|h|hain)".to_owned(),
        format!(
            "(?:(?:can|could|will|would) you |you )?(?:please |pls |plz )?(?:explain|samjhao|batao)\
             (?: (?:me|to me))? {w}"
        ),
    ];
    let build = |core: &String| Regex::new(&format!("{lead}{core}{tail}")).expect("a word question is a regex");
    strict
        .iter()
        .map(|core| (build(core), false))
        .chain(loose.iter().map(|core| (build(core), true)))
        .collect()
}

/// What may come before the word they asked about and is not part of it.
const BEFORE_WORD: &[&str] = &["a", "an", "the", "this", "that", "word", "ye", "yeh", "is", "us"];

/// What may come after it and is not part of it.
const AFTER_WORD: &[&str] = &["word", "shabd", "wala", "wali", "wale", "please"];

/// Words that name no word of the story.
const NO_WORD: &[&str] = &[
    "it", "its", "this", "that", "these", "those", "story", "news", "topic", "question", "word", "words", "line",
    "sentence", "meaning", "one", "everything", "anything", "all", "thing", "things", "you", "your", "me", "my", "he",
    "she", "they", "them", "we", "what", "again", "here", "there", "so", "said", "say", "name", "ye", "yeh", "ya", "wo",
    "woh", "vo", "is", "us", "iska", "iski", "iske", "uska", "uski", "uske", "isko", "usko", "sab", "kuch", "kuchh",
];

/// The word or short phrase in `raw` as a learner said it, or `None` when it
/// names none or is too long to be one.
fn asked_word(raw: &str) -> Option<String> {
    let mut words: Vec<&str> = raw.split(' ').filter(|word| !word.is_empty()).collect();
    while words.first().is_some_and(|word| BEFORE_WORD.contains(word)) {
        words.remove(0);
    }
    while words.last().is_some_and(|word| AFTER_WORD.contains(word)) {
        words.pop();
    }
    if words.is_empty() || words.len() > HELP_WORD_MAX_WORDS || words.iter().all(|word| NO_WORD.contains(word)) {
        return None;
    }
    Some(words.join(" "))
}

/// Everything the learner has seen or heard in a talk: what loose questions may ask about.
fn talk_text(talk: &NewsTalk) -> String {
    let mut text = vec![talk.headline.as_str(), talk.story.as_str()];
    for question in &talk.questions {
        text.push(&question.ask);
        text.push(&question.example);
    }
    text.join(" ")
}

/// The word a sentence, made [comparable], asks the meaning of.
fn word_in(words: &str, talk: &NewsTalk) -> Option<String> {
    if words.len() > 120 {
        return None;
    }
    for (pattern, loose) in &rules().word_questions {
        let word = pattern
            .captures(words)
            .and_then(|found| found.get(1))
            .and_then(|found| asked_word(found.as_str()));
        if let Some(word) = word {
            if !loose || has_word(&comparable(&talk_text(talk)), &word) {
                return Some(word);
            }
        }
    }
    None
}

/// The word or short phrase `said` asks the meaning of, made [comparable]:
/// "What is the meaning of inaugurated?", "Metro ka matlab kya hai?". `None`
/// unless that is all they said, give or take a "sorry" or an "I don't
/// understand" sentence.
pub fn word_asked_about(said: &str, talk: &NewsTalk) -> Option<String> {
    let rules = rules();
    let mut asked = None;
    for sentence in help_sentences(said) {
        let words = comparable(sentence);
        if words.is_empty() || rules.only_help_words.is_match(&words) || help_alone(&words) {
            continue;
        }
        let word = word_in(&words, talk)?;
        asked.get_or_insert(word);
    }
    asked
}

/// The word a learner asked about out of what the model wrote: one to three
/// words that name one.
pub fn word_from(value: &str) -> Option<String> {
    asked_word(&comparable(value))
}

/// Whether `text` has `word` (or a phrase) in it as a whole word, case aside.
pub fn has_word(text: &str, word: &str) -> bool {
    let escaped = word.split_whitespace().map(regex::escape).collect::<Vec<_>>().join(r"\s+");
    if escaped.is_empty() {
        return false;
    }
    Regex::new(&format!(r"(?i)(?:^|[^\p{{L}}\p{{M}}\p{{N}}]){escaped}(?:$|[^\p{{L}}\p{{M}}\p{{N}}])"))
        .is_ok_and(|pattern| pattern.is_match(text))
}

// ------------------------------------------------------------ off limits

/// What Ella may never say, nor any story be about: deaths and harm, war,
/// crime, politics and religion. The proxy's `SAID_OFF_LIMITS`, as it is.
const SAID_OFF_LIMITS: &[&str] = &[
    r"kill(s|ed|ing)?",
    r"dead",
    r"deaths?",
    r"die(s|d)?",
    r"dying",
    r"murder\w*",
    r"wars?",
    r"attack(s|ed|ing)?",
    r"bomb\w*",
    r"terror\w*",
    r"shoot(s|ing|ings)?",
    r"guns?",
    r"weapons?",
    r"missiles?",
    r"army",
    r"military",
    r"troops",
    r"soldiers?",
    r"rape\w*",
    r"suicide",
    r"injur\w*",
    r"wounded",
    r"victims?",
    r"crash(es|ed)?",
    r"collapsed?",
    r"earthquakes?",
    r"floods?",
    r"cyclones?",
    r"hurricanes?",
    r"tsunamis?",
    r"elect(ion|ions|ed|oral)",
    r"votes?",
    r"voting",
    r"politic\w*",
    r"ministers?",
    r"parliament",
    r"protest\w*",
    r"arrest\w*",
    r"police",
    r"prison",
    r"jail\w*",
    r"supreme court",
    r"high court",
    r"religio\w*",
    r"temples?",
    r"mosques?",
    r"churche?s?",
    r"gods?",
    r"pope",
    r"caste",
    r"riots?",
    r"hostages?",
    r"drugs?",
    r"alcohol",
    r"betting",
    r"gambl\w*",
    r"sex\w*",
    r"abuse\w*",
];

/// What no story may be about besides [SAID_OFF_LIMITS]: the proxy's
/// `STORY_OFF_LIMITS`, generated from it; its three lookarounds, which Rust's
/// regex has not, are [unless_context]'s.
const STORY_OFF_LIMITS: &[&str] = &[
    // Disasters, accidents and harm.
    r"disasters?",
    r"accidents?",
    r"landslides?",
    r"stampedes?",
    r"fires? (breaks?|broke) out",
    r"(house|factory|forest|building|shop|godown|bus|train) fires?",
    r"(catch(es)?|caught) fire",
    r"blaze",
    r"explosions?",
    r"blasts?",
    r"drown\w*",
    r"(people|persons|workers|miners|labourers|villagers|passengers|families|children) (are |were )?trapped",
    r"(missing (people|persons?|villagers|children|child|boys?|girls?|men|man|women|woman|students?|fishermen|climbers?|trekkers?))",
    r"(go(es)?|gone|went) missing",
    r"rescue (teams?|operations?|ops|workers|efforts?|missions?)",
    r"hurt",
    r"trag(ic|edy|edies)",
    r"mourn\w*",
    r"funerals?",
    // Illness.
    r"ill",
    r"illness(es)?",
    r"diseases?",
    r"virus(es)?",
    r"outbreaks?",
    r"infect(ed|ing|ion|ions|s)?",
    r"epidemics?",
    r"pandemics?",
    r"hospitali[sz](ed|ation)",
    r"(admitted to|in) hospital",
    r"cancer",
    r"covid\w*",
    r"nipah",
    r"mpox",
    r"dengue",
    r"malaria",
    r"concussions?",
    // Crime, cheating and the courts.
    r"crimes?",
    r"criminals?",
    r"scams?",
    r"fraud\w*",
    r"theft",
    r"thie(f|ves)",
    r"robb\w*",
    r"smuggl\w*",
    r"match[- ]fixing",
    r"doping",
    r"hc",
    r"verdicts?",
    r"lawsuits?",
    r"sued",
    r"quash\w*",
    // Politics and government.
    r"govt",
    r"(state|central|union|federal|national|interim|coalition) governments?",
    r"government (decisions?|orders?|polic(y|ies)|moves?|bills?|formation|schemes?)",
    r"bjp",
    r"congress",
    r"ncp",
    r"tmc",
    r"dmk",
    r"aiadmk",
    r"shiv[-\s]*sena",
    r"lok[-\s]*sabha",
    r"rajya[-\s]*sabha",
    r"mlas?",
    r"president(s|ial)?",
    r"modi",
    r"trump",
    r"tariffs?",
    r"sanctions?",
    r"polls",
    r"(exit|opinion) polls?",
    r"poll (body|panel|results?|dates?|campaign)",
    // Lost jobs and money.
    r"layoffs?",
    r"laid off",
    r"lay off",
    r"recession",
];

fn limits(list: &[&str]) -> Regex {
    Regex::new(&format!(r"(?i)\b({})\b", list.join("|"))).expect("off-limits words are a regex")
}

fn said_limits() -> &'static Regex {
    static SAID: OnceLock<Regex> = OnceLock::new();
    SAID.get_or_init(|| limits(SAID_OFF_LIMITS))
}

fn story_limits() -> &'static Regex {
    static STORY: OnceLock<Regex> = OnceLock::new();
    STORY.get_or_init(|| limits(STORY_OFF_LIMITS))
}

/// Whether a match the proxy's lookarounds would pass over: "ill-fated",
/// "science congress", "student president".
fn unless_context(text: &str, start: usize, found: &str) -> bool {
    let lower = found.to_lowercase();
    let before = text[..start].to_lowercase();
    if lower == "ill" {
        return text[start + found.len()..].starts_with('-');
    }
    if lower == "congress" {
        return before.ends_with("science ");
    }
    if lower.starts_with("president") {
        return ["council ", "club ", "class ", "student ", "school "]
            .iter()
            .any(|word| before.ends_with(word));
    }
    false
}

/// The first word or phrase in `text` that is off limits, for the log.
pub fn off_limits_word(text: &str) -> Option<String> {
    if let Some(found) = said_limits().find(text) {
        return Some(found.as_str().to_owned());
    }
    story_limits()
        .find_iter(text)
        .find(|found| !unless_context(text, found.start(), found.as_str()))
        .map(|found| found.as_str().to_owned())
}

/// Whether a story, or Ella's simpler telling of it, touches anything off limits.
pub fn off_limits(text: &str) -> bool {
    off_limits_word(text).is_some()
}

/// Whether Ella's own reaction says anything she may not ([SAID_OFF_LIMITS]).
pub fn off_limits_said(text: &str) -> bool {
    said_limits().is_match(text)
}

#[cfg(test)]
mod tests;
