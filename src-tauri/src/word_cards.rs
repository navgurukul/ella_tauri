//! Today's words: after the day's new word, the Word builder talk goes on to
//! revise up to three of the learner's earlier words, one short exchange
//! each ("Do you remember busy? What does it mean?"), and Home's card says
//! which. It is all one talk, with one recap at the end, which lists the
//! day's words by how they went. Ella Mobile's `word_cards.ts`, rule for rule,
//! for one word a day: the phone's more words a day is not on the laptop.
//!
//! Which words come back, and when, is decided here, from the learner's word
//! talks alone (`Database::word_history`): each keeps its word, the words it
//! revised and what the learner made of each (`WordTalk::revise`,
//! `WordTalk::cards`), so nothing else is kept anywhere. An answer counts on
//! the day of the talk it is kept on. What Ella says in the revise part is
//! `words::after_revising`'s.
//!
//! - A word joins the cards the day after its talk: today's word is never one
//!   of today's cards.
//! - Not yet: it comes back the next day.
//! - Known: it comes back in three days; once the learner has known it on two
//!   different days, which makes it learned, in seven.
//! - At most three a day, the ones due longest first. Words answered already
//!   today count against the three, so playing the talk again the same day
//!   brings back only what is left of them.
//!
//! A word no list gives any more comes back as any other until it is
//! learned, and then no more. A learner who had a word their level's list has
//! since dropped keeps it among their level's words (`level_words`), so their
//! progress never drops when a list changes.
//!
//! Learned here is not "Yours" on My words (`crate::vocab`), which only the
//! learner's own talks decide.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::words::{self, read_word_talk, ReviseWord, WordTalk};

/// The most words a talk revises, and a day.
pub const MOST_CARDS: usize = 3;

/// A word is learned once the learner has known it on this many different days.
pub const LEARNED_DAYS: usize = 2;

/// A word not known yet comes back this many days later: the next day.
pub const NOT_YET_DAYS: i64 = 1;

/// A word known comes back this many days later, until it is learned...
pub const KNEW_DAYS: i64 = 3;

/// ...and this many once it is.
pub const LEARNED_AFTER_DAYS: i64 = 7;

/// One word talk the learner spoke in, read: its day and where it got to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordDay {
    /// The talk's id.
    pub id: String,
    /// The day it was started on, `YYYY-MM-DD`.
    pub day: String,
    /// The level it was pitched at (`sessions.level_code`).
    pub level: Option<String>,
    pub talk: WordTalk,
}

/// A word the learner has had, and where its card is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardWord {
    pub word: String,
    /// The day of its latest talk before the day asked about, `YYYY-MM-DD`.
    pub had: String,
    /// On how many different days it was known.
    pub knew_days: usize,
    /// The first day it is due to come back, `YYYY-MM-DD`.
    pub due: String,
}

/// The learner's word talks as the database keeps them, `(id, day, level,
/// kept)`, oldest first, read; one whose kept state is not a word talk's is
/// left out.
pub fn word_days(kept: Vec<crate::infrastructure::database::KeptWordTalk>) -> Vec<WordDay> {
    kept.into_iter()
        .filter_map(|(id, day, level, kept)| read_word_talk(&kept).map(|talk| WordDay { id, day, level, talk }))
        .collect()
}

/// `day` and `days` more, `YYYY-MM-DD`; a day that is not one stays as it is.
fn day_from(day: &str, days: i64) -> String {
    NaiveDate::parse_from_str(day, "%Y-%m-%d")
        .map(|date| (date + Duration::days(days)).format("%Y-%m-%d").to_string())
        .unwrap_or_else(|_| day.to_owned())
}

/// Every word the learner had in a talk before `today`, and where its card is
/// on `today`, from their talks up to and including it. A word no list has
/// any more is left out.
///
/// A card's answer is the one kept on the latest talk of its day. Its due day
/// runs from its last answer: the next day after not yet, three days after
/// known, and seven once it is learned. A word taught again since its last
/// answer, as when a learner's list comes round again, is due the day after
/// that talk, as a new one would be; what they knew of it stays.
pub fn card_words(history: &[WordDay], today: &str) -> Vec<CardWord> {
    // In the order they were first had, as a JS Map keeps its keys.
    let mut order: Vec<&str> = Vec::new();
    let mut had: HashMap<&str, &str> = HashMap::new();
    for WordDay { day, talk, .. } in history {
        if day.as_str() < today && had.insert(&talk.word, day).is_none() {
            order.push(&talk.word);
        }
    }
    let answers = answers_by_day(history, Some(today));
    order
        .into_iter()
        .filter(|word| words::day_word(word).is_some())
        .map(|word| {
            let had_on = had[word];
            let days = answers.get(word);
            let knew_days = days.map_or(0, |days| days.values().filter(|knew| **knew == Some(true)).count());
            let last = days.and_then(|days| days.iter().next_back());
            let due = match last {
                Some((last, _)) if last.as_str() < had_on => day_from(had_on, 1),
                None => day_from(had_on, 1),
                // Answered, but nobody could judge it: the next day, after
                // the words waiting longer.
                Some((last, None | Some(false))) => day_from(last, NOT_YET_DAYS),
                Some((last, Some(true))) if knew_days >= LEARNED_DAYS => day_from(last, LEARNED_AFTER_DAYS),
                Some((last, Some(true))) => day_from(last, KNEW_DAYS),
            };
            CardWord { word: word.to_owned(), had: had_on.to_owned(), knew_days, due }
        })
        .collect()
}

/// Each word's answers by the day they were given on, up to and including
/// `today` (every day, without it): the latest talk of a day that judged it
/// has the say. `None` is an answer nobody could judge, kept only for a day
/// with no judged one.
fn answers_by_day(history: &[WordDay], today: Option<&str>) -> HashMap<String, BTreeMap<String, Option<bool>>> {
    let mut answers: HashMap<String, BTreeMap<String, Option<bool>>> = HashMap::new();
    for WordDay { day, talk, .. } in history {
        if today.is_some_and(|today| day.as_str() > today) {
            continue;
        }
        for (word, knew) in &talk.cards {
            answers.entry(word.clone()).or_default().insert(day.clone(), Some(*knew));
        }
        for word in &talk.unjudged {
            answers.entry(word.clone()).or_default().entry(day.clone()).or_insert(None);
        }
    }
    answers
}

/// The words answered on `today`, in any of its talks, judged or not.
fn answered_on<'a>(history: &'a [WordDay], today: &str) -> HashSet<&'a str> {
    history
        .iter()
        .filter(|talk| talk.day == today)
        .flat_map(|talk| talk.talk.cards.keys().chain(&talk.talk.unjudged).map(String::as_str))
        .collect()
}

/// The words the learner revises on `today`, in the order they come: due
/// longest first; then the one known on fewer days; then the one had longer
/// ago; then by the word, so the order holds through a day. At most
/// `MOST_CARDS`, less the words already answered today. Never `except`,
/// today's word, nor a word taught again today, nor a word no list gives any
/// more once it is learned.
pub fn due_cards(history: &[WordDay], today: &str, except: Option<&str>) -> Vec<CardWord> {
    let answered = answered_on(history, today);
    let room = MOST_CARDS.saturating_sub(answered.len());
    let taught: HashSet<&str> = history
        .iter()
        .filter(|talk| talk.day == today)
        .map(|talk| talk.talk.word.as_str())
        .collect();
    let mut waiting: Vec<CardWord> = card_words(history, today)
        .into_iter()
        .filter(|card| {
            Some(card.word.as_str()) != except
                && !answered.contains(card.word.as_str())
                && !taught.contains(card.word.as_str())
                && !(card.knew_days >= LEARNED_DAYS && words::is_retired(&card.word))
        })
        .collect();
    waiting.sort_by(|a, b| {
        a.due
            .cmp(&b.due)
            .then(a.knew_days.cmp(&b.knew_days))
            .then(a.had.cmp(&b.had))
            .then(a.word.cmp(&b.word))
    });
    waiting.into_iter().filter(|card| card.due.as_str() <= today).take(room).collect()
}

/// The words a talk opening on `today` revises after today's word, `except`:
/// the cards due today, each with the day the learner had it.
pub fn revise_words(history: &[WordDay], today: &str, except: &str) -> Vec<ReviseWord> {
    due_cards(history, today, Some(except))
        .into_iter()
        .map(|CardWord { word, had, .. }| ReviseWord { word, had })
        .collect()
}

/// The words that count as the learner's for `level` on `today`: its list's,
/// and any that left it which they had by then in a talk at that level, or in
/// one kept before Word builder (no `firstClue`), whose lists it came from.
/// A word of a lower level's list had there is not the next level's: a
/// learner who moves up starts on it.
pub fn level_words(history: &[WordDay], today: &str, level: &str) -> HashSet<String> {
    let mut list: HashSet<String> = words::words_for(level).iter().map(|entry| entry.word.clone()).collect();
    let had: HashSet<&str> = history
        .iter()
        .filter(|talk| talk.day.as_str() <= today)
        .filter(|talk| talk.level.as_deref() == Some(level) || talk.talk.first_clue.is_none())
        .map(|talk| talk.talk.word.as_str())
        .collect();
    for word in words::left_words(level) {
        if had.contains(word) {
            list.insert(word.to_owned());
        }
    }
    list
}

/// How many of the learner's words for `level` they have learned by `today`,
/// and how many there are: "12 of 100 learned".
fn learned_of(history: &[WordDay], today: &str, level: &str) -> (usize, usize) {
    let list = level_words(history, today, level);
    // Today's answers count: a word answered today is known today.
    let learned = card_words(history, today)
        .iter()
        .filter(|card| list.contains(&card.word) && card.knew_days >= LEARNED_DAYS)
        .count();
    (learned, list.len())
}

/// How far a learner is through the word list of their level, as Word
/// builder's bar shows it ("12 learned · 80 to go"): learned, known on
/// `LEARNED_DAYS` different days; met in a talk but not learned yet; and
/// still to go, the words no talk of theirs has taught yet, of the list's `of`.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct WordProgress {
    pub learned: usize,
    pub learning: usize,
    pub to_go: usize,
    pub of: usize,
}

/// `WordProgress` on `today`, from the learner's talks at `level`. Only that
/// level's words count, so a learner who moves up starts on the next one. A
/// talk of today's counts once it is kept, so "to go" goes down by one with
/// each day's new word, the day it is taught.
pub fn word_progress(history: &[WordDay], today: &str, level: &str) -> WordProgress {
    let list = level_words(history, today, level);
    let met: HashSet<&str> = history
        .iter()
        .filter(|talk| talk.day.as_str() <= today && list.contains(&talk.talk.word))
        .map(|talk| talk.talk.word.as_str())
        .collect();
    let (learned, of) = learned_of(history, today, level);
    WordProgress {
        learned,
        learning: met.len().saturating_sub(learned),
        to_go: of.saturating_sub(met.len()),
        of,
    }
}

/// How far the learner is through their level's words, for Home's Word
/// builder card and My words: the level's name, the counts, and the words
/// learned, the latest first.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WordBuilder {
    pub level_name: String,
    #[serde(flatten)]
    pub progress: WordProgress,
    pub learned_words: Vec<String>,
}

/// `WordBuilder` on `today` for a learner at `level`.
pub fn word_builder(history: &[WordDay], today: &str, level: &str) -> WordBuilder {
    WordBuilder {
        level_name: ella_prompts::curriculum::level_name(level),
        progress: word_progress(history, today, level),
        learned_words: learned_words(history, today, level),
    }
}

/// The learner's words for `level` they have learned by `today`, for My
/// words, the latest learned first: a word is learned on the day it was
/// known for the `LEARNED_DAYS`th time. Words learned on the same day come by
/// the word, so the order holds.
pub fn learned_words(history: &[WordDay], today: &str, level: &str) -> Vec<String> {
    let list = level_words(history, today, level);
    let answers = answers_by_day(history, Some(today));
    let learned_on = |word: &str| -> String {
        answers
            .get(word)
            .and_then(|days| {
                days.iter()
                    .filter(|(_, knew)| **knew == Some(true))
                    .map(|(day, _)| day.clone())
                    .nth(LEARNED_DAYS - 1)
            })
            .unwrap_or_default()
    };
    let mut learned: Vec<(String, String)> = card_words(history, today)
        .into_iter()
        .filter(|card| list.contains(&card.word) && card.knew_days >= LEARNED_DAYS)
        .map(|card| {
            let on = learned_on(&card.word);
            (card.word, on)
        })
        .collect();
    learned.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    learned.into_iter().map(|(word, _)| word).collect()
}

/// Today's words as a talk's recap lists them, for a talk that revised
/// earlier words: today's new word; the ones revised, known and not yet, in
/// the order they came; and how far the learner is through their level's
/// words, counted with this talk's answers, with how many words this talk
/// made learned (its "+1").
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WordsRecap {
    pub word: String,
    /// The level's name as learners know it ("Finding My Voice"), never its code.
    pub level_name: String,
    pub knew: Vec<String>,
    pub again: Vec<String>,
    #[serde(flatten)]
    pub progress: WordProgress,
    pub new_learned: usize,
}

/// The recap's card for `talk`, the one kept as `id` on day `day`, from the
/// learner's talks up to and including it at `level`: `None` for a talk with
/// no words to revise, whose recap is as it always was. A word revised but
/// not judged, or not reached before the talk ended, is in neither list.
pub fn words_recap(talk: &WordTalk, history: &[WordDay], day: &str, level: &str, id: &str) -> Option<WordsRecap> {
    if talk.revise.is_empty() {
        return None;
    }
    let answered = |knew: bool| -> Vec<String> {
        talk.revise
            .iter()
            .filter(|revised| talk.cards.get(&revised.word) == Some(&knew))
            .map(|revised| revised.word.clone())
            .collect()
    };
    let progress = word_progress(history, day, level);
    let others: Vec<WordDay> = history.iter().filter(|past| past.id != id).cloned().collect();
    let (before, _) = learned_of(&others, day, level);
    Some(WordsRecap {
        word: talk.word.clone(),
        level_name: ella_prompts::curriculum::level_name(level),
        knew: answered(true),
        again: answered(false),
        progress,
        new_learned: progress.learned.saturating_sub(before),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::{day_word, fresh_talk, Meaning};

    /// A finished talk on `word` on `day`, with `cards` answered.
    fn played(id: &str, day: &str, word: &str, cards: &[(&str, bool)]) -> WordDay {
        let mut talk = fresh_talk(day_word(word).unwrap());
        talk.meaning = Meaning::Told;
        talk.done = true;
        talk.question = 2;
        for (revised, knew) in cards {
            talk.revise.push(ReviseWord { word: (*revised).into(), had: "2026-12-01".into() });
            talk.cards.insert((*revised).into(), *knew);
        }
        if !cards.is_empty() {
            talk.revising = Some(cards.len());
        }
        WordDay { id: id.into(), day: day.into(), level: None, talk }
    }

    /// `talk` as kept at `level`.
    fn at(level: &str, talk: WordDay) -> WordDay {
        WordDay { level: Some(level.into()), ..talk }
    }

    /// `talk` as kept before Word builder: it opened on no clue.
    fn before_word_builder(mut talk: WordDay) -> WordDay {
        talk.talk.first_clue = None;
        talk
    }

    fn words_of(cards: &[CardWord]) -> Vec<&str> {
        cards.iter().map(|card| card.word.as_str()).collect()
    }

    #[test]
    fn days_count_on_across_months() {
        assert_eq!(day_from("2026-12-30", 3), "2027-01-02");
        assert_eq!(day_from("2026-02-28", 1), "2026-03-01");
        assert_eq!(day_from("not a day", 1), "not a day");
    }

    #[test]
    fn a_word_comes_back_the_day_after_its_talk_and_never_on_it() {
        let history = vec![played("1", "2026-12-01", "already", &[])];
        assert!(due_cards(&history, "2026-12-01", None).is_empty());
        let next = due_cards(&history, "2026-12-02", Some("ever"));
        assert_eq!(words_of(&next), ["already"]);
        assert_eq!(next[0].due, "2026-12-02");
        assert!(due_cards(&history, "2026-12-02", Some("already")).is_empty(), "never today's word");
    }

    #[test]
    fn not_yet_is_tomorrow_known_is_three_days_and_learned_is_seven() {
        let mut history = vec![
            played("1", "2026-12-01", "already", &[]),
            played("2", "2026-12-02", "ever", &[("already", false)]),
        ];
        let card = |history: &[WordDay], today: &str| {
            card_words(history, today).into_iter().find(|card| card.word == "already").unwrap()
        };
        assert_eq!(card(&history, "2026-12-03").due, "2026-12-03");
        history.push(played("3", "2026-12-03", "yet", &[("already", true)]));
        assert_eq!(card(&history, "2026-12-04").due, "2026-12-06");
        assert_eq!(card(&history, "2026-12-04").knew_days, 1);
        history.push(played("4", "2026-12-06", "just", &[("already", true)]));
        let learned = card(&history, "2026-12-07");
        assert_eq!((learned.knew_days, learned.due.as_str()), (2, "2026-12-13"));
    }

    #[test]
    fn the_latest_talk_of_a_day_has_the_say() {
        let history = vec![
            played("1", "2026-12-01", "already", &[]),
            played("2", "2026-12-02", "ever", &[("already", false)]),
            played("3", "2026-12-02", "ever", &[("already", true)]),
        ];
        let card = &card_words(&history, "2026-12-03")[0];
        assert_eq!((card.word.as_str(), card.knew_days, card.due.as_str()), ("already", 1, "2026-12-05"));
    }

    #[test]
    fn at_most_three_a_day_due_longest_first_less_those_answered_today() {
        let mut history = vec![
            played("1", "2026-12-01", "already", &[]),
            played("2", "2026-12-02", "ever", &[]),
            played("3", "2026-12-03", "yet", &[]),
            played("4", "2026-12-04", "just", &[]),
        ];
        let due = due_cards(&history, "2026-12-10", Some("still"));
        assert_eq!(words_of(&due), ["already", "ever", "yet"]);
        history.push(played("5", "2026-12-10", "still", &[("already", true), ("ever", false)]));
        let due = due_cards(&history, "2026-12-10", Some("still"));
        assert_eq!(words_of(&due), ["yet"], "one left of today's three");
        let revise = revise_words(&history, "2026-12-10", "still");
        assert_eq!(revise, [ReviseWord { word: "yet".into(), had: "2026-12-03".into() }]);
    }

    #[test]
    fn an_answer_nobody_judged_lets_the_other_words_have_their_turn() {
        // Offline from the fourth day: every revise answer is thanked, not judged.
        let unjudged = |id: &str, day: &str, word: &str, revised: &[&str]| {
            let mut played = played(id, day, word, &[]);
            for word in revised {
                played.talk.revise.push(ReviseWord { word: (*word).into(), had: "2026-12-01".into() });
                played.talk.unjudged.push((*word).into());
            }
            played.talk.revising = Some(revised.len());
            played
        };
        let mut history = vec![
            played("1", "2026-12-01", "already", &[]),
            played("2", "2026-12-01", "ever", &[]),
            played("3", "2026-12-01", "yet", &[]),
            played("4", "2026-12-01", "just", &[]),
            played("5", "2026-12-01", "still", &[]),
        ];
        let due = due_cards(&history, "2026-12-04", None);
        assert_eq!(words_of(&due), ["already", "ever", "just"]);
        history.push(unjudged("6", "2026-12-04", "since", &["already", "ever", "just"]));
        assert!(due_cards(&history, "2026-12-04", None).is_empty(), "today's three are answered");
        let next = due_cards(&history, "2026-12-05", None);
        assert_eq!(words_of(&next)[..2], ["still", "yet"], "the words not yet revised come first");
        let card = card_words(&history, "2026-12-05").into_iter().find(|card| card.word == "already").unwrap();
        assert_eq!((card.knew_days, card.due.as_str()), (0, "2026-12-05"), "known on no day");
        // A judged answer that day has the say over one nobody judged.
        history.push(played("7", "2026-12-04", "since", &[("already", true)]));
        let card = card_words(&history, "2026-12-05").into_iter().find(|card| card.word == "already").unwrap();
        assert_eq!((card.knew_days, card.due.as_str()), (1, "2026-12-07"));
    }

    #[test]
    fn a_learner_keeps_the_words_of_the_laptops_lists_before_word_builder() {
        // An A2 learner who began on the old A2/B1 list, and an A0 learner on A0/A1's.
        let history = vec![
            before_word_builder(played("1", "2026-11-01", "brave", &[])),
            before_word_builder(played("2", "2026-11-02", "patient", &[])),
            at("A2", played("3", "2026-11-03", "already", &[("brave", true), ("patient", true)])),
            at("A2", played("4", "2026-11-06", "ever", &[("brave", true), ("patient", true)])),
        ];
        assert_eq!(learned_words(&history, "2026-11-06", "A2"), ["brave", "patient"]);
        assert_eq!(word_progress(&history, "2026-11-06", "A2").learned, 2);
        let a0 = vec![before_word_builder(played("1", "2026-11-01", "hungry", &[]))];
        assert!(level_words(&a0, "2026-11-01", "A0").contains("hungry"));
        for word in ["borrow", "improve", "decide", "expensive"] {
            assert!(words::left_words("B1").contains(&word), "{word}");
        }
    }

    #[test]
    fn a_retired_word_comes_back_until_it_is_learned() {
        let mut history = vec![played("1", "2026-12-01", "patient", &[])];
        assert_eq!(words_of(&due_cards(&history, "2026-12-02", None)), ["patient"]);
        history.push(played("2", "2026-12-02", "already", &[("patient", true)]));
        history.push(played("3", "2026-12-05", "ever", &[("patient", true)]));
        assert!(!words_of(&due_cards(&history, "2026-12-20", None)).contains(&"patient"));
    }

    #[test]
    fn progress_counts_the_levels_words_learned_learning_and_to_go() {
        let history = vec![
            played("1", "2026-12-01", "already", &[]),
            played("2", "2026-12-02", "ever", &[("already", true)]),
            played("3", "2026-12-05", "yet", &[("already", true), ("ever", false)]),
            // A word that left B1's list, had at A2: not B1's.
            at("A2", played("4", "2026-12-06", "brave", &[])),
        ];
        let progress = word_progress(&history, "2026-12-05", "A2");
        assert_eq!(progress, WordProgress { learned: 1, learning: 2, to_go: 97, of: 100 });
        assert_eq!(learned_words(&history, "2026-12-05", "A2"), ["already"]);
        // A word that left a level's list stays the learner's once had at
        // that level, but not when had at another.
        assert!(!level_words(&history, "2026-12-06", "B1").contains("brave"));
        assert_eq!(word_progress(&history, "2026-12-06", "B1").of, 100);
        let mut at_b1 = history.clone();
        at_b1.push(at("B1", played("5", "2026-12-07", "brave", &[])));
        assert!(level_words(&at_b1, "2026-12-07", "B1").contains("brave"));
        assert!(!level_words(&at_b1, "2026-12-06", "B1").contains("brave"));
        assert_eq!(word_progress(&at_b1, "2026-12-07", "B1").of, 101);
    }

    #[test]
    fn a_learner_who_moves_up_starts_the_next_level_with_none_of_its_words_learned() {
        // An A0 learner learns happy and clean from A0's list, and a level
        // check moves them to A1, whose left words have both.
        let history = vec![
            at("A0", played("1", "2026-12-01", "happy", &[])),
            at("A0", played("2", "2026-12-02", "clean", &[("happy", true)])),
            at("A0", played("3", "2026-12-05", "busy", &[("happy", true), ("clean", true)])),
            at("A0", played("4", "2026-12-08", "early", &[("clean", true)])),
        ];
        for word in ["happy", "clean"] {
            assert!(words::words_for("A0").iter().any(|entry| entry.word == word), "{word} is A0's");
            assert!(words::left_words("A1").contains(&word), "{word} left A1's list");
        }
        assert_eq!(learned_words(&history, "2026-12-08", "A0"), ["clean", "happy"]);
        let a1 = word_progress(&history, "2026-12-09", "A1");
        assert_eq!((a1.learned, a1.of), (0, 100), "the next level starts on none of its words");
    }

    #[test]
    fn the_recap_lists_the_words_by_how_they_went_and_what_this_talk_made_learned() {
        let history = vec![
            played("1", "2026-12-01", "already", &[]),
            played("2", "2026-12-02", "ever", &[("already", true)]),
            played("3", "2026-12-05", "yet", &[("already", true), ("ever", false)]),
        ];
        let talk = &history[2].talk;
        let recap = words_recap(talk, &history, "2026-12-05", "A2", "3").unwrap();
        assert_eq!(recap.word, "yet");
        assert_eq!((recap.knew.as_slice(), recap.again.as_slice()), (&["already".to_owned()][..], &["ever".to_owned()][..]));
        assert_eq!(recap.new_learned, 1);
        assert_eq!(recap.progress.learned, 1);
        assert!(words_recap(&history[0].talk, &history, "2026-12-01", "A2", "1").is_none());
        let json = serde_json::to_value(&recap).unwrap();
        assert_eq!(json["to_go"], 97);
        assert_eq!(json["new_learned"], 1);
        assert_eq!(json["level_name"], ella_prompts::curriculum::level_name("A2"));
    }
}
