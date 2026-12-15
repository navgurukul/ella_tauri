//! Word builder: Ella Mobile's `words.ts`, rule for rule. Word of the day's
//! talk on a new word, and after it the earlier words due again
//! (`crate::word_cards`), in one talk.
//!
//! Ella greets the learner and tells them today's word. A word with clues,
//! as every word of the lists has, opens on its first clue and what they
//! think it means; a wrong guess, or none, gets the second clue once. A word
//! without clues, as one kept on a talk from before them, opens by asking
//! whether they know what it means. A bare yes gets "Tell me what it means."
//! first. Her next line then tells them what it means, with an example of it
//! in use unless they knew it, and asks the first of three questions that
//! have them use it, the last one for a sentence of their own.
//!
//! It is a short, warm talk rather than a quiz: after the answer to the first
//! question Ella asks one question of her own about what they told her, then
//! goes on to the next of the word's. About five answers in all.
//!
//! Then, when earlier words are due (`word_cards::revise_words`), the talk
//! goes on to them, up to three: "Now, two words from before. Do you remember
//! busy? What does it mean?" Each answer is judged as today's word's meaning
//! is, and kept on the talk (`WordTalk::cards`): known or close as known,
//! anything else as not yet, which brings it back tomorrow.
//!
//! Which word is on the card and which of its questions Ella asks is decided
//! here, never by the model, so the two always agree. The cloud's model
//! writes her words on each answer, and judges whether they knew the word
//! (`infrastructure::word_prompt`); without it, every line is one of the
//! fixed ones here, as on the phone. The laptop's own model is never asked,
//! so a word talk leaves everything it keeps ready for the next talk alone.
//!
//! The words come in six lists of a hundred, one for each level
//! (`shared/words.json`, Ella Mobile's). Each learner goes through theirs in
//! order, a new word on each day they play one: the word stays the same all
//! day, however often they play it, and a word they missed is still waiting
//! for them the next time. A learner who has had them all starts again with
//! the one they had longest ago.
//!
//! A learner who does not know, or whose answer Ella could not make out, gets
//! an example to follow, or the question again; the second time, Ella moves
//! on. Her own questions get no second try, and none follows an answer that
//! took one.

use std::{
    collections::{BTreeMap, HashSet},
    sync::OnceLock,
};

use serde::{Deserialize, Serialize};

use crate::domain::{Fix, Topic, TodayWord, WordRevising, WordShown};

/// The talk's topic, so it reads like any talk in the history: Ella Mobile's
/// `WORD_TOPIC`. No topic in the catalogue has its id, which stays Word of
/// the day's, so every word talk from before is still found by it.
pub const WORD_TOPIC_ID: &str = "word-of-the-day";

/// What the mode is called now that it is a new word, the earlier ones and
/// how far the learner is through their level's: on Home's card, the talk
/// and its recap, as on the phone for a learner shown the words to revise.
pub const WORD_BUILDER: &str = "Word builder";

/// What Ella asks as the talk opens, after a word with no clues.
pub const KNOW_ASK: &str = "Do you know what it means?";

/// What she asks a learner who says yes without saying what it means.
pub const EXPLAIN_ASK: &str = "Tell me what it means.";

/// What Ella asks after a clue to the word.
pub const GUESS_ASK: &str = "What do you think it means?";

/// What Ella asks of each word she revises, after its name.
pub const REVISE_ASK: &str = "What does it mean?";

/// What she says of a word revised and not known yet, after its example.
pub const AGAIN_TOMORROW: &str = "We'll try it again tomorrow.";

/// How Ella brings in the second clue.
pub const ANOTHER_CLUE: &str = "Here is another clue:";

/// The most a line of Ella's takes, in characters, as on the phone: her
/// words on an answer are cut to the sentences that leave her next line room.
pub const LINE_CHARS: usize = 110;

/// The level every learner starts at, whose list a level no list names gets:
/// Ella Mobile's `curriculum.START`.
const START_LEVEL: &str = "A2";

/// What Ella says before moving on from a question the learner could not answer.
const MOVE_ON: &str = "That's okay.";

/// Her line to a word from the learner once the talk is over.
const AFTER_END: &str = "Thank you! You can finish now.";

/// A longer answer that says it does not know on its way ("I don't know,
/// maybe because she loves us") is an answer.
const STUCK_MOST_WORDS: usize = 6;

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct WordQuestion {
    /// What Ella asks.
    pub ask: String,
    /// Ella's own answer, for a learner who does not know what to say.
    pub example: String,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct DayWord {
    pub word: String,
    /// What Ella says it means, a little more fully than a dictionary: "Brave
    /// means you do something hard or scary, even when you feel afraid."
    pub meaning: String,
    /// Her own example of the word in use, which she says after its meaning.
    pub example: String,
    /// The three questions, in the order Ella asks them; the last asks for a sentence.
    pub questions: Vec<WordQuestion>,
    /// Other ways the word is written or said, such as US spellings: "favorite".
    #[serde(default)]
    pub forms: Vec<String>,
    /// Heard only as it is written and in `forms`, never with the usual
    /// endings: for short words the endings make into others, as "I" into
    /// "is" and "on" into "ones".
    #[serde(default)]
    pub exact: bool,
    /// Two clues Ella gives before the meaning, so the learner can guess it:
    /// a situation that shows the word, then one of another kind.
    #[serde(default)]
    pub clues: Option<[String; 2]>,
}

/// One list of words, and the levels it is for.
#[derive(Debug, Deserialize)]
struct WordList {
    levels: Vec<String>,
    words: Vec<DayWord>,
}

/// Words that left a level's list, as `shared/words.json` keeps them.
#[derive(Debug, Deserialize)]
struct LeftWords {
    levels: Vec<String>,
    words: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Lists {
    lists: Vec<WordList>,
    /// Words no list gives any more, kept so that a talk begun on one can
    /// still be read and finished, and a word revised still has its meaning.
    #[serde(default)]
    retired: Vec<DayWord>,
    /// Words each level's list gave once and gives no more: a learner who
    /// had one keeps it among their level's words (`word_cards::level_words`).
    #[serde(default)]
    left: Vec<LeftWords>,
}

fn all() -> &'static Lists {
    static LISTS: OnceLock<Lists> = OnceLock::new();
    LISTS.get_or_init(|| {
        serde_json::from_str(include_str!("../../shared/words.json"))
            .expect("shared/words.json is checked in, and a test reads it")
    })
}

fn lists() -> &'static [WordList] {
    &all().lists
}

/// The topic a word talk is kept under: Word builder, as the mode now is.
/// Its id stays, which every word talk is found by.
pub fn topic() -> Topic {
    Topic {
        id: WORD_TOPIC_ID.into(),
        label: WORD_BUILDER.into(),
        kind: "vocab".into(),
        minutes: 2,
        meta: "WORD BUILDER · ~2 MIN".into(),
        blurb: "Learn a new word and revise the ones from before.".into(),
        opener: "Here is today's word.".into(),
    }
}

/// A word a talk revises, and the day the learner had it, `YYYY-MM-DD`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReviseWord {
    pub word: String,
    pub had: String,
}

/// Where a word talk is, as it is kept on the talk (`sessions.word_talk`), in
/// the shape the phone keeps it: Ella Mobile's field names.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WordTalk {
    /// The word on the card, which finds its entry in the lists.
    pub word: String,
    /// Where the talk is with the word's meaning.
    pub meaning: Meaning,
    /// Whether Ella opened on the word's first clue: fixed as the talk is
    /// planned, so a talk goes on as it began. Absent on a talk kept before
    /// words had clues, which opened without one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_clue: Option<bool>,
    /// Ella gave the word's second clue before telling it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub clued: bool,
    /// Which of its questions Ella asked last, from 0.
    pub question: usize,
    /// Her last line ended on a question of her own about their answer to
    /// that one, rather than on one of the word's.
    pub following: bool,
    /// The answers in a row that did not answer it.
    pub stuck: u32,
    /// Ella has asked the last question and heard its answer.
    pub done: bool,
    /// The questions whose answers, or the answer to her own question after
    /// one, used the word well, as Ella judged it, by index.
    pub used: Vec<usize>,
    /// The earlier words revised in this talk, each with its answer: true
    /// when they knew what it means, false when they did not yet. One Ella
    /// could not judge, as without the model, is left out, so it comes back.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub cards: BTreeMap<String, bool>,
    /// The earlier words revised in this talk whose answer nobody could judge,
    /// as without the cloud: in neither of `cards`, but answered, so the word
    /// waits its turn again rather than coming back first every day.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unjudged: Vec<String>,
    /// The earlier words this talk revises after today's word, at most
    /// three, fixed as the talk opens (`word_cards::revise_words`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub revise: Vec<ReviseWord>,
    /// Which of `revise` Ella is asking about, from 0: absent until today's
    /// word is done, and as many as there are once the last is answered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revising: Option<usize>,
    /// The learner said only that they know the word being revised: Ella has
    /// asked them to say what it means.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub revise_explain: bool,
}

/// Where a talk is with the word's meaning: Ella has asked whether they know
/// it, or with its first clue what they think it means (`Ask`); after a bare
/// yes to say what it means (`Explain`); has given its second clue (`Clue`);
/// or has told it and asked her first question (`Told`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Meaning {
    Ask,
    Explain,
    Clue,
    Told,
}

/// What Ella made of an answer to whether they know the word: they said what
/// it means (`Right`), part of it (`Close`), another meaning (`Wrong`), only
/// that they know it (`Yes`), that they do not (`No`), or she could not make
/// it out (`Unclear`); `Said` is a meaning nobody judged, without the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Knew {
    Right,
    Close,
    Wrong,
    Yes,
    No,
    Unclear,
    Said,
}

impl Knew {
    /// The model's word for it; `Said` is never the model's.
    pub fn from_model(word: &str) -> Option<Self> {
        Some(match word {
            "right" => Self::Right,
            "close" => Self::Close,
            "wrong" => Self::Wrong,
            "yes" => Self::Yes,
            "no" => Self::No,
            "unclear" => Self::Unclear,
            _ => return None,
        })
    }

    /// How Ella starts the line that tells them the meaning.
    fn opening(self) -> &'static str {
        match self {
            Self::Right => "Yes, exactly!",
            Self::Close => "Close!",
            Self::Wrong => "Not quite!",
            Self::Said => "Thank you!",
            Self::Yes | Self::No | Self::Unclear => "No problem!",
        }
    }

    /// How Ella starts the line with the second clue, by what they guessed:
    /// none for a guess that needs no other clue.
    fn clue_lead(self) -> Option<&'static str> {
        match self {
            Self::Wrong => Some("Not quite!"),
            Self::No | Self::Unclear | Self::Yes => Some("No problem!"),
            Self::Right | Self::Close | Self::Said => None,
        }
    }

    /// How Ella begins her line on a revised word's answer.
    fn revise_lead(self) -> &'static str {
        match self {
            Self::Right => "Yes!",
            Self::Close => "Close!",
            Self::Wrong => "Not quite.",
            Self::No | Self::Unclear | Self::Yes => "That's okay.",
            Self::Said => "Thank you!",
        }
    }
}

/// What Ella's words on an answer lead into: a question of her own about it
/// (`Follow`), the word's next question (`Next`), or the end of the talk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordStep {
    Follow,
    Next,
    End,
}

/// A learner's answer, and what Ella made of it when the model judged it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WordAnswer {
    pub said: String,
    /// The model could not tell what they meant.
    pub unclear: bool,
    /// Whether they used the word well; `None` when no model judged it.
    pub used: Option<bool>,
    /// Her question of her own about it, when the model wrote one.
    pub ask: Option<String>,
}

/// What a learner's answer does to the talk, and what Ella says because of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WordMove {
    /// They did not know: an example to follow; or Ella could not make out
    /// their answer (`unclear`): the question again.
    Again { question: WordQuestion, unclear: bool },
    /// Her own question about their answer, before the word's next.
    Follow { ask: String },
    /// The next question; `missed` after a second answer that did not answer the last.
    Ask { question: WordQuestion, missed: bool },
    /// The last question is answered: with this answer (`now`), or before it.
    End { missed: bool, now: bool, used: Option<bool> },
    /// The last question is answered with this answer, and the talk goes on
    /// to revise earlier words: Ella asks about `word`, the first of `count`.
    Revise { missed: bool, used: Option<bool>, word: String, count: usize },
}

/// The list for a learner at `level`: a level no list names gets the list
/// of the level every learner starts at.
fn list_for(level: &str) -> &'static WordList {
    let lists = lists();
    lists
        .iter()
        .find(|list| list.levels.iter().any(|known| known == level))
        .or_else(|| lists.iter().find(|list| list.levels.iter().any(|known| known == START_LEVEL)))
        .unwrap_or(&lists[0])
}

/// The list of words for a learner at `level`.
pub fn words_for(level: &str) -> &'static [DayWord] {
    &list_for(level).words
}

/// A word's entry, whichever list it is in, or one since retired.
pub fn day_word(word: &str) -> Option<&'static DayWord> {
    lists()
        .iter()
        .flat_map(|list| &list.words)
        .chain(&all().retired)
        .find(|entry| entry.word == word)
}

/// The laptop's own Word of the day lists before Word builder, three of
/// fifteen, each for a pair of levels. A learner may have had any of them,
/// and Ella Mobile's `left` names only the words its own lists dropped.
const DESKTOP_BEFORE: &[(&[&str], &[&str])] = &[
    (
        &["A0", "A1"],
        &[
            "happy", "hungry", "tired", "favourite", "busy", "early", "cold", "cook", "clean", "noisy", "healthy",
            "help", "delicious", "careful", "late",
        ],
    ),
    (
        &["A2", "B1"],
        &[
            "brave", "patient", "crowded", "celebrate", "borrow", "proud", "nervous", "comfortable", "improve",
            "decide", "expensive", "habit", "surprise", "advice", "confident",
        ],
    ),
    (
        &["B2", "C1"],
        &[
            "resilient", "nostalgic", "meticulous", "persuade", "compromise", "ambitious", "procrastinate",
            "inevitable", "empathy", "versatile", "candid", "thrive", "setback", "perspective", "hectic",
        ],
    ),
];

/// The words that left the list for `level` and are not back in it: Ella
/// Mobile's, and the laptop's own from before Word builder (`DESKTOP_BEFORE`).
pub fn left_words(level: &str) -> Vec<&'static str> {
    let list: HashSet<&str> = words_for(level).iter().map(|entry| entry.word.as_str()).collect();
    let mut seen = HashSet::new();
    all()
        .left
        .iter()
        .filter(|left| left.levels.iter().any(|known| known == level))
        .flat_map(|left| left.words.iter().map(String::as_str))
        .chain(
            DESKTOP_BEFORE
                .iter()
                .filter(|(levels, _)| levels.contains(&level))
                .flat_map(|(_, words)| words.iter().copied()),
        )
        .filter(|word| !list.contains(word) && seen.insert(*word))
        .collect()
}

/// Whether `word` is one no list gives any more.
pub fn is_retired(word: &str) -> bool {
    lists().iter().all(|list| list.words.iter().all(|entry| entry.word != word))
        && all().retired.iter().any(|entry| entry.word == word)
}

/// Today's talk for a learner at `level`: the first word of their list they
/// have not played on an earlier day, or once they have had every one, the
/// one they had longest ago. `before` is what their earlier days' word talks
/// kept, oldest first (`Database::words_before`).
pub fn plan_word(level: &str, before: &[String]) -> WordTalk {
    let words = words_for(level);
    let played: Vec<Option<String>> = before
        .iter()
        .map(|kept| read_word_talk(kept).map(|talk| talk.word))
        .collect();
    let last_played = |word: &str| played.iter().rposition(|played| played.as_deref() == Some(word));
    let next = words
        .iter()
        .find(|entry| last_played(&entry.word).is_none())
        // Every one played: the one whose last talk is the oldest.
        .or_else(|| words.iter().min_by_key(|entry| last_played(&entry.word)))
        .expect("every list has words");
    fresh_talk(next)
}

/// A talk on `entry` as it opens, before anything is said.
pub fn fresh_talk(entry: &DayWord) -> WordTalk {
    WordTalk {
        word: entry.word.clone(),
        meaning: Meaning::Ask,
        first_clue: Some(entry.clues.is_some()),
        clued: false,
        question: 0,
        following: false,
        stuck: 0,
        done: false,
        used: Vec::new(),
        cards: BTreeMap::new(),
        unjudged: Vec::new(),
        revise: Vec::new(),
        revising: None,
        revise_explain: false,
    }
}

impl WordTalk {
    /// The word on the card. A talk is only ever planned on a word in the lists.
    pub fn entry(&self) -> &'static DayWord {
        day_word(&self.word).unwrap_or_else(|| &words_for("")[0])
    }

    /// Whether Ella opened on the word's first clue, as she does for a word
    /// with clues; a talk kept before words had clues opened without one.
    pub fn opens_on_clue(&self) -> bool {
        self.first_clue.unwrap_or(false)
    }

    /// The clues this talk plays its word with: none for a talk that opened
    /// without one.
    fn clues(&self) -> Option<&'static [String; 2]> {
        self.opens_on_clue().then(|| self.entry().clues.as_ref()).flatten()
    }

    /// The clues Ella has given: the first as it opens, both once she has
    /// given the second; none for a talk that opened without one. The model
    /// that judges a guess reads them.
    pub fn clues_given(&self) -> Vec<String> {
        let Some(clues) = self.clues() else { return Vec::new() };
        if self.meaning == Meaning::Clue || (self.meaning == Meaning::Told && self.clued) {
            clues.to_vec()
        } else {
            vec![clues[0].clone()]
        }
    }

    /// The word on the card, as the window shows it: today's word, or while
    /// Ella revises, the word she is asking about, with where she is in them
    /// and the row of today's words under it.
    pub fn shown(&self) -> WordShown {
        let Some(at) = self.revising.filter(|_| !self.revise.is_empty()) else {
            return self.shown_today();
        };
        let today = self.today_row();
        // Revising: the card shows the word asked about, and stays on the
        // last once they are all answered.
        let at = at.min(self.revise.len() - 1);
        let shown = &self.revise[at];
        let entry = day_word(&shown.word);
        WordShown {
            text: shown.word.clone(),
            meaning: entry.map(|entry| entry.meaning.clone()).unwrap_or_default(),
            forms: entry.map(forms_of).unwrap_or_else(|| vec![comparable(&shown.word)]),
            revising: Some(WordRevising { at: at + 1, of: self.revise.len(), had: shown.had.clone() }),
            today,
        }
    }

    /// Today's new word on the card, whatever the talk revised after it: what
    /// its recap names as the word to use today.
    pub fn shown_today(&self) -> WordShown {
        let entry = self.entry();
        WordShown {
            text: entry.word.clone(),
            meaning: entry.meaning.clone(),
            forms: forms_of(entry),
            revising: None,
            today: self.today_row(),
        }
    }

    /// Where a talk with words to revise is with each of today's words: the
    /// new word `now` until its last question is answered, then `done`; each
    /// word to revise `next` until Ella asks it, `now` while she does, then
    /// `knew`, `again` (not yet), or `done` when she could not judge it. None
    /// for a talk with nothing to revise.
    fn today_row(&self) -> Vec<TodayWord> {
        if self.revise.is_empty() {
            return Vec::new();
        }
        let mut row = vec![TodayWord {
            text: self.word.clone(),
            new: true,
            state: if self.done { "done" } else { "now" }.into(),
        }];
        for (index, revised) in self.revise.iter().enumerate() {
            let state = match self.revising {
                None => "next",
                Some(at) if index > at => "next",
                Some(at) if index == at && at < self.revise.len() => "now",
                Some(_) => match self.cards.get(&revised.word) {
                    Some(true) => "knew",
                    Some(false) => "again",
                    None => "done",
                },
            };
            row.push(TodayWord { text: revised.word.clone(), new: false, state: state.into() });
        }
        row
    }

    /// The word's question after the one Ella asked last; `None` after the last.
    pub fn next_question(&self) -> Option<&'static WordQuestion> {
        self.entry().questions.get(self.question + 1)
    }

    /// What Ella asked last, to ask again: about the word she is revising,
    /// whether they know the word or what they guess it means, or her question.
    pub fn current_ask(&self) -> String {
        if let Some(revised) = self.revising_now() {
            return if self.revise_explain {
                EXPLAIN_ASK.into()
            } else {
                format!("What does {} mean?", revised.word)
            };
        }
        match self.meaning {
            Meaning::Clue => GUESS_ASK.into(),
            Meaning::Ask if self.clues().is_some() => GUESS_ASK.into(),
            Meaning::Ask => KNOW_ASK.into(),
            Meaning::Explain => EXPLAIN_ASK.into(),
            Meaning::Told => self.entry().questions[self.question].ask.clone(),
        }
    }

    /// What comes after the learner's answer to Ella's last line. She asks one
    /// question of her own about the answer to the word's first question, so
    /// the talk is a conversation and not a quiz; but none about an answer that
    /// took an example or a second try, so a learner who finds it hard is not
    /// kept on it. With whether they know it asked first, the talk stays
    /// about five answers.
    pub fn step(&self) -> WordStep {
        if self.done || self.question + 1 >= self.entry().questions.len() {
            return WordStep::End;
        }
        if self.question > 0 || self.following || self.stuck > 0 {
            WordStep::Next
        } else {
            WordStep::Follow
        }
    }

    /// The word Ella is revising now; `None` before the revise part and once
    /// it is over.
    pub fn revising_now(&self) -> Option<&ReviseWord> {
        self.revising.and_then(|at| self.revise.get(at))
    }

    /// Whether there is nothing left to say: the word's last question is
    /// answered and every word to revise after it has been asked. The talk
    /// closes then.
    pub fn finished(&self) -> bool {
        self.done && (self.revise.is_empty() || self.revising.is_some_and(|at| at >= self.revise.len()))
    }
}

/// "one word", "two words", "three words": how many she revises, as she says it.
fn count_of(count: usize) -> String {
    match count {
        0 => "no words".into(),
        1 => "one word".into(),
        2 => "two words".into(),
        3 => "three words".into(),
        _ => format!("{count} words"),
    }
}

/// Ella's first line: hello, today's word, and whether they know what it
/// means; or, for a word with clues, its first clue and what they think it
/// means. `name` is the learner's first.
pub fn opening_line(talk: &WordTalk, name: &str) -> String {
    let hello = if name.is_empty() { "Hi!".to_owned() } else { format!("Hi {name}!") };
    let word = format!("Today's word is {}.", talk.entry().word);
    match talk.clues() {
        Some(clues) => sentences(&[&hello, &word, &clues[0], GUESS_ASK]),
        None => sentences(&[&hello, &word, KNOW_ASK]),
    }
}

/// Moves a talk still on the word's meaning on by an answer Ella made `knew`
/// of: a first bare yes gets `EXPLAIN_ASK`; for a word with clues, a wrong
/// guess or none gets the second clue, once; anything else her line that
/// tells them the meaning and asks her first question. A second yes with no
/// meaning hears the next clue or the meaning, so nobody is asked twice.
pub fn after_knowing(talk: &WordTalk, knew: Knew) -> (WordTalk, String) {
    if knew == Knew::Yes && talk.meaning == Meaning::Ask {
        let next = WordTalk { meaning: Meaning::Explain, ..talk.clone() };
        return (next, sentences(&["Great!", EXPLAIN_ASK]));
    }
    if let (Some(clues), Some(lead)) = (talk.clues(), knew.clue_lead()) {
        if talk.meaning != Meaning::Clue {
            let next = WordTalk { meaning: Meaning::Clue, ..talk.clone() };
            return (next, sentences(&[lead, ANOTHER_CLUE, &clues[1], GUESS_ASK]));
        }
    }
    let next = WordTalk {
        clued: talk.clued || talk.meaning == Meaning::Clue,
        meaning: Meaning::Told,
        ..talk.clone()
    };
    (next, told_line(talk.entry(), knew))
}

/// Ella's line once she has heard whether they know the word: a few words on
/// what they said, what it means, her example of it ("For example: ...")
/// unless they knew it, and her first question.
pub fn told_line(entry: &DayWord, knew: Knew) -> String {
    let example = if knew == Knew::Right {
        String::new()
    } else {
        format!("For example: {}", entry.example)
    };
    sentences(&[knew.opening(), &entry.meaning, &example, &entry.questions[0].ask])
}

/// What Ella makes of an answer to whether they know the word without the
/// model: one that says they do not know is `No`, a bare yes is `Yes`, a bare
/// no is `No`, and anything else a meaning she cannot judge (`Said`).
pub fn scripted_knowing(said: &str) -> Knew {
    if stuck_on(said) {
        return Knew::No;
    }
    let words = comparable(said);
    if BARE_YES.contains(&words.as_str()) {
        Knew::Yes
    } else if BARE_NO.contains(&words.as_str()) {
        Knew::No
    } else {
        Knew::Said
    }
}

const BARE_YES: &[&str] = &[
    "yes", "yeah", "yep", "yup", "yes yes", "haan", "han", "ha", "ji", "ji haan", "ok", "okay", "sure",
    "of course", "i know", "i know it", "yes i know", "yes i know it", "yes i do",
];
const BARE_NO: &[&str] = &["no", "nope", "nah", "nahi", "nahin", "na", "no i dont", "no i do not"];

/// Moves the talk on by one answer to Ella's last line. An answer once the
/// talk is done changes nothing: Ella reacts, and the talk has closed.
pub fn after_answer(talk: &WordTalk, answer: &WordAnswer) -> (WordTalk, WordMove) {
    let entry = talk.entry();
    let asked = &entry.questions[talk.question];
    if talk.done {
        return (talk.clone(), WordMove::End { missed: false, now: false, used: None });
    }
    // One that holds the word was made out, whatever the model said; and it
    // is no "I don't know", though it says one, when the model heard it use
    // the word: "No, I'm not sure." uses sure. Without its word on it, "I
    // don't know" on the day of I is still not knowing.
    let holds = holds_word(&answer.said, entry);
    let stuck = stuck_on(&answer.said) && (!holds || answer.used != Some(true));
    let unclear = answer.unclear && !stuck && !holds;
    let missed = stuck || unclear;
    // One of the word's questions gets a second try; one of her own does not.
    if missed && talk.stuck == 0 && !talk.following {
        let next = WordTalk { stuck: 1, ..talk.clone() };
        return (next, WordMove::Again { question: asked.clone(), unclear });
    }
    // Without the model's word on it, an answer holding the word used it.
    let used_it = !missed && answer.used.unwrap_or(holds);
    let mut used = talk.used.clone();
    if used_it && !used.contains(&talk.question) {
        used.push(talk.question);
    }
    // Her own question about it, where one comes and the model wrote it; else
    // she goes straight on to the next of the word's.
    if let Some(ask) = answer.ask.as_ref().filter(|ask| !missed && !ask.is_empty()) {
        if talk.step() == WordStep::Follow {
            let next = WordTalk { following: true, used, ..talk.clone() };
            return (next, WordMove::Follow { ask: ask.clone() });
        }
    }
    if talk.question + 1 < entry.questions.len() {
        let next = WordTalk {
            question: talk.question + 1,
            following: false,
            stuck: 0,
            used,
            ..talk.clone()
        };
        let question = entry.questions[next.question].clone();
        return (next, WordMove::Ask { question, missed });
    }
    let done = WordTalk {
        following: false,
        stuck: 0,
        done: true,
        used,
        ..talk.clone()
    };
    // Earlier words to revise: the talk goes on to them.
    if let Some(first) = talk.revise.first() {
        let count = talk.revise.len();
        let word = first.word.clone();
        let next = WordTalk { revising: Some(0), ..done };
        return (next, WordMove::Revise { missed, used: Some(used_it), word, count });
    }
    (done, WordMove::End { missed, now: true, used: Some(used_it) })
}

/// Ella's line after `reaction`, her words on the learner's answer: an
/// example to follow or the question again, her own question about it, the
/// word's next question, the first word to revise, or the end of the talk,
/// where she praises the learner by `name` and leaves them the word to use today.
pub fn move_line(step: &WordMove, reaction: &str, entry: &DayWord, name: &str) -> String {
    // Only for a sentence that used the word: "I saw his patient" is not
    // today's patient, and was praised as if it were.
    let praise = |missed: bool, used: Option<bool>| match (missed, used) {
        (false, Some(true) | None) if name.is_empty() => "Well done!".to_owned(),
        (false, Some(true) | None) => format!("Well done, {name}!"),
        _ => String::new(),
    };
    match step {
        WordMove::Again { question, unclear: true } => format!("Sorry, I didn't catch that. {}", question.ask),
        WordMove::Again { question, unclear: false } => format!("For example: {} Now you try!", question.example),
        WordMove::Follow { ask } => fitted(reaction, ask),
        WordMove::Ask { question, missed } => fitted(if *missed { MOVE_ON } else { reaction }, &question.ask),
        // As at the end, her praise for a sentence that used the word; then,
        // in place of the word to use today, the revise begins.
        WordMove::Revise { missed, used, word, count } => fitted(
            if *missed { MOVE_ON } else { reaction },
            &sentences(&[
                &praise(*missed, *used),
                &format!("Now, {} from before.", count_of(*count)),
                &format!("Do you remember {word}?"),
                REVISE_ASK,
            ]),
        ),
        // Once the talk is over, a word more from the learner gets a short
        // line, not her goodbye again.
        WordMove::End { now: false, .. } => AFTER_END.to_owned(),
        WordMove::End { missed, used, .. } => fitted(
            if *missed { MOVE_ON } else { reaction },
            &sentences(&[&praise(*missed, *used), &format!("Try to use {} today.", entry.word)]),
        ),
    }
}

/// Moves a talk that is revising earlier words on by an answer to "What does
/// it mean?" Ella made `knew` of, scripted, with no model writing: her few
/// words on it and the word's meaning; for one not known yet, an example and
/// that it comes back tomorrow; then the next word, or after the last her
/// praise, when the talk is finished (the third of what it returns).
///
/// Known or close is kept as known; wrong, not known or not made out, as not
/// yet. A first bare yes is asked to say what it means; a second is taken for
/// not knowing. An answer Ella could not judge, as without the model, is
/// thanked and told, and kept as neither, in `unjudged`: the word comes back,
/// after the others waiting.
pub fn after_revising(talk: &WordTalk, knew: Knew, name: &str) -> (WordTalk, String, bool) {
    let at = talk.revising.unwrap_or(0);
    let current = talk.revise.get(at);
    if knew == Knew::Yes && !talk.revise_explain {
        let next = WordTalk { revise_explain: true, ..talk.clone() };
        return (next, sentences(&["Great!", EXPLAIN_ASK]), false);
    }
    let verdict = if knew == Knew::Yes { Knew::No } else { knew };
    let known = match verdict {
        Knew::Right | Knew::Close => Some(true),
        Knew::Said => None,
        _ => Some(false),
    };
    let entry = current.and_then(|revised| day_word(&revised.word));
    let told = match (entry, known) {
        (None, _) => String::new(),
        (Some(entry), Some(false)) => sentences(&[
            verdict.revise_lead(),
            &entry.meaning,
            &format!("For example: {}", entry.example),
            AGAIN_TOMORROW,
        ]),
        (Some(entry), _) => sentences(&[verdict.revise_lead(), &entry.meaning]),
    };
    let mut cards = talk.cards.clone();
    let mut unjudged = talk.unjudged.clone();
    match (known, current) {
        (Some(known), Some(current)) => {
            cards.insert(current.word.clone(), known);
        }
        (None, Some(current)) if !unjudged.contains(&current.word) => unjudged.push(current.word.clone()),
        _ => {}
    }
    let moved = WordTalk { cards, unjudged, revising: Some(at + 1), revise_explain: false, ..talk.clone() };
    if let Some(next) = talk.revise.get(at + 1) {
        let lead = if at + 1 == talk.revise.len() - 1 {
            format!("Last one: {}.", next.word)
        } else {
            format!("Next, {}.", next.word)
        };
        return (moved, sentences(&[&told, &lead, REVISE_ASK]), false);
    }
    let praise = if name.is_empty() { "Great revising!".to_owned() } else { format!("Great revising, {name}!") };
    (moved, sentences(&[&told, &praise]), true)
}

/// Her `words` and `then` as one line, her words cut to the sentences that
/// leave `then` room in `LINE_CHARS`; the first always stays.
fn fitted(words: &str, then: &str) -> String {
    let all = sentences_of(words);
    let mut kept = all.first().cloned().unwrap_or_default();
    for sentence in all.iter().skip(1) {
        if sentences(&[&kept, sentence, then]).chars().count() > LINE_CHARS {
            break;
        }
        kept = sentences(&[&kept, sentence]);
    }
    sentences(&[&kept, then])
}

/// Ella's few words on an answer without the model: that they used the word,
/// when they did, and otherwise only her thanks, never praise for an answer
/// she cannot judge. At the `End` step, nothing: her praise for the whole
/// talk follows, and thanks before it would only crowd it.
pub fn scripted_reaction(entry: &DayWord, said: &str, step: WordStep) -> String {
    if holds_word(said, entry) {
        format!("You used {}!", entry.word)
    } else if step == WordStep::End {
        String::new()
    } else {
        "Thank you!".to_owned()
    }
}

/// What went well in a word talk, for its recap: that they used the word,
/// in a sentence of their own when the last answer did, and then what went
/// well in any talk (`notes::went_well`); two at most.
pub fn went_well(talk: &WordTalk, answers: &[&str]) -> Vec<String> {
    let last = talk.entry().questions.len() - 1;
    let mut lines = Vec::new();
    if talk.used.contains(&last) {
        lines.push(format!("Used {} in your own sentence", talk.word));
    } else if !talk.used.is_empty() {
        lines.push(format!("Used {} in your answers", talk.word));
    }
    lines.extend(crate::notes::went_well(answers, None));
    lines.truncate(2);
    lines
}

/// Whether `fix` only puts the word where the app heard another, as when it
/// wrote brief for brave: that is never the learner's mistake to fix. Not
/// for a small word a grammar fix adds or swaps in (my, I, be, on, could):
/// "Name is Asha" to "My name is Asha" is the learner's.
pub fn misheard_word(fix: &Fix, entry: &DayWord) -> bool {
    !ella_prompts::notes::is_small_word(&comparable(&entry.word))
        && holds_word(&fix.better, entry)
        && !holds_word(&fix.said, entry)
}

/// Whether `fix` only puts today's word, or one `talk` revised, where the app
/// heard another (`misheard_word`).
pub fn misheard_in(fix: &Fix, talk: &WordTalk) -> bool {
    std::iter::once(talk.entry())
        .chain(talk.revise.iter().filter_map(|revised| day_word(&revised.word)))
        .any(|entry| misheard_word(fix, entry))
}

/// Whether `said` says the learner does not know, and no more.
pub fn stuck_on(said: &str) -> bool {
    is_stuck(said) && said.split_whitespace().count() <= STUCK_MOST_WORDS
}

/// Whether `said` says only that the learner does not know, or nothing at
/// all: Ella Mobile's `pictures.isStuck`.
pub fn is_stuck(said: &str) -> bool {
    let words = comparable(said);
    if words.is_empty() || STUCK_ALONE.contains(&words.as_str()) {
        return true;
    }
    let words: Vec<&str> = words.split(' ').collect();
    let any = |options: &[&str], word: &str| options.contains(&word);
    let nahi = |word: &str| any(&["nah", "nahi", "nahn", "nahin"], word);
    let knowing = |word: &str| any(&["pata", "maloom", "malum", "maalum"], word);
    (0..words.len()).any(|at| {
        let rest = &words[at..];
        let starts = |phrase: &[&str]| rest.starts_with(phrase);
        starts(&["dont", "know"])
            || starts(&["do", "not", "know"])
            || starts(&["didnt", "know"])
            || starts(&["did", "not", "know"])
            || starts(&["dunno"])
            || starts(&["no", "idea"])
            || starts(&["not", "sure"])
            // "pata nahi", "pata hi nahin", and "nahi pata".
            || (knowing(rest[0]) && rest.get(1).is_some_and(|next| nahi(next)))
            || (knowing(rest[0]) && rest.get(1) == Some(&"hi") && rest.get(2).is_some_and(|next| nahi(next)))
            || (nahi(rest[0]) && rest.get(1).is_some_and(|next| knowing(next)))
    })
}

/// Whether `said` is a bare "I don't know": nothing at all, a word that says
/// nothing on its own ([`STUCK_ALONE`]), or exactly one of [`STUCK_PHRASES`].
/// Only such an answer is left unheard by the model: "Don't know, I want to
/// die" says more, and the model can hear a concern in it.
pub fn only_stuck(said: &str) -> bool {
    let heard = comparable(said);
    heard.is_empty() || STUCK_ALONE.contains(&heard.as_str()) || STUCK_PHRASES.contains(&heard.as_str())
}

/// The ways of saying only "I don't know", as [`comparable`] writes them.
const STUCK_PHRASES: &[&str] = &[
    "dont know", "i dont know", "do not know", "i do not know", "didnt know", "i didnt know", "did not know",
    "i did not know", "dunno", "i dunno", "no idea", "i have no idea", "not sure", "im not sure", "i am not sure",
    "no i dont know", "no i do not know", "i dont know it", "i dont know this word", "i dont know the word",
    "i dont know what it means", "i dont know the meaning", "pata nahi", "pata nahin", "nahi pata", "nahin pata",
    "mujhe nahi pata", "mujhe nahin pata", "mujhe pata nahi", "mujhe pata nahin", "pata hi nahi", "pata hi nahin",
    "maloom nahi", "nahi maloom", "malum nahi", "nahi malum",
];

/// Answers that say nothing on their own.
const STUCK_ALONE: &[&str] = &[
    "hmm", "hm", "umm", "um", "uh", "er", "ah", "what", "sorry", "pardon", "help", "i cant", "i cannot", "pass",
    "skip",
];

/// Whether `said` holds the word in one of its everyday forms: brave, braver,
/// bravely; happy, happier, happily; decide, decided, deciding; and any the
/// entry lists of its own. A phrase, "thank you", is heard as its words in a row.
/// "I'm" and "you're" are heard as I and you, too: a contraction is said in
/// full as well as written.
pub fn holds_word(said: &str, entry: &DayWord) -> bool {
    let forms = forms_of(entry);
    [comparable(said), comparable(&in_full(said))].iter().any(|heard| {
        let text = format!(" {heard} ");
        let words: HashSet<&str> = heard.split(' ').collect();
        forms.iter().any(|form| {
            if form.contains(' ') {
                text.contains(&format!(" {form} "))
            } else {
                words.contains(form.as_str())
            }
        })
    })
}

/// `said` with its everyday contractions said in full: "I'm" as "I am",
/// "can't" as "can not", "won't" as "will not", "you're" as "you are".
fn in_full(said: &str) -> String {
    const ENDINGS: &[(&str, &str)] = &[
        ("n't", " not"), ("'m", " am"), ("'re", " are"), ("'ve", " have"), ("'ll", " will"), ("'d", " would"),
        ("'s", " is"),
    ];
    // Only these take 's for is: after a name or a thing it is theirs ("My
    // sister's bag").
    const IS_AFTER: &[&str] = &["he", "she", "it", "that", "this", "there", "here", "what", "who"];
    let said = said.replace(['\u{2019}', '\u{2018}'], "'");
    let words: Vec<&str> = said.split(' ').collect();
    words
        .iter()
        .enumerate()
        .map(|(at, word)| {
            // The word without the stops after it, which stay where they were.
            let bare = word.trim_end_matches(|character: char| !character.is_alphanumeric());
            let (bare, after) = word.split_at(bare.len());
            let lower = bare.to_lowercase();
            // "I'd been" is "I had been", not "I would".
            let been = words.get(at + 1).is_some_and(|next| next.to_lowercase().starts_with("been"));
            let full = match lower.as_str() {
                "can't" => Some("can not".to_owned()),
                "won't" => Some("will not".to_owned()),
                "shan't" => Some("shall not".to_owned()),
                _ => ENDINGS.iter().find_map(|(ending, full)| {
                    let stem = lower.strip_suffix(ending).filter(|stem| !stem.is_empty())?;
                    match *ending {
                        "'s" if !IS_AFTER.contains(&stem) => None,
                        "'d" if been => Some(format!("{stem} had")),
                        _ => Some(format!("{stem}{full}")),
                    }
                }),
            };
            full.map_or_else(|| (*word).to_owned(), |full| format!("{full}{after}"))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// What the endings below make of a word that is another word, never it in
/// use: "business" is not busy, nor "lately" late, "patients" patient, or
/// "cooker" cook; and the rest Ella Mobile found by reading every word's forms
/// against an English word list. A word that is one of them, as business is,
/// is still heard as itself.
const NOT_FORMS: &[&str] = &[
    "business", "lately", "later", "patients", "cooker", "cookers", "friendly", "likely", "singly", "shortly",
    "shorts", "goods", "goodly", "namely", "highly", "lowly", "housing", "homely", "homer", "worldly", "longing",
    "finery", "gamely", "comely", "moneyed", "middling", "secreted", "secreting", "refinery", "severed",
    "severing", "transformer", "adapter", "regarding", "examination", "reminder", "singed", "drawer", "lovely",
    "likeness", "jumper", "sleeper", "closely", "closeness", "closer", "closest", "daily", "nightly",
    "placation", "finely", "hotly", "wined", "wining", "highness", "practically", "essentially", "declination",
    "vitals",
];

/// The word's forms, as `comparable` has them: Ella Mobile's `formsOf`.
pub fn forms_of(entry: &DayWord) -> Vec<String> {
    let word = comparable(&entry.word);
    let mut forms = vec![word.clone()];
    forms.extend(entry.forms.iter().map(|form| comparable(form)));
    if !entry.exact && !word.contains(' ') {
        for ending in ["s", "ed", "er", "est", "ing", "ly", "ness"] {
            forms.push(format!("{word}{ending}"));
        }
        // Only where English adds them, so none makes another word: "es"
        // after a hiss or an o (watches, goes), and "d", "r" and "st" after
        // an e (lived, safer, safest).
        if ["s", "x", "z", "ch", "sh", "o"].iter().any(|end| word.ends_with(end)) {
            forms.push(format!("{word}es"));
        }
        if word.ends_with('e') {
            for ending in ["d", "r", "st"] {
                forms.push(format!("{word}{ending}"));
            }
        }
        // happy: happier, happiest, happily, happiness, happied.
        if let Some(stem) = word.strip_suffix('y') {
            for ending in ["ier", "iest", "ily", "iness", "ied", "ies"] {
                forms.push(format!("{stem}{ending}"));
            }
        }
        // decide: deciding; brave: bravery.
        if let Some(stem) = word.strip_suffix('e') {
            for ending in ["ing", "ery", "ation"] {
                forms.push(format!("{stem}{ending}"));
            }
        }
        // realistic: realistically; gentle: gently; hypothesis: hypotheses.
        if word.ends_with("ic") {
            forms.push(format!("{word}ally"));
        }
        if let Some(stem) = word.strip_suffix("le") {
            if stem.chars().last().is_some_and(|last| !"aeiou".contains(last)) {
                forms.push(format!("{stem}ly"));
            }
        }
        if let Some(stem) = word.strip_suffix("sis") {
            forms.push(format!("{stem}ses"));
        }
    }
    let mut seen = HashSet::new();
    forms
        .into_iter()
        .filter(|form| (*form == word || !NOT_FORMS.contains(&form.as_str())) && seen.insert(form.clone()))
        .collect()
}

/// A kept talk's state, or `None` if what is kept is not one. Read leniently,
/// field by field, so a talk kept by an older version reads as it was.
pub fn read_word_talk(kept: &str) -> Option<WordTalk> {
    use serde_json::Value;
    let value: Value = serde_json::from_str(kept).ok()?;
    let word = value.get("word")?.as_str()?.to_owned();
    let question = usize::try_from(value.get("question")?.as_u64()?).ok()?;
    let meaning = match value.get("meaning").and_then(Value::as_str) {
        Some("ask") => Meaning::Ask,
        Some("explain") => Meaning::Explain,
        Some("clue") => Meaning::Clue,
        _ => Meaning::Told,
    };
    let flag = |key: &str| value.get(key).and_then(Value::as_bool) == Some(true);
    let cards: BTreeMap<String, bool> = value
        .get("cards")
        .and_then(Value::as_object)
        .map(|cards| {
            cards
                .iter()
                .filter(|(word, _)| !word.is_empty())
                .filter_map(|(word, knew)| knew.as_bool().map(|knew| (word.clone(), knew)))
                .collect()
        })
        .unwrap_or_default();
    let revise: Vec<ReviseWord> = value
        .get("revise")
        .and_then(Value::as_array)
        .map(|revise| {
            revise
                .iter()
                .filter_map(|item| {
                    let word = item.get("word")?.as_str().filter(|word| !word.is_empty())?;
                    let had = item.get("had")?.as_str().filter(|had| is_day(had))?;
                    Some(ReviseWord { word: word.into(), had: had.into() })
                })
                .collect()
        })
        .unwrap_or_default();
    let revising = (!revise.is_empty())
        .then(|| value.get("revising").and_then(Value::as_u64))
        .flatten()
        .and_then(|at| usize::try_from(at).ok())
        .filter(|at| *at <= revise.len());
    Some(WordTalk {
        word,
        meaning,
        first_clue: value.get("firstClue").and_then(Value::as_bool),
        clued: flag("clued"),
        question,
        following: flag("following"),
        stuck: value
            .get("stuck")
            .and_then(Value::as_u64)
            .and_then(|stuck| u32::try_from(stuck).ok())
            .unwrap_or(0),
        done: flag("done"),
        used: value
            .get("used")
            .and_then(Value::as_array)
            .map(|used| {
                used.iter()
                    .filter_map(Value::as_u64)
                    .filter_map(|index| usize::try_from(index).ok())
                    .collect()
            })
            .unwrap_or_default(),
        cards,
        unjudged: value
            .get("unjudged")
            .and_then(Value::as_array)
            .map(|words| {
                words.iter()
                    .filter_map(Value::as_str)
                    .filter(|word| !word.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
        revise_explain: revising.is_some() && flag("reviseExplain"),
        revise,
        revising,
    })
}

/// Whether `text` is a day as `YYYY-MM-DD`.
fn is_day(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(at, byte)| match at {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

/// A talk's state as it is kept.
pub fn keep(talk: &WordTalk) -> String {
    serde_json::to_string(talk).expect("a word talk is plain data")
}

/// Words as an answer and the word can be compared: case, apostrophes and
/// other punctuation aside, and the repeated letters of a filler ("hmmm").
pub fn comparable(text: &str) -> String {
    text.chars()
        .filter(|character| !matches!(character, '\u{200b}'..='\u{200f}' | '\u{2060}'..='\u{2064}' | '\u{feff}'))
        .flat_map(char::to_lowercase)
        .filter(|character| !matches!(character, '\'' | '‘' | '’'))
        .collect::<String>()
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| match word {
            _ if is_filler(word, 'h') => "hmm",
            _ if is_filler(word, 'u') => "umm",
            _ => word,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// "hmm" or "ummmm": `first` and two or more m's.
fn is_filler(word: &str, first: char) -> bool {
    word.strip_prefix(first)
        .is_some_and(|rest| rest.len() >= 2 && rest.chars().all(|character| character == 'm'))
}

/// The sentences of `text`, each with its own stops, as Ella Mobile's
/// `sentencesOf` cuts them.
pub fn sentences_of(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut current = String::new();
    let mut stopped = false;
    for character in text.chars() {
        let stop = matches!(character, '.' | '!' | '?');
        if stopped && !stop {
            found.push(std::mem::take(&mut current));
        }
        stopped = stop;
        current.push(character);
    }
    found.push(current);
    found
        .into_iter()
        .map(|sentence| sentence.trim().to_owned())
        .filter(|sentence| !sentence.is_empty())
        .collect()
}

/// `parts` that say anything, one after the other.
fn sentences(parts: &[&str]) -> String {
    parts.iter().filter(|part| !part.is_empty()).copied().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests;
