//! A learner's words: the English words they have said aloud in their talks,
//! for Profile's "My words" card and the recap's "New words" tile. Ella
//! Mobile's `vocab.ts`, rule for rule, but for what the laptop leaves out
//! (below).
//!
//! - Only spoken answers count; typed ones never do, as with levels.
//! - A word counts only when it is in the English word list
//!   (`shared/english_words.txt`, Mobile's own), which leaves out names,
//!   Hindi, abbreviations and most mishearings; it is not a little word
//!   ([`LITTLE_WORDS`]), a swear word, or the learner's own name; and Ella did
//!   not say it in her line just before (an echo). Word of the day's word is
//!   the exception in its own talk: saying it there is the point.
//! - Forms of a word count as one ("go", "going", "went"). Learners see the
//!   form they said most.
//! - A word is almost theirs once said in a talk, and theirs once said in two
//!   talks on two topics, the bar a skill needs. Word of the day talks all
//!   share one topic ([`WORD_TOPIC`]), so two of them make one topic, not two.
//! - Placement talks count too: what was said there is the learner's English.
//!
//! Nothing is kept: every view is worked out from the talks, so past talks
//! count from the day this ships, and a word's state never goes stale.
//!
//! My words' own page has the words said most, up to [`CLOUD_WORDS`] with the
//! talks each came up in, and the "How you speak" card ([`voice_of`], Mobile's
//! `voiceOf`). Where the laptop differs from Mobile: the part of the day is
//! the laptop's own clock, as the streak's days are, not India time; and swear
//! words are the ones `safety` already refuses (rustrict), rather than
//! Mobile's own list.

use std::{
    collections::{HashMap, HashSet},
    sync::{Mutex, OnceLock},
};

use finl_unicode::categories::{CharacterCategories, MinorCategory};
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use crate::infrastructure::safety;

/// Talks done before a learner first sees their words.
pub const FIRST_LOOK_TALKS: u32 = 3;

/// Talks a word must be said in, on as many topics, to be theirs.
pub const YOURS_TALKS: usize = 2;

/// Words a recap names, of each kind. A first use may be a mishearing, so few.
pub const RECAP_YOURS: usize = 4;
pub const RECAP_ALMOST: usize = 3;

/// The words said most that My words lists, the most said first. Profile's
/// card shows the first three.
pub const CLOUD_WORDS: usize = 40;

/// The shortest word that counts: shorter ones are little words or letters.
const SHORTEST: usize = 3;

/// The topic every Word of the day talk counts under, so that two of them
/// make one topic, not two.
pub const WORD_TOPIC: &str = "word-of-the-day";

/// Ella Mobile's word list: one line per word, its ESDB size, the word, then
/// its forms. Lines starting `#` are its notice.
const ENGLISH_WORDS: &str = include_str!("../../shared/english_words.txt");

/// Words too common or too empty to be worth showing, by the word they are
/// forms of: verbs every sentence needs, words that only point or join, and
/// the fillers of talk. The word list leaves out pronouns, prepositions,
/// conjunctions, determiners and numbers, but many of those are listed again
/// as a noun or an adverb ("the", "you", "one"), so they are named here too.
/// So are Hindi words spelled like English ones, which a learner mixing Hindi
/// in says often ("main", "hoon", "log"). Copied from Mobile's `LITTLE_WORDS`.
pub const LITTLE_WORDS: &[&str] = &[
  // Pointing, joining and counting words the list also has as nouns or adverbs.
  "above",
  "across",
  "after",
  "against",
  "along",
  "although",
  "among",
  "and",
  "because",
  "before",
  "behind",
  "below",
  "beside",
  "besides",
  "between",
  "but",
  "during",
  "eight",
  "eighty",
  "either",
  "eleven",
  "fifty",
  "first",
  "five",
  "forty",
  "four",
  "from",
  "her",
  "his",
  "how",
  "however",
  "hundred",
  "inside",
  "into",
  "its",
  "mine",
  "million",
  "near",
  "neither",
  "nine",
  "ninety",
  "none",
  "one",
  "onto",
  "our",
  "ours",
  "outside",
  "past",
  "plus",
  "second",
  "seven",
  "she",
  "since",
  "six",
  "sixty",
  "ten",
  "that",
  "the",
  "their",
  "theirs",
  "them",
  "these",
  "they",
  "third",
  "thirty",
  "this",
  "those",
  "though",
  "thousand",
  "three",
  "through",
  "till",
  "toward",
  "towards",
  "twelve",
  "twenty",
  "two",
  "under",
  "unless",
  "until",
  "upon",
  "what",
  "whatever",
  "when",
  "where",
  "whether",
  "which",
  "while",
  "who",
  "whom",
  "whose",
  "why",
  "with",
  "within",
  "without",
  "you",
  "your",
  "yours",
  // Hindi words spelled like English ones.
  "din",
  "hoon",
  "hum",
  "jab",
  "log",
  "main",
  "mat",
  "par",
  "tab",
  // Verbs every sentence leans on.
  "ask",
  "be",
  "become",
  "call",
  "can",
  "come",
  "could",
  "do",
  "feel",
  "find",
  "get",
  "give",
  "go",
  "have",
  "keep",
  "know",
  "let",
  "like",
  "look",
  "make",
  "may",
  "mean",
  "might",
  "must",
  "need",
  "ought",
  "put",
  "say",
  "see",
  "seem",
  "shall",
  "should",
  "take",
  "tell",
  "thank",
  "think",
  "try",
  "use",
  "want",
  "will",
  "would",
  // Words that point, count or join.
  "about",
  "again",
  "ago",
  "all",
  "almost",
  "already",
  "also",
  "always",
  "another",
  "any",
  "around",
  "away",
  "back",
  "both",
  "each",
  "else",
  "enough",
  "even",
  "ever",
  "every",
  "few",
  "here",
  "just",
  "last",
  "least",
  "less",
  "lot",
  "lots",
  "many",
  "more",
  "most",
  "much",
  "never",
  "next",
  "not",
  "now",
  "off",
  "often",
  "once",
  "only",
  "other",
  "out",
  "over",
  "own",
  "quite",
  "rather",
  "same",
  "several",
  "some",
  "sometimes",
  "soon",
  "still",
  "such",
  "than",
  "then",
  "there",
  "today",
  "tomorrow",
  "tonight",
  "too",
  "very",
  "way",
  "well",
  "yesterday",
  "yet",
  // Words with almost nothing in them.
  "anybody",
  "anyone",
  "anything",
  "bit",
  "day",
  "everybody",
  "everyone",
  "everything",
  "kind",
  "man",
  "name",
  "nobody",
  "nothing",
  "part",
  "people",
  "person",
  "somebody",
  "someone",
  "something",
  "sort",
  "stuff",
  "thing",
  "time",
  "type",
  "year",
  // Fillers, greetings and the words of talking itself.
  "actually",
  "basically",
  "bad",
  "big",
  "bye",
  "exactly",
  "fine",
  "good",
  "great",
  "hello",
  "literally",
  "madam",
  "maybe",
  "nice",
  "okay",
  "perhaps",
  "please",
  "probably",
  "really",
  "right",
  "sir",
  "small",
  "sorry",
  "sure",
  "true",
  "yeah",
  "yes",
];

/// A word of the list: the word it is a form of, which counts it, and its
/// ESDB size (larger is rarer).
#[derive(Debug, Clone, Copy)]
struct Known {
    word: &'static str,
    size: u8,
}

/// The word list as a lookup by form, built the first time a word is looked up.
fn known_words() -> &'static HashMap<&'static str, Known> {
    static KNOWN: OnceLock<HashMap<&'static str, Known>> = OnceLock::new();
    KNOWN.get_or_init(|| {
        let mut known = HashMap::new();
        for line in ENGLISH_WORDS.lines().filter(|line| !line.starts_with('#')) {
            let mut parts = line.split(' ');
            let (Some(size), Some(word)) = (parts.next(), parts.next()) else {
                continue;
            };
            let entry = Known { word, size: size.parse().unwrap_or(50) };
            known.insert(word, entry);
            for form in parts {
                known.insert(form, entry);
            }
        }
        known
    })
}

/// Whether a word of the list is one `safety` refuses, asked of rustrict once
/// for each word and remembered: every view counts every answer ever given,
/// and rustrict is far slower than a lookup.
fn swear(word: &'static str) -> bool {
    static SEEN: OnceLock<Mutex<HashMap<&'static str, bool>>> = OnceLock::new();
    let seen = SEEN.get_or_init(Default::default);
    if let Some(&known) = seen.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(word) {
        return known;
    }
    let flagged = safety::flagged(word);
    seen.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(word, flagged);
    flagged
}

fn little_words() -> &'static HashSet<&'static str> {
    static LITTLE: OnceLock<HashSet<&'static str>> = OnceLock::new();
    LITTLE.get_or_init(|| LITTLE_WORDS.iter().copied().collect())
}

/// The word the English word list files `form` under ("tigers" is "tiger"),
/// or `None` when the list does not have it: Ella Mobile's `listedWord`.
pub fn listed_word(form: &str) -> Option<&'static str> {
    known_words().get(form).map(|entry| entry.word)
}

/// Whether `form`, one lower-case word, is a swear word or a form of one, as
/// `safety` refuses them: Ella Mobile's `isSwear`.
pub fn is_swear(form: &str) -> bool {
    match known_words().get_key_value(form) {
        Some((&known, entry)) => swear(known) || swear(entry.word),
        None => safety::flagged(form),
    }
}

/// Whether `word` is one of [`LITTLE_WORDS`].
pub fn is_little(word: &str) -> bool {
    little_words().contains(word)
}

/// One word said: the word it counts as, the form said, and how rare it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub word: &'static str,
    pub form: String,
    pub size: u8,
}

/// The lowercase words of `text`: letters with any apostrophes inside
/// ("don't"), curly apostrophes read as straight ones, and accents dropped
/// ("café" is "cafe", as the word list has it).
fn tokens(text: &str) -> Vec<String> {
    let text: String = text.nfd().filter(|c| c.get_minor_category() != MinorCategory::Mn).collect();
    let text = text.to_lowercase().replace(['\u{2019}', '\u{2018}'], "'");
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        // A letter, or an apostrophe between letters ("don't").
        let inside = c == '\'' && !current.is_empty() && chars.peek().is_some_and(char::is_ascii_lowercase);
        if c.is_ascii_lowercase() || inside {
            current.push(c);
        } else if !current.is_empty() {
            tokens.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

/// The words worth counting in `text`, in order. `name` is the learner's own
/// first name, which never counts even when it is a word ("Sunny").
pub fn words_in(text: &str, name: &str) -> Vec<Said> {
    let own = name.to_lowercase();
    let mut said = Vec::new();
    for raw in tokens(text) {
        // A possessive counts as its word; other contractions are little words.
        let token = raw.strip_suffix("'s").unwrap_or(&raw);
        if token.contains('\'') || token.len() < SHORTEST || token == own {
            continue;
        }
        let Some((&form, entry)) = known_words().get_key_value(token) else {
            continue;
        };
        if little_words().contains(entry.word) || entry.word == own {
            continue;
        }
        if swear(form) || swear(entry.word) {
            continue;
        }
        said.push(Said { word: entry.word, form: form.to_owned(), size: entry.size });
    }
    said
}

/// The word a form counts as, or `None` when it would not count.
pub fn word_of(form: &str) -> Option<&'static str> {
    words_in(form, "").first().map(|said| said.word)
}

/// One spoken answer, with what counting its words needs. Answers come
/// oldest first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpokenTurn {
    pub session: String,
    /// The talk's topic; [`WORD_TOPIC`] for every Word of the day talk.
    pub topic: String,
    /// What the learner said.
    pub text: String,
    /// The hour it was said in, 0 to 23 on the laptop's clock; `None` when its
    /// time could not be read.
    pub hour: Option<u8>,
    /// How long the mic listened for it, in milliseconds.
    pub ms: Option<u64>,
    /// Ella's line just before it, if any.
    pub before: Option<String>,
    /// The word of a Word of the day talk, which is not an echo in its own talk.
    pub target: Option<String>,
}

/// Where one of a learner's words stands.
#[derive(Debug, Clone)]
pub struct WordState {
    pub word: &'static str,
    /// How rare it is: larger is rarer.
    pub size: u8,
    /// Each form they said, and how often, in the order first said.
    pub forms: Vec<(String, u32)>,
    pub talks: HashSet<String>,
    pub topics: HashSet<String>,
    /// The answer they first said it in, by its place among them.
    pub first: usize,
    /// The answer that made it theirs; `None` while it is almost theirs.
    pub yours_at: Option<usize>,
    /// Its place among the learner's words, in the order first said: the
    /// last tie-break, as Mobile's words keep the order they were first said.
    pub order: usize,
}

impl WordState {
    /// The form they said most, the earliest on a tie.
    pub fn shown(&self) -> String {
        let mut best = (self.word, 0);
        for (form, count) in &self.forms {
            if *count > best.1 {
                best = (form.as_str(), *count);
            }
        }
        best.0.to_owned()
    }

    fn times(&self) -> u32 {
        self.forms.iter().map(|(_, count)| count).sum()
    }
}

/// Every word a learner has said, from their spoken answers, oldest first.
pub fn word_states(turns: &[SpokenTurn], name: &str) -> HashMap<&'static str, WordState> {
    let mut states: HashMap<&'static str, WordState> = HashMap::new();
    for (at, turn) in turns.iter().enumerate() {
        let echoed: HashSet<&str> = words_in(turn.before.as_deref().unwrap_or(""), name)
            .into_iter()
            .map(|said| said.word)
            .collect();
        let target = turn.target.as_deref().and_then(word_of);
        for said in words_in(&turn.text, name) {
            if echoed.contains(said.word) && Some(said.word) != target {
                continue;
            }
            let order = states.len();
            let state = states.entry(said.word).or_insert_with(|| WordState {
                word: said.word,
                size: said.size,
                forms: Vec::new(),
                talks: HashSet::new(),
                topics: HashSet::new(),
                first: at,
                yours_at: None,
                order,
            });
            match state.forms.iter_mut().find(|(form, _)| *form == said.form) {
                Some((_, count)) => *count += 1,
                None => state.forms.push((said.form, 1)),
            }
            state.talks.insert(turn.session.clone());
            state.topics.insert(turn.topic.clone());
            if state.yours_at.is_none() && state.talks.len() >= YOURS_TALKS && state.topics.len() >= YOURS_TALKS {
                state.yours_at = Some(at);
            }
        }
    }
    states
}

/// How many words are the learner's own, of everything they have said aloud:
/// the island map's words goal (`crate::islands`). Unlike My words, counted
/// from the first talk.
pub fn yours_count(turns: &[SpokenTurn], name: &str) -> u32 {
    word_states(turns, name).values().filter(|state| state.yours_at.is_some()).count() as u32
}

/// A learner's words in the order the card lists them, the most said first:
/// by the talks each was said in, then how often, then the rarest, then the
/// first said.
pub fn most_said<'a>(states: &'a HashMap<&'static str, WordState>) -> Vec<&'a WordState> {
    let mut all: Vec<&WordState> = states.values().collect();
    all.sort_by(|a, b| {
        b.talks
            .len()
            .cmp(&a.talks.len())
            .then(b.times().cmp(&a.times()))
            .then(b.size.cmp(&a.size))
            .then(a.first.cmp(&b.first))
            .then(a.order.cmp(&b.order))
    });
    all
}

/// One of the words said most: the form they say most, and the talks it came
/// up in.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CloudWord {
    pub word: String,
    pub talks: u32,
}

/// Which kind of speaker a learner's talks show: see [`voice_of`].
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum VoiceKind {
    Storyteller,
    Explainer,
    Collector,
    Quick,
    Steady,
}

/// When in the day, on the laptop's clock, a learner talks most.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum DayPart {
    Mornings,
    Afternoons,
    Evenings,
    Nights,
}

/// How fast a learner talks, from words a minute of mic time.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Pace {
    Calm,
    Steady,
    Quick,
}

/// My words' "How you speak" card: what kind of speaker the learner's talks
/// show, when they talk most, the word they say most, and their pace. Never a
/// number and never what they said. A fact that cannot be told is `None`, and
/// the card leaves it out.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Voice {
    pub kind: VoiceKind,
    pub active: Option<DayPart>,
    /// Their word said in the most talks, when it was said in two at least.
    pub word: Option<String>,
    pub pace: Option<Pace>,
}

// The bars below are Mobile's first guesses, to be tuned from real talks.

/// Words in a spoken answer, on average, that make a storyteller.
const LONG_ANSWER_WORDS: f64 = 18.0;

/// Talks with a reason in them that make an explainer: this many, and this share.
const REASON_TALKS: usize = 3;
const REASON_SHARE: f64 = 0.4;

/// Different words of theirs that make a word collector: this many a talk,
/// counted over this many talks at most, so the bar stops at 100.
const COLLECTOR_WORDS: usize = 10;
const COLLECTOR_TALKS: usize = 10;

/// Words a minute of mic time: under the first is calm, from the second quick.
const CALM_WPM: f64 = 70.0;
const QUICK_WPM: f64 = 110.0;

/// What pace needs: answers of a few words at least ("Yes" says nothing of
/// pace), with their mic time measured, this many, over this long.
const PACE_WORDS: usize = 3;
const PACE_ANSWERS: usize = 5;
const PACE_MS: u64 = 60_000;

/// The part of the day an hour on the laptop's clock falls in.
pub fn day_part(hour: u8) -> DayPart {
    match hour {
        5..=11 => DayPart::Mornings,
        12..=16 => DayPart::Afternoons,
        17..=20 => DayPart::Evenings,
        _ => DayPart::Nights,
    }
}

/// Whether an answer gives a reason: "because", "that's why" or "that is why",
/// as whole words.
fn gives_reason(text: &str) -> bool {
    let words: String = text
        .to_lowercase()
        .replace(['\u{2019}', '\u{2018}'], "'")
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '\'' { c } else { ' ' })
        .collect();
    let spaced = format!(" {} ", words.split_whitespace().collect::<Vec<_>>().join(" "));
    [" because ", " that's why ", " thats why ", " that is why "].iter().any(|reason| spaced.contains(reason))
}

/// The "How you speak" card from a learner's spoken answers, or `None` when
/// they have none. Its kind is the first that fits: a storyteller gives long
/// answers; an explainer often says why; a word collector uses many different
/// words; a quick talker talks at a quick pace; and everyone else is a steady
/// speaker.
pub fn voice_of(turns: &[SpokenTurn], states: &HashMap<&'static str, WordState>) -> Option<Voice> {
    // Each talk spoken in, in the order first spoken in, with the hour of its
    // first answer.
    let mut talks: Vec<(&str, Option<u8>)> = Vec::new();
    let mut spoken_in: HashSet<&str> = HashSet::new();
    let mut reasons: HashSet<&str> = HashSet::new();
    let (mut words, mut answers) = (0usize, 0usize);
    let (mut timed_words, mut timed_ms, mut timed) = (0usize, 0u64, 0usize);
    for turn in turns {
        let count = turn.text.split_whitespace().count();
        if count == 0 {
            continue;
        }
        if spoken_in.insert(&turn.session) {
            talks.push((&turn.session, turn.hour));
        }
        words += count;
        answers += 1;
        if gives_reason(&turn.text) {
            reasons.insert(&turn.session);
        }
        if let Some(ms) = turn.ms.filter(|ms| *ms > 0) {
            if count >= PACE_WORDS {
                timed_words += count;
                timed_ms += ms;
                timed += 1;
            }
        }
    }
    if answers == 0 {
        return None;
    }

    let pace = (timed >= PACE_ANSWERS && timed_ms >= PACE_MS).then(|| {
        let per_minute = timed_words as f64 / (timed_ms as f64 / 60_000.0);
        if per_minute < CALM_WPM {
            Pace::Calm
        } else if per_minute < QUICK_WPM {
            Pace::Steady
        } else {
            Pace::Quick
        }
    });

    // The part of the day most talks were in; on a tie, the latest talk's.
    let mut parts: HashMap<DayPart, (usize, usize)> = HashMap::new();
    for (latest, hour) in talks.iter().enumerate().filter_map(|(at, (_, hour))| hour.map(|hour| (at, hour))) {
        let part = parts.entry(day_part(hour)).or_insert((0, 0));
        part.0 += 1;
        part.1 = latest;
    }
    let active = parts.into_iter().max_by(|(_, a), (_, b)| a.0.cmp(&b.0).then(a.1.cmp(&b.1))).map(|(part, _)| part);

    let word = most_said(states).first().filter(|top| top.talks.len() >= 2).map(|top| top.shown());

    let kind = if words as f64 / answers as f64 >= LONG_ANSWER_WORDS {
        VoiceKind::Storyteller
    } else if reasons.len() >= REASON_TALKS && reasons.len() as f64 >= talks.len() as f64 * REASON_SHARE {
        VoiceKind::Explainer
    } else if states.len() >= COLLECTOR_WORDS * talks.len().min(COLLECTOR_TALKS) {
        VoiceKind::Collector
    } else if pace == Some(Pace::Quick) {
        VoiceKind::Quick
    } else {
        VoiceKind::Steady
    };
    Some(Voice { kind, active, word, pace })
}

/// My words, and Profile's card, as the window is sent them.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct LearnerWords {
    /// Talks done, as the badges count them.
    pub talks: u32,
    /// Whether they have done [`FIRST_LOOK_TALKS`], and are shown their words.
    pub unlocked: bool,
    /// How many words are theirs, and how many almost: nothing until unlocked.
    pub yours: u32,
    pub almost: u32,
    /// The words they say most, the most said first, at most [`CLOUD_WORDS`],
    /// each in the form they say most. Profile's card shows the first three.
    pub most_said: Vec<CloudWord>,
    /// How they speak; `None` until unlocked, and while they have said nothing.
    pub voice: Option<Voice>,
}

/// The learner's words for My words and Profile's card. `talks` is their
/// talks done.
pub fn words_view(turns: &[SpokenTurn], talks: u32, name: &str) -> LearnerWords {
    if talks < FIRST_LOOK_TALKS {
        return LearnerWords { talks, ..LearnerWords::default() };
    }
    let states = word_states(turns, name);
    let yours = states.values().filter(|state| state.yours_at.is_some()).count() as u32;
    LearnerWords {
        talks,
        unlocked: true,
        yours,
        almost: states.len() as u32 - yours,
        most_said: most_said(&states)
            .into_iter()
            .take(CLOUD_WORDS)
            .map(|state| CloudWord { word: state.shown(), talks: state.talks.len() as u32 })
            .collect(),
        voice: voice_of(turns, &states),
    }
}

/// What a talk's recap says about words.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TalkWords {
    /// Words this talk made theirs.
    pub yours_now: Vec<String>,
    /// Words first said in this talk, the rarest first.
    pub almost_now: Vec<String>,
}

/// What talk `session` did to a learner's words, worked out by counting with
/// and without it; `None` before they have done [`FIRST_LOOK_TALKS`] talks,
/// and when the talk made nothing new. Asked again after a later talk, it may
/// name different words: it is worked out each time, never kept.
pub fn talk_words(turns: &[SpokenTurn], session: &str, talks: u32, name: &str) -> Option<TalkWords> {
    if talks < FIRST_LOOK_TALKS {
        return None;
    }
    let without: Vec<SpokenTurn> = turns.iter().filter(|turn| turn.session != session).cloned().collect();
    let before = word_states(&without, name);
    let after = word_states(turns, name);

    let mut yours_now: Vec<&WordState> = after
        .values()
        .filter(|state| state.yours_at.is_some() && state.talks.contains(session))
        .filter(|state| before.get(state.word).is_none_or(|was| was.yours_at.is_none()))
        .collect();
    yours_now.sort_by(|a, b| b.yours_at.cmp(&a.yours_at).then(b.first.cmp(&a.first)).then(a.order.cmp(&b.order)));
    let mut almost_now: Vec<&WordState> = after
        .values()
        .filter(|state| state.yours_at.is_none() && !before.contains_key(state.word))
        .collect();
    almost_now.sort_by(|a, b| b.size.cmp(&a.size).then(b.first.cmp(&a.first)).then(a.order.cmp(&b.order)));

    let words = TalkWords {
        yours_now: yours_now.into_iter().take(RECAP_YOURS).map(WordState::shown).collect(),
        almost_now: almost_now.into_iter().take(RECAP_ALMOST).map(WordState::shown).collect(),
    };
    (!words.yours_now.is_empty() || !words.almost_now.is_empty()).then_some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(session: &str, topic: &str, text: &str) -> SpokenTurn {
        SpokenTurn { session: session.into(), topic: topic.into(), text: text.into(), ..SpokenTurn::default() }
    }

    fn words(text: &str) -> Vec<&'static str> {
        words_in(text, "").into_iter().map(|said| said.word).collect()
    }

    #[test]
    fn only_listed_words_count_and_forms_count_as_their_word() {
        assert_eq!(words("Yesterday I went to the market"), ["market"], "yesterday is a little word");
        assert_eq!(words("A busy market"), ["busy", "market"]);
        assert_eq!(words("going GOES went"), Vec::<&str>::new(), "go is a little word, in every form");
        assert_eq!(words("My brother's bicycles"), ["brother", "bicycle"], "a possessive is its word");
        assert_eq!(words("Rahul ate poha"), ["eat"], "names and Hindi are not on the list; ate is eat");
        assert_eq!(words("I don’t know"), Vec::<&str>::new(), "a contraction is a little word");
    }

    #[test]
    fn accented_words_count_as_the_word_list_has_them() {
        assert_eq!(words("I met my naïve friend at the café."), ["meet", "naive", "friend", "cafe"]);
    }

    #[test]
    fn the_learners_own_name_never_counts() {
        assert!(words_in("Sunny loves sunny mornings", "Sunny").iter().all(|said| said.word != "sunny"));
    }

    #[test]
    fn swear_words_never_count() {
        assert!(words_in("that shit market", "").iter().all(|said| said.form != "shit"));
    }

    #[test]
    fn a_word_is_almost_theirs_in_one_talk_and_theirs_in_two_on_two_topics() {
        let one = word_states(&[turn("a", "food", "The market was busy")], "");
        assert!(one["market"].yours_at.is_none());

        let same_topic = word_states(
            &[turn("a", "food", "The market was busy"), turn("b", "food", "Another market")],
            "",
        );
        assert!(same_topic["market"].yours_at.is_none(), "two talks, one topic");

        let two = word_states(
            &[turn("a", "food", "The market was busy"), turn("b", "travel", "Markets at night")],
            "",
        );
        assert_eq!(two["market"].yours_at, Some(1));
        assert_eq!(two["market"].shown(), "market", "the form said first, on a tie");
    }

    #[test]
    fn a_word_ella_just_said_is_an_echo_unless_it_is_the_days_word() {
        let echo = SpokenTurn { before: Some("Do you like the market?".into()), ..turn("a", "food", "Yes, the market") };
        assert!(word_states(&[echo], "").is_empty());

        let word = SpokenTurn {
            before: Some("Do you know what brave means?".into()),
            target: Some("brave".into()),
            ..turn("w", WORD_TOPIC, "Brave means not afraid")
        };
        assert!(word_states(&[word], "").contains_key("brave"));
    }

    #[test]
    fn words_show_after_three_talks_with_the_most_said_first() {
        let turns = [
            turn("a", "food", "The market was busy and the market was loud"),
            turn("b", "travel", "We took a train to the market"),
            turn("c", "school", "My teacher likes the train"),
        ];
        let early = words_view(&turns, 2, "");
        assert_eq!(early, LearnerWords { talks: 2, ..LearnerWords::default() });

        let view = words_view(&turns, 3, "");
        assert!(view.unlocked);
        // Busy and loud tie on everything but the order they were said in.
        let said: Vec<(&str, u32)> = view.most_said.iter().map(|word| (word.word.as_str(), word.talks)).collect();
        assert_eq!(said[..3], [("market", 2), ("train", 2), ("busy", 1)]);
        assert_eq!(said.len(), 5, "every word they said, not only the three Profile shows");
        assert_eq!((view.yours, view.almost), (2, 3), "market and train are theirs");
        assert!(view.voice.is_some(), "how they speak comes with their words");
    }

    #[test]
    fn my_words_lists_at_most_forty_of_the_words_said_most() {
        let text = known_words()
            .values()
            .map(|known| known.word)
            .filter(|word| words_in(word, "").first().is_some_and(|said| said.form == *word))
            .collect::<HashSet<_>>()
            .into_iter()
            .take(CLOUD_WORDS + 5)
            .collect::<Vec<_>>()
            .join(" ");
        let turns = [turn("a", "food", &text)];
        let view = words_view(&turns, 3, "");
        assert_eq!(view.most_said.len(), CLOUD_WORDS);
        assert_eq!(view.almost as usize, CLOUD_WORDS + 5, "the counts are of every word, not only those listed");
    }

    /// An answer said at `hour` on the laptop's clock, over `ms` of mic time.
    fn timed(session: &str, topic: &str, text: &str, hour: u8, ms: u64) -> SpokenTurn {
        SpokenTurn { hour: Some(hour), ms: Some(ms), ..turn(session, topic, text) }
    }

    fn voice(turns: &[SpokenTurn]) -> Voice {
        voice_of(turns, &word_states(turns, "")).expect("they said something")
    }

    #[test]
    fn nobody_who_has_said_nothing_has_a_voice() {
        assert_eq!(voice_of(&[], &HashMap::new()), None);
        assert_eq!(words_view(&[turn("a", "food", "market")], 2, "").voice, None, "not before three talks");
    }

    #[test]
    fn the_part_of_the_day_is_on_the_laptops_clock() {
        assert_eq!(day_part(5), DayPart::Mornings);
        assert_eq!(day_part(11), DayPart::Mornings);
        assert_eq!(day_part(12), DayPart::Afternoons);
        assert_eq!(day_part(17), DayPart::Evenings);
        assert_eq!(day_part(21), DayPart::Nights);
        assert_eq!(day_part(4), DayPart::Nights);
    }

    #[test]
    fn they_talk_most_in_the_part_of_the_day_most_talks_began_in() {
        let turns = [
            timed("a", "food", "The market was busy", 9, 4_000),
            // A later answer in the same talk does not move the talk.
            timed("a", "food", "The market was loud", 22, 4_000),
            timed("b", "travel", "A train at night", 22, 4_000),
            timed("c", "school", "My teacher", 10, 4_000),
        ];
        assert_eq!(voice(&turns).active, Some(DayPart::Mornings));

        // A tie goes to the latest talk's part of the day.
        assert_eq!(voice(&turns[..3]).active, Some(DayPart::Nights));

        let unread = [SpokenTurn { hour: None, ..turn("a", "food", "market") }];
        assert_eq!(voice(&unread).active, None, "a time that could not be read says nothing");
    }

    #[test]
    fn pace_needs_enough_timed_answers_of_a_few_words() {
        // Six answers of six words over 15 seconds each: 24 words a minute.
        let slow: Vec<SpokenTurn> =
            (0..6).map(|at| timed(&format!("t{at}"), "food", "I like the busy market today", 9, 15_000)).collect();
        assert_eq!(voice(&slow).pace, Some(Pace::Calm));

        // The same at 3 seconds each is 120 a minute, but only 18 seconds in
        // all: not enough to tell.
        let short: Vec<SpokenTurn> =
            (0..6).map(|at| timed(&format!("t{at}"), "food", "I like the busy market today", 9, 3_000)).collect();
        assert_eq!(voice(&short).pace, None);

        // Answers of one or two words say nothing of pace.
        let yes: Vec<SpokenTurn> = (0..10).map(|at| timed(&format!("t{at}"), "food", "Yes market", 9, 15_000)).collect();
        assert_eq!(voice(&yes).pace, None);

        // 25 answers of six words at 3 seconds each: 120 a minute, over 75
        // seconds.
        let quick: Vec<SpokenTurn> = (0..25)
            .map(|at| timed(&format!("t{at}"), "food", "I like the busy market today", 9, 3_000))
            .collect();
        let quick = voice(&quick);
        assert_eq!(quick.pace, Some(Pace::Quick));
        assert_eq!(quick.kind, VoiceKind::Quick);
    }

    #[test]
    fn the_kind_of_speaker_is_the_first_that_fits() {
        let long = "I went to the market with my brother and we bought apples and bananas and a big bag of rice";
        assert_eq!(voice(&[turn("a", "food", long)]).kind, VoiceKind::Storyteller);

        let why = [
            turn("a", "food", "I like rice because it is warm"),
            turn("b", "travel", "Trains are fun, that's why"),
            turn("c", "school", "My teacher is kind, that is why I like her"),
        ];
        assert_eq!(voice(&why).kind, VoiceKind::Explainer);

        // Short of a storyteller's answer, but ten different words in one talk.
        let many = "market train teacher apple banana river mountain garden kitchen window pencil flower";
        let turns = [turn("a", "food", many)];
        assert!(word_states(&turns, "").len() >= COLLECTOR_WORDS, "the example's words are all listed");
        assert_eq!(voice(&turns).kind, VoiceKind::Collector);

        assert_eq!(voice(&[turn("a", "food", "Yes")]).kind, VoiceKind::Steady);
    }

    #[test]
    fn their_word_is_one_said_in_two_talks_at_least() {
        let once = [turn("a", "food", "The market"), turn("b", "travel", "A train")];
        assert_eq!(voice(&once).word, None);
        let twice = [turn("a", "food", "The market"), turn("b", "travel", "Markets at night")];
        assert_eq!(voice(&twice).word.as_deref(), Some("market"));
    }

    #[test]
    fn a_reason_is_a_whole_word() {
        assert!(gives_reason("Because it rains"));
        assert!(gives_reason("That\u{2019}s why!"));
        assert!(!gives_reason("Thats whyever"));
    }

    #[test]
    fn a_talks_new_words_are_those_it_made_theirs_and_first_said() {
        let turns = [
            turn("a", "food", "The market was busy"),
            turn("b", "travel", "We took a train"),
            turn("c", "school", "My teacher went to the market"),
        ];
        let words = talk_words(&turns, "c", 3, "").unwrap();
        assert_eq!(words.yours_now, ["market"]);
        assert_eq!(words.almost_now, ["teacher"]);
        assert_eq!(talk_words(&turns, "c", 2, ""), None, "not before three talks");
        assert_eq!(talk_words(&turns[..1], "z", 3, ""), None, "a talk that said nothing new");
    }
}
