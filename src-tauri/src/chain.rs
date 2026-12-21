//! Word chain: Ella Mobile's `chain.ts`, rule for rule. A spoken word game
//! with Ella. She says a word, spelled out on screen with its last letter lit;
//! the learner says a word that starts with that letter; she answers with a
//! word from the last letter of theirs, and so on. Five rounds: five words in
//! a row and they win. A miss ends the game, with Try again: the time running
//! out, a word that starts with another letter, or one already said in this
//! game. Something heard that is no word at all is most likely the mic
//! mishearing one, so it is shown as heard and the learner says it again in
//! the time left.
//!
//! Everything is decided here, with no model, so a turn is quick and costs
//! nothing:
//!
//! - Ella's words come from the Word of the day lists (`words`) and Word
//!   chain's own (`chain_words`), so each has a meaning to show once the game
//!   is over. Early rounds take a word from the level below the learner's and
//!   end it on a letter many words start with; later rounds take the
//!   learner's own level and harder last letters ([`ella_word`]). At the two
//!   lowest levels she never ends on one few words start with.
//! - A learner's word is real when the English word list has it
//!   (`vocab::listed_word`), swear words aside. The words a learner says
//!   around an answer ("my word is", "wait", "I don't know") never end a game
//!   ([`SENTENCE_WORDS`]). A word and its plain endings are one word, so
//!   "tigers" after "tiger" is a repeat ([`same_word`]).
//! - At a miss Ella says a word that would have fitted, so a miss still
//!   teaches one.
//!
//! The window counts the time ([`TURN_SECONDS`]) while Ella is not speaking,
//! and says when it runs out: this is a game against Ella, with no one to be
//! fair to but the learner. One talk holds games one after another. It is the
//! Maldives' game on the island map. Spoken only: the laptop leaves out
//! Mobile's game against another learner.

use std::collections::HashSet;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{chain_words::CHAIN_WORDS, curriculum, domain::Topic, infrastructure::safety, vocab, words};

/// The rounds in a game: one of Ella's words and one of the learner's each.
pub const ROUNDS: usize = 5;

/// How long the learner has for each word, in seconds, counted by the window while Ella is quiet.
pub const TURN_SECONDS: u32 = 15;

/// The topic a Word chain talk is kept under.
pub const CHAIN_TOPIC_ID: &str = "word-chain";

/// Where a game stands: the learner's word is wanted, or it is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Turn,
    End,
}

/// How a game ended: `won` (five words in a row, or Ella out of words),
/// `late` (time ran out), `letter` (a word with another first letter),
/// `again` (a word already said), or `stopped`, when the learner said
/// something that needed Ella's help rather than a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChainResult {
    Won,
    Late,
    Letter,
    Again,
    Stopped,
}

/// Who said a word of the chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    Ella,
    You,
}

/// One word of the chain, and who said it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub by: By,
    pub word: String,
}

impl Link {
    fn ella(word: &str) -> Self {
        Link { by: By::Ella, word: word.into() }
    }

    fn you(word: &str) -> Self {
        Link { by: By::You, word: word.into() }
    }
}

/// A game that is over, kept for the talk's recap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Played {
    pub result: ChainResult,
    pub links: Vec<Link>,
}

/// Where a Word chain talk is, kept on the talk in the shape the phone keeps
/// it: Ella Mobile's field names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChainTalk {
    /// The level the talk started at, which picks Ella's words.
    pub level: String,
    /// The talk's own number, which picks among the words that fit.
    pub pick: u32,
    /// The moves so far, as the window counts them: every word that moved the
    /// game on, every game's end, and every new game. Something heard that is
    /// no word moves nothing, so the time running out still ends the turn it
    /// was heard in.
    pub step: u32,
    pub phase: Phase,
    /// The game in play's words, Ella's first; once it is over, the game's.
    pub links: Vec<Link>,
    /// What the learner said this turn that was no word, shown for them to say again.
    pub heard: Option<String>,
    /// Once the game is over, how it ended.
    pub result: Option<ChainResult>,
    /// The word that missed: the one with another first letter, or the one said before.
    pub missed: Option<String>,
    /// A word that would have fitted, said once a miss ended the game.
    pub could: Option<String>,
    /// What Ella said last, for a repeat of the move that said it.
    pub line: String,
    /// The games over, oldest first.
    pub played: Vec<Played>,
}

/// The topic a Word chain talk is kept under, so it reads like any talk in the history.
pub fn topic() -> Topic {
    Topic {
        id: CHAIN_TOPIC_ID.into(),
        label: "Word chain".into(),
        kind: "vocab".into(),
        minutes: 2,
        meta: "WORD CHAIN · ~2 MIN".into(),
        blurb: "A word game with Ella: say a word that starts with the last letter of hers.".into(),
        // Never said: a talk opens on its first word (`plan_chain`).
        opener: "Let's play Word chain!".into(),
    }
}

// ------------------------------------------------------------- Ella's words

/// One of Ella's words, and what it means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Entry {
    word: &'static str,
    meaning: &'static str,
}

/// Ella's words: each level's list, in level order, and Word chain's own.
struct Pool {
    lists: Vec<Vec<Entry>>,
    own: Vec<Entry>,
}

/// Ella's words, gathered the first time they are wanted: single words of
/// three letters or more, never a little word ("this", "because") or a
/// phrase ("thank you").
fn pool() -> &'static Pool {
    static POOL: OnceLock<Pool> = OnceLock::new();
    POOL.get_or_init(|| {
        let plain = Regex::new("^[a-z]{3,}$").expect("a fixed pattern");
        let entries = |words: &mut dyn Iterator<Item = (&'static str, &'static str)>| -> Vec<Entry> {
            words
                .filter(|(word, _)| {
                    plain.is_match(word)
                        && !vocab::is_little(word)
                        && !vocab::is_swear(word)
                        && !vocab::is_little(vocab::listed_word(word).unwrap_or(word))
                })
                .map(|(word, meaning)| Entry { word, meaning })
                .collect()
        };
        Pool {
            lists: curriculum::levels()
                .iter()
                .map(|level| {
                    entries(&mut words::words_for(&level.code).iter().map(|w| (w.word.as_str(), w.meaning.as_str())))
                })
                .collect(),
            own: entries(&mut CHAIN_WORDS.iter().copied()),
        }
    })
}

/// What one of Ella's words means, as the game's end shows it; None for a word she has none for.
pub fn meaning_of(word: &str) -> Option<&'static str> {
    let pool = pool();
    pool.lists.iter().flatten().chain(&pool.own).find(|entry| entry.word == word).map(|entry| entry.meaning)
}

/// How easy a last letter leaves it for the learner: `Easy` for one many
/// everyday words start with (t, e, s, r, and the like), `Medium` for fewer
/// (y, k, n, o…), `Hard` for q and z. No learner is asked for an x: Ella ends
/// a word on it only when nothing else is left ([`ella_word`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ending {
    Easy,
    Medium,
    Hard,
    X,
}

const EASY: &str = "abcdefghlmprstw";
const MEDIUM: &str = "ijknouvy";

fn ending_of(word: &str) -> Ending {
    match word.chars().last() {
        Some(letter) if EASY.contains(letter) => Ending::Easy,
        Some(letter) if MEDIUM.contains(letter) => Ending::Medium,
        Some('x') => Ending::X,
        _ => Ending::Hard,
    }
}

use Ending::{Easy as E, Hard as H, Medium as M};

/// The last letters Ella may end on, round by round (from 0), for learners
/// at the two lowest levels, the two in the middle and the two highest: in
/// each round, the kinds she tries in turn. The rounds get harder, and only
/// the highest levels are ever asked for a q or a z.
const LOW: [&[&[Ending]]; ROUNDS] = [&[&[E]], &[&[E]], &[&[E]], &[&[E, M]], &[&[E, M]]];
const MIDDLE: [&[&[Ending]]; ROUNDS] = [&[&[E]], &[&[E]], &[&[E, M]], &[&[M], &[E]], &[&[M], &[E]]];
const HIGH: [&[&[Ending]]; ROUNDS] = [&[&[E]], &[&[E, M]], &[&[E, M]], &[&[M], &[E]], &[&[H], &[M], &[E]]];

/// What Ella tries once the round's own endings have nothing to start with the letter.
const LAST_ENDINGS: [&[Ending]; 3] = [&[E, M], &[E, M, H], &[E, M, H, Ending::X]];

/// Where Ella looks for a word, in order: the list at level `from` and each
/// below it, then Word chain's own words, then the lists above it.
fn tiers_from(from: usize) -> Vec<&'static [Entry]> {
    let pool = pool();
    let from = from.min(pool.lists.len().saturating_sub(1));
    let mut tiers: Vec<&'static [Entry]> = pool.lists[..=from].iter().rev().map(Vec::as_slice).collect();
    tiers.push(&pool.own);
    tiers.extend(pool.lists[from + 1..].iter().map(Vec::as_slice));
    tiers
}

/// A level's place on the ladder; the first for one it does not know.
fn level_index(level: &str) -> usize {
    curriculum::level_index(level).unwrap_or(0)
}

/// Ella's word for `round` (from 0) of a game with a learner at `level`: one
/// that starts with `start` (any letter for her first), was not said in the
/// game (`used`), and ends as the round asks; None when no word she has
/// starts with that letter. Her first two rounds take words from the level
/// below the learner's, the rest from their own, before any other
/// ([`tiers_from`]). `seed` picks among those that fit.
pub fn ella_word(level: &str, round: usize, start: Option<&str>, used: &HashSet<String>, seed: u32) -> Option<&'static str> {
    let index = level_index(level);
    let band = if index <= 1 {
        LOW
    } else if index <= 3 {
        MIDDLE
    } else {
        HIGH
    };
    let tiers = tiers_from(if round < 2 { index.saturating_sub(1) } else { index });
    let said_before = said_before_in(used);
    let tries = band[round.min(ROUNDS - 1)].iter().chain(LAST_ENDINGS.iter());
    for endings in tries {
        for tier in &tiers {
            let fit: Vec<&Entry> = tier
                .iter()
                .filter(|entry| {
                    start.is_none_or(|start| entry.word.starts_with(start))
                        && !said_before(entry.word)
                        && endings.contains(&ending_of(entry.word))
                })
                .collect();
            if !fit.is_empty() {
                return Some(fit[seed as usize % fit.len()].word);
            }
        }
    }
    None
}

/// A word the learner could have said, starting with `letter` and not yet
/// said in the game, for Ella to name once a miss ends it: from their level's
/// list and those below first, then Word chain's own; None for none.
pub fn could_say(level: &str, letter: &str, used: &HashSet<String>, seed: u32) -> Option<&'static str> {
    let said_before = said_before_in(used);
    for tier in tiers_from(level_index(level)) {
        let fit: Vec<&Entry> =
            tier.iter().filter(|entry| entry.word.starts_with(letter) && !said_before(entry.word)).collect();
        if !fit.is_empty() {
            return Some(fit[seed as usize % fit.len()].word);
        }
    }
    None
}

/// A number from `parts`, the same every time, which picks among the words
/// that fit: Mobile's FNV-1a, so the laptop picks as the phone does.
pub fn seed_of(parts: &[u32]) -> u32 {
    parts.iter().fold(2_166_136_261_u32, |hash, part| (hash ^ part).wrapping_mul(16_777_619))
}

// ---------------------------------------------------------- the learner's words

/// The shortest word that counts: two letters are more often a sound than a word.
const SHORTEST: usize = 3;

/// Words a learner says around an answer, or while thinking of one, rather
/// than as it: "my WORD is water", "WAIT", "I don't KNOW", "OKAY, tiger". One
/// never ends a game, and is the answer only when no other word was heard
/// ([`judge`]). Hindi words spelt like English ones, which a learner mixing
/// Hindi in says often ("main", "log"), are here too.
pub const SENTENCE_WORDS: [&str; 123] = [
    // Joining, pointing and asking words.
    "about", "also", "and", "but", "for", "from", "her", "here", "him", "his", "how", "its", "our", "she", "than",
    "that", "the", "their", "them", "then", "there", "these", "they", "this", "those", "too", "what", "when",
    "where", "which", "who", "why", "with", "you", "your",
    // Verbs every sentence needs.
    "are", "been", "can", "could", "did", "does", "done", "get", "got", "had", "has", "have", "let", "may",
    "might", "must", "not", "should", "was", "were", "will", "would",
    // Talk about the game: "my word is", "I can't think of one".
    "again", "answer", "know", "letter", "like", "mean", "means", "next", "said", "say", "says", "saying",
    "start", "starts", "tell", "think", "thinking", "word", "words",
    // Fillers, replies and calling Ella.
    "actually", "ella", "fine", "good", "great", "hello", "hmm", "huh", "just", "madam", "maybe", "nice",
    "nope", "now", "okay", "please", "really", "right", "sir", "sorry", "sure", "thank", "thanks", "uhh", "umm",
    "very", "wait", "well", "wow", "yeah", "yep", "yes", "yup",
    // Hindi.
    "aur", "bhai", "didi", "haan", "hai", "hoon", "kya", "log", "main", "matlab", "nahi", "par", "toh", "yaar",
];

/// Numbers as the mic may write them, in figures, for the words said.
const NUMBERS: [(&str, &str); 29] = [
    ("0", "zero"),
    ("1", "one"),
    ("2", "two"),
    ("3", "three"),
    ("4", "four"),
    ("5", "five"),
    ("6", "six"),
    ("7", "seven"),
    ("8", "eight"),
    ("9", "nine"),
    ("10", "ten"),
    ("11", "eleven"),
    ("12", "twelve"),
    ("13", "thirteen"),
    ("14", "fourteen"),
    ("15", "fifteen"),
    ("16", "sixteen"),
    ("17", "seventeen"),
    ("18", "eighteen"),
    ("19", "nineteen"),
    ("20", "twenty"),
    ("30", "thirty"),
    ("40", "forty"),
    ("50", "fifty"),
    ("60", "sixty"),
    ("70", "seventy"),
    ("80", "eighty"),
    ("90", "ninety"),
    ("100", "hundred"),
];

/// What the learner said, word by word, in lower case: figures and contractions as they are.
fn tokens_of(said: &str) -> Vec<String> {
    static TOKEN: OnceLock<Regex> = OnceLock::new();
    let token = TOKEN.get_or_init(|| Regex::new(r"[a-z]+(?:'[a-z]+)*|\d+").expect("a fixed pattern"));
    let said = said.to_lowercase().replace(['\u{2019}', '\u{2018}'], "'");
    token.find_iter(&said).map(|found| found.as_str().to_owned()).collect()
}

/// One real word in what the learner said, and whether it is one said around an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerWord {
    pub word: String,
    pub sentence: bool,
}

/// The real words in what the learner said, in order ([`AnswerWord`]). A
/// number in figures is its word ("10" is "ten") and a possessive is its word
/// ("teacher's"). Other contractions ("don't"), words shorter than three
/// letters, swear words and anything the English word list does not have are
/// left out, so "umm" and "tigr" are nothing at all.
pub fn answer_words(said: &str) -> Vec<AnswerWord> {
    let mut words = Vec::new();
    for raw in tokens_of(said) {
        let word = match raw.strip_suffix("'s") {
            Some(word) => word.to_owned(),
            None => NUMBERS.iter().find(|(figures, _)| *figures == raw).map_or(raw, |(_, word)| (*word).to_owned()),
        };
        if !word.chars().all(|c| c.is_ascii_lowercase()) || word.len() < SHORTEST {
            continue;
        }
        if vocab::listed_word(&word).is_none() || vocab::is_swear(&word) {
            continue;
        }
        let sentence = SENTENCE_WORDS.contains(&word.as_str());
        words.push(AnswerWord { word, sentence });
    }
    words
}

/// Whether the content filter declines what the learner said as a turn of
/// the game: flagged as said, and still flagged once the words said around
/// an answer are left out, as [`answer_words`] leaves them out (the sentence
/// words and those shorter than three letters). The filter reads "My word is
/// hat" as a swear across "is hat"; "hat" alone is a word that may fit. A
/// swear stays in, so "My word is shit" is still declined.
pub fn flagged(said: &str) -> bool {
    if !safety::flagged(said) {
        return false;
    }
    let rest: Vec<String> = tokens_of(said)
        .into_iter()
        .filter(|token| token.len() >= SHORTEST && !SENTENCE_WORDS.contains(&token.as_str()))
        .collect();
    safety::flagged(&rest.join(" "))
}

/// What the learner's answer is ([`judge`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Judged {
    Fits(String),
    Again(String),
    Letter(String),
    Unheard,
}

/// What the learner's answer is, for the word wanted to start with `letter`
/// when `used` holds what the game has said. The answer most often comes
/// last ("my word is water"), so of the words not said around one
/// ([`SENTENCE_WORDS`]): the last that fits; failing that, the last that
/// starts with the letter but was said before (`Again`); failing that, the
/// last word (`Letter`). With no other word heard, a word said around an
/// answer that fits is the answer ("I say good" for a G); one that does not
/// never ends the game. Anything else is `Unheard`.
pub fn judge(said: &str, letter: &str, used: &HashSet<String>) -> Judged {
    let said_before = said_before_in(used);
    let words = answer_words(said);
    let answers: Vec<&str> = words.iter().filter(|w| !w.sentence).map(|w| w.word.as_str()).collect();
    let starting: Vec<&str> = answers.iter().copied().filter(|word| word.starts_with(letter)).collect();
    if let Some(fits) = starting.iter().rev().find(|word| !said_before(word)) {
        return Judged::Fits((*fits).into());
    }
    if let Some(again) = starting.last() {
        return Judged::Again((*again).into());
    }
    if let Some(other) = answers.last() {
        return Judged::Letter((*other).into());
    }
    match words.iter().rev().find(|w| w.word.starts_with(letter) && !said_before(&w.word)) {
        Some(fitting) => Judged::Fits(fitting.word.clone()),
        None => Judged::Unheard,
    }
}

/// A word and its plain endings, which count as one word in a game: tiger,
/// tigers; box, boxes; smile, smiled, smiling; stop, stopped, stopping; cry,
/// cries, cried. Not other forms ("run", "ran"), which look like new words.
fn forms_of(word: &str) -> Vec<String> {
    let mut forms = vec![word.to_owned(), format!("{word}s"), format!("{word}es"), format!("{word}ed"), format!("{word}ing")];
    let Some(last) = word.chars().last() else {
        return forms;
    };
    let stem = &word[..word.len() - last.len_utf8()];
    if last == 'e' {
        forms.push(format!("{word}d"));
        forms.push(format!("{stem}ing"));
    }
    if last == 'y' {
        forms.push(format!("{stem}ies"));
        forms.push(format!("{stem}ied"));
    }
    if !"aeiouwxy".contains(last) {
        forms.push(format!("{word}{last}ed"));
        forms.push(format!("{word}{last}ing"));
    }
    forms
}

/// Whether `a` and `b` are one word ([`forms_of`]).
pub fn same_word(a: &str, b: &str) -> bool {
    forms_of(a).iter().any(|form| form == b) || forms_of(b).iter().any(|form| form == a)
}

/// A check of whether a word was said before in a game that said `used` ([`same_word`]).
fn said_before_in(used: &HashSet<String>) -> impl Fn(&str) -> bool + '_ {
    let forms: HashSet<String> = used.iter().flat_map(|word| forms_of(word)).collect();
    move |word| forms.contains(word) || forms_of(word).iter().any(|form| used.contains(form))
}

/// Everything a game has said.
pub fn used_in(links: &[Link]) -> HashSet<String> {
    links.iter().map(|link| link.word.clone()).collect()
}

/// The most of a word heard that is shown back, on tiles.
const HEARD_CHARS: usize = 16;

/// What is shown as heard when nothing heard was a word: the last thing
/// said, which is most often the answer the mic misheard, cut to
/// [`HEARD_CHARS`]; None for nothing, or a swear word.
pub fn heard_of(said: &str) -> Option<String> {
    let last = tokens_of(said).pop()?;
    if vocab::is_swear(&last) {
        return None;
    }
    Some(last.chars().take(HEARD_CHARS).collect())
}

/// The letter a word ends on, which the next word must start with.
pub fn last_letter(word: &str) -> &str {
    word.char_indices().last().map_or("", |(at, _)| &word[at..])
}

/// How many words of the learner's are in `links`.
fn yours_in(links: &[Link]) -> usize {
    links.iter().filter(|link| link.by == By::You).count()
}

// ------------------------------------------------------------------ lines

/// The rules, said as the talk's first game begins.
pub const RULES: &str = "Let's play Word chain! I say a word, and you say one that starts with its last letter.";

/// What Ella says on a learner's word that fits, by the round it was in, before her own.
pub const PRAISE: [&str; 4] = ["Nice!", "Good one!", "Great!", "Yes!"];

/// Five in a row ([`ROUNDS`]).
pub const WON: &str = "That's five in a row. You win!";

/// Something heard that is no word: the learner says it again in the time left.
pub const UNHEARD: &str = "I didn't catch a word. Try again!";

/// What Ella asks for after a word she will not say back.
pub const ANOTHER: &str = "Say another word!";

/// A turn taken once the game is over, as when the learner speaks before pressing the button.
pub const OVER: &str = "Press the button to play again!";

/// How Ella names her word: "My word: tiger."
fn my_word(word: &str) -> String {
    format!("My word: {word}.")
}

fn upper_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// Ella out of words that start with `letter`.
pub fn stumped_line(letter: &str) -> String {
    format!("I can't think of a word that starts with {}! You win!", letter.to_uppercase())
}

/// Ella's line at a miss, which names a word that would have fitted, where she has one.
pub fn miss_line(result: ChainResult, talk: &ChainTalk) -> String {
    let said = talk.missed.as_deref().unwrap_or_default();
    let first = match result {
        ChainResult::Late => "Time's up!".to_owned(),
        ChainResult::Again => format!("We already said {said}."),
        _ => format!(
            "{} starts with {}, not {}.",
            upper_first(said),
            said.chars().next().map(|c| c.to_ascii_uppercase().to_string()).unwrap_or_default(),
            wanted_letter(&talk.links).to_uppercase()
        ),
    };
    match &talk.could {
        Some(could) => format!("{first} You could say {could}."),
        None => first,
    }
}

/// The letter the learner's word must start with: the last of Ella's word in play.
fn wanted_letter(links: &[Link]) -> &str {
    links.iter().rev().find(|link| link.by == By::Ella).map_or("", |link| last_letter(&link.word))
}

// ------------------------------------------------------------------- moves

/// Ella's first word of a game, from any letter; "apple" should she have none.
fn first_word(level: &str, seed: u32) -> &'static str {
    ella_word(level, 0, None, &HashSet::new(), seed).unwrap_or("apple")
}

/// A talk's first game, and Ella's line opening it, which says the rules and
/// her first word. `pick` is the talk's own number.
pub fn plan_chain(level: &str, pick: u32) -> ChainTalk {
    let word = first_word(level, seed_of(&[pick, 0, 0]));
    ChainTalk {
        level: level.into(),
        pick,
        step: 0,
        phase: Phase::Turn,
        links: vec![Link::ella(word)],
        heard: None,
        result: None,
        missed: None,
        could: None,
        line: format!("{RULES} {}", my_word(word)),
        played: Vec::new(),
    }
}

/// Ella's first line: the rules and her first word.
pub fn opening_line(talk: &ChainTalk) -> String {
    talk.line.clone()
}

/// The game as `talk` stands, over: kept among those played, one step on.
fn over(talk: ChainTalk, result: ChainResult, missed: Option<String>, could: Option<String>) -> ChainTalk {
    let mut played = talk.played.clone();
    played.push(Played { result, links: talk.links.clone() });
    ChainTalk { step: talk.step + 1, phase: Phase::End, heard: None, result: Some(result), missed, could, played, ..talk }
}

/// A word that fits, for a miss that ended a game on `letter`.
fn could_for(talk: &ChainTalk, letter: &str, missed: Option<&str>) -> Option<String> {
    let mut used = used_in(&talk.links);
    if let Some(missed) = missed {
        used.insert(missed.into());
    }
    let seed = seed_of(&[talk.pick, talk.played.len() as u32, 99]);
    could_say(&talk.level, letter, &used, seed).map(str::to_owned)
}

/// The learner's answer, `said`, judged ([`judge`]): a word that fits joins
/// the chain, and Ella answers with hers, or at the fifth they win; a miss
/// ends the game; something that is no word is shown for them to say again.
/// Ella's line comes back with the talk; a turn once the game is over moves
/// nothing.
pub fn answered(talk: &ChainTalk, said: &str) -> (ChainTalk, String) {
    if talk.phase != Phase::Turn {
        return (talk.clone(), OVER.into());
    }
    let letter = wanted_letter(&talk.links).to_owned();
    let (missed, result) = match judge(said, &letter, &used_in(&talk.links)) {
        Judged::Unheard => {
            let talk = ChainTalk { heard: heard_of(said), line: UNHEARD.into(), ..talk.clone() };
            return (talk, UNHEARD.into());
        }
        Judged::Again(word) => (word, ChainResult::Again),
        Judged::Letter(word) => (word, ChainResult::Letter),
        Judged::Fits(word) => return fitted(talk, &word),
    };
    let could = could_for(talk, &letter, Some(&missed));
    let ended = over(talk.clone(), result, Some(missed), could);
    let line = miss_line(result, &ended);
    (ChainTalk { line: line.clone(), ..ended }, line)
}

/// The learner's word that fits, `word`, joined to the chain, and Ella's
/// answer to it: her own word, or at the fifth their win.
fn fitted(talk: &ChainTalk, word: &str) -> (ChainTalk, String) {
    let mut links = talk.links.clone();
    links.push(Link::you(word));
    let round = yours_in(&links);
    if round >= ROUNDS {
        let ended = over(ChainTalk { links, ..talk.clone() }, ChainResult::Won, None, None);
        return (ChainTalk { line: WON.into(), ..ended }, WON.into());
    }
    let start = last_letter(word);
    let seed = seed_of(&[talk.pick, talk.played.len() as u32, round as u32]);
    let Some(ella) = ella_word(&talk.level, round, Some(start), &used_in(&links), seed) else {
        let line = stumped_line(start);
        let ended = over(ChainTalk { links, ..talk.clone() }, ChainResult::Won, None, None);
        return (ChainTalk { line: line.clone(), ..ended }, line);
    };
    let line = format!("{} {}", PRAISE[(round - 1) % PRAISE.len()], my_word(ella));
    links.push(Link::ella(ella));
    let talk = ChainTalk { step: talk.step + 1, links, heard: None, line: line.clone(), ..talk.clone() };
    (talk, line)
}

/// The game ended for a learner who said something that needs Ella's help
/// rather than a game (`safety`): she says it, and the game stops where it
/// was, its result `Stopped`, with Play again under it.
pub fn stopped(talk: &ChainTalk, line: &str) -> ChainTalk {
    if talk.phase != Phase::Turn {
        return ChainTalk { line: line.into(), ..talk.clone() };
    }
    ChainTalk { line: line.into(), ..over(talk.clone(), ChainResult::Stopped, None, None) }
}

/// The talk one step on with no word of the learner's, and Ella's line:
/// during a turn, the time has run out, which ends the game; once a game is
/// over, Try again or Play again starts the next.
pub fn move_on(talk: &ChainTalk) -> (ChainTalk, String) {
    if talk.phase == Phase::Turn {
        let letter = wanted_letter(&talk.links).to_owned();
        let could = could_for(talk, &letter, None);
        let ended = over(talk.clone(), ChainResult::Late, None, could);
        let line = miss_line(ChainResult::Late, &ended);
        return (ChainTalk { line: line.clone(), ..ended }, line);
    }
    let game = talk.played.len() as u32;
    let word = first_word(&talk.level, seed_of(&[talk.pick, game, 0]));
    let line = format!("Here we go! {}", my_word(word));
    let talk = ChainTalk {
        step: talk.step + 1,
        phase: Phase::Turn,
        links: vec![Link::ella(word)],
        heard: None,
        result: None,
        missed: None,
        could: None,
        line: line.clone(),
        ..talk.clone()
    };
    (talk, line)
}

// -------------------------------------------------------------- the window

/// One word of the chain as the window shows it: Ella's with what it means.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkShown {
    pub by: By,
    pub word: String,
    /// What Ella's word means; None for the learner's, or one she has no meaning for.
    pub meaning: Option<String>,
}

/// The talk as the window is sent it: where the game stands, the round (from
/// 1), the letter the learner's word must start with while it is their turn,
/// the chain so far with what each of Ella's words means, and once it is
/// over, how it ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChainShown {
    pub phase: Phase,
    pub step: u32,
    pub round: u32,
    pub rounds: u32,
    pub seconds: u32,
    pub letter: Option<String>,
    pub links: Vec<LinkShown>,
    pub heard: Option<String>,
    pub result: Option<ChainResult>,
    pub missed: Option<String>,
    pub could: Option<String>,
}

fn links_shown(links: &[Link]) -> Vec<LinkShown> {
    links
        .iter()
        .map(|link| LinkShown {
            by: link.by,
            word: link.word.clone(),
            meaning: (link.by == By::Ella).then(|| meaning_of(&link.word)).flatten().map(str::to_owned),
        })
        .collect()
}

/// The talk as the window is sent it ([`ChainShown`]).
pub fn chain_view(talk: &ChainTalk) -> ChainShown {
    let turn = talk.phase == Phase::Turn;
    let yours = yours_in(&talk.links) as u32;
    ChainShown {
        phase: talk.phase,
        step: talk.step,
        round: if turn { (yours + 1).min(ROUNDS as u32) } else { yours },
        rounds: ROUNDS as u32,
        seconds: TURN_SECONDS,
        letter: turn.then(|| wanted_letter(&talk.links).to_owned()),
        links: links_shown(&talk.links),
        heard: if turn { talk.heard.clone() } else { None },
        result: if turn { None } else { talk.result },
        missed: if turn { None } else { talk.missed.clone() },
        could: if turn { None } else { talk.could.clone() },
    }
}

/// The talk as it is kept on its session.
pub fn keep(talk: &ChainTalk) -> String {
    serde_json::to_string(talk).expect("a chain talk is plain data")
}

/// A kept talk, read back; None when what is kept is not one.
pub fn read_chain_talk(kept: &str) -> Option<ChainTalk> {
    let v: Value = serde_json::from_str(kept).ok()?;
    let level = v.get("level")?.as_str()?;
    let links = links_of(v.get("links"))?;
    if links.is_empty() {
        return None;
    }
    let count = |n: Option<&Value>| n.and_then(Value::as_u64).map_or(0, |n| u32::try_from(n).unwrap_or(0));
    let text = |s: Option<&Value>| s.and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
    let played = v
        .get("played")
        .and_then(Value::as_array)
        .map(|games| {
            games
                .iter()
                .filter_map(|game| Some(Played { result: result_of(game.get("result"))?, links: links_of(game.get("links"))? }))
                .collect()
        })
        .unwrap_or_default();
    Some(ChainTalk {
        level: level.into(),
        pick: count(v.get("pick")),
        step: count(v.get("step")),
        phase: if v.get("phase").and_then(Value::as_str) == Some("end") { Phase::End } else { Phase::Turn },
        links,
        heard: text(v.get("heard")),
        result: result_of(v.get("result")),
        missed: text(v.get("missed")),
        could: text(v.get("could")),
        line: v.get("line").and_then(Value::as_str).unwrap_or_default().into(),
        played,
    })
}

fn result_of(value: Option<&Value>) -> Option<ChainResult> {
    value.and_then(|v| serde_json::from_value(v.clone()).ok())
}

fn links_of(value: Option<&Value>) -> Option<Vec<Link>> {
    let links = value?.as_array()?;
    Some(
        links
            .iter()
            .filter_map(|link| {
                let by = serde_json::from_value(link.get("by")?.clone()).ok()?;
                let word = link.get("word")?.as_str().filter(|word| !word.is_empty())?;
                Some(Link { by, word: word.into() })
            })
            .collect(),
    )
}

// ------------------------------------------------------------------ recap

/// Word chain's card in a talk's recap: its best game, and a line about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChainCard {
    pub headline: String,
    pub won: bool,
    /// The best game's words, Ella's with what they mean.
    pub links: Vec<LinkShown>,
    /// The games played in the talk, the one left part way included.
    pub games: u32,
}

/// The recap's card for a kept talk ([`recap_of`]).
pub fn chain_recap(kept: &str) -> Option<ChainCard> {
    recap_of(&read_chain_talk(kept)?)
}

/// A talk's card for its recap: its best game, a win first, then the most
/// words of the learner's; a game left part way counts as played. None for a
/// talk in which no game got a word from them nor ended.
pub fn recap_of(talk: &ChainTalk) -> Option<ChainCard> {
    let mut games = talk.played.clone();
    if talk.phase == Phase::Turn && yours_in(&talk.links) > 0 {
        games.push(Played { result: ChainResult::Stopped, links: talk.links.clone() });
    }
    let score = |game: &Played| usize::from(game.result == ChainResult::Won) * 100 + yours_in(&game.links);
    // The first of the best, as Mobile's `reduce` keeps it.
    let best = games.iter().fold(None::<&Played>, |best, game| match best {
        Some(best) if score(game) <= score(best) => Some(best),
        _ => Some(game),
    })?;
    let won = best.result == ChainResult::Won;
    let yours = yours_in(&best.links);
    let headline = if won {
        "You beat Ella at Word chain!".to_owned()
    } else if yours > 0 {
        format!("Your longest chain: {yours} {} in a row.", if yours == 1 { "word" } else { "words" })
    } else {
        "You played Word chain with Ella.".to_owned()
    };
    Some(ChainCard { headline, won, links: links_shown(&best.links), games: games.len() as u32 })
}

#[cfg(test)]
mod tests;
