//! Daily quests and chests: Ella Mobile's `quests.ts` (#433), rule for rule.
//! Three small quests a day, a chest of shells once all three are done, and
//! a chest on crossing an island, for a small surprise every day.
//!
//! - The day's three are chosen from what the learner can do, one from each
//!   of [`choose_quests`]'s three slots: one a single talk does (today's word,
//!   today's news, or a talk), one of effort (XP for speaking, `crate::xp`),
//!   and one that stretches them (one of Ella's lessons, or a few talks).
//!   They are kept as first chosen, so they hold still through the day
//!   whatever changes in it.
//! - Every quest is effort: talking, never which words were said or whether
//!   an answer was right. How far the learner is with each is worked out
//!   from the day's talks and XP each time ([`have_of`]), so each ticks off
//!   as a talk ends, and the talk's end says which it finished
//!   ([`finished_by`]). A talk Ella turned to support counts, but its own
//!   end shows no quests; the next talk's says what it finished.
//! - Once all three are done there is a chest. Opened, it holds
//!   [`CHEST_SHELLS`] shells and up to [`CHEST_BONUS`] more at random
//!   ([`daily_chest_shells`]), kept by the day, so it is opened once.
//!   Yesterday's can still be opened, for a learner whose day ended as they
//!   tapped it ([`chest_still_open`]). Chests are earned only, never bought.
//! - Crossing an island opens a chest too: the shells the crossing earns
//!   and a small bonus at random ([`island_chest`]).
//!
//! What differs from Mobile:
//! - The day is the laptop's own, from its midnight, as the streak's is;
//!   Mobile's turns at midnight in India.
//! - The laptop has the day's story only once the proxy has told it, never
//!   offline, so a news quest still to do is today's word while there is
//!   none ([`as_doable`]).
//! - Shells are earned here only from the chests. Mobile also pays them for
//!   the day's first talk, each lesson stop, each level and streak
//!   milestones, to spend on a pet, which Desktop does not have yet: those
//!   come with it, as does the souvenir in an island's chest.
//!
//! Every number here is Mobile's, changed there first.

use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

/// What a quest asks, by the name it is kept and sent under; the window
/// draws its icon by this.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum QuestKind {
    /// Talks the learner speaks in, of any kind but the level check.
    Talks,
    /// XP earned by speaking (`crate::xp`), in any talk or game.
    Xp,
    /// Lessons with Ella.
    Lesson,
    /// Today's word talks.
    Word,
    /// News talks.
    News,
}

/// A quest as the day keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quest {
    pub kind: QuestKind,
    /// How many talks, XP, lessons or talks of its mode it takes.
    pub need: u32,
    /// What Home says of it, as it was when chosen: "Earn 30 XP".
    pub title: String,
}

/// A quest as the window is sent it: how far the learner is, and whether it
/// is done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestView {
    pub kind: QuestKind,
    pub need: u32,
    pub title: String,
    /// How far they are, at most `need`.
    pub have: u32,
    pub done: bool,
}

/// The day's chest: `locked` until all three quests are done, then `ready`
/// to open, and `open` once opened, with the shells it held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChestState {
    Locked,
    Ready,
    Open,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chest {
    pub state: ChestState,
    /// What it held, once open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shells: Option<u32>,
}

/// The learner's quests today, as Home and a talk's end send them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestsView {
    /// The day they are for, `YYYY-MM-DD`, which opening the chest names.
    pub day: String,
    pub quests: Vec<QuestView>,
    pub chest: Chest,
}

/// The day's quests after a talk, with the ones it finished, for its recap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QuestsAfterTalk {
    #[serde(flatten)]
    pub view: QuestsView,
    /// The kinds of the quests the talk finished, in the day's order.
    pub finished: Vec<QuestKind>,
}

/// The XP the effort quest can ask for.
pub const XP_NEEDS: [u32; 3] = [20, 30, 40];

/// The talks the stretching quest asks for, when it is not a lesson.
pub const STRETCH_TALKS: u32 = 3;

/// The shells in the day's chest, and the most it can hold more, at random.
pub const CHEST_SHELLS: u32 = 10;
pub const CHEST_BONUS: u32 = 10;

/// The shells crossing an island earns (Mobile's `EARN.island`), and the
/// most its chest holds at random on top.
pub const ISLAND_SHELLS: u32 = 30;
pub const ISLAND_CHEST_BONUS: u32 = 10;

/// The reasons shells are kept under: the day's chest, by the day; an
/// island crossed, and its chest's bonus, by the island.
pub const QUEST_REASON: &str = "quest";
pub const ISLAND_REASON: &str = "island";
pub const CHEST_REASON: &str = "chest";

/// The kinds talks are kept as that quests count by.
const LESSON: &str = crate::islands::LESSON_KIND;
const PLACEMENT: &str = crate::islands::PLACEMENT_KIND;
const WORD: &str = crate::islands::WORD_KIND;
const NEWS: &str = crate::islands::NEWS_KIND;

// ------------------------------------------------------------ choosing

/// What the learner can do today, which their quests are chosen from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Able {
    /// They see their XP, so a quest can ask for it.
    pub xp: bool,
    /// They can start Today's word.
    pub word: bool,
    /// Their Today's word revises earlier words, so the quest says so.
    pub revises: bool,
    /// They can start News talk.
    pub news: bool,
}

fn talks(need: u32) -> Quest {
    Quest {
        kind: QuestKind::Talks,
        need,
        title: if need == 1 {
            "Have a talk with Ella".to_owned()
        } else {
            format!("Have {need} talks")
        },
    }
}

/// Today's word, as a quest: revising earlier words once there are some.
fn word(revises: bool) -> Quest {
    Quest {
        kind: QuestKind::Word,
        need: 1,
        title: if revises { "Revise today's words" } else { "Learn today's word" }.to_owned(),
    }
}

fn lesson() -> Quest {
    Quest {
        kind: QuestKind::Lesson,
        need: 1,
        title: "Finish one of Ella's lessons".to_owned(),
    }
}

/// The day's three quests, one of each slot, as `dice` (from 0 up to but not
/// 1) picks among what the learner can do:
/// - one a single talk does: today's word or today's news, or else a talk;
/// - one of effort: so much XP, or two talks for a learner who does not see XP;
/// - one that stretches them: one of Ella's lessons, or [`STRETCH_TALKS`] talks.
///
/// No two ask the same thing; with too little to choose from there are fewer.
pub fn choose_quests(able: Able, dice: &mut impl FnMut() -> f64) -> Vec<Quest> {
    let mut one_talk = Vec::new();
    if able.word {
        one_talk.push(word(able.revises));
    }
    if able.news {
        one_talk.push(Quest {
            kind: QuestKind::News,
            need: 1,
            title: "Talk about today's news".to_owned(),
        });
    }
    let effort = if able.xp {
        XP_NEEDS
            .iter()
            .map(|&need| Quest { kind: QuestKind::Xp, need, title: format!("Earn {need} XP") })
            .collect()
    } else {
        vec![talks(2)]
    };
    let slots = [
        if one_talk.is_empty() { vec![talks(1)] } else { one_talk },
        effort,
        vec![lesson(), talks(STRETCH_TALKS)],
    ];
    let mut chosen: Vec<Quest> = Vec::new();
    for slot in slots {
        let open: Vec<&Quest> = slot
            .iter()
            .filter(|quest| !chosen.iter().any(|had| had.kind == quest.kind))
            .collect();
        // The dice roll for every slot, as Mobile's do, even one with nothing
        // left to pick, so the same dice pick the same quests on both. A slot
        // with nothing left asks for one of Ella's lessons, if nothing has yet.
        let roll = dice();
        let quest = if open.is_empty() {
            (!chosen.iter().any(|had| had.kind == QuestKind::Lesson)).then(lesson)
        } else {
            let at = (roll * open.len() as f64).floor() as usize;
            Some(open[at.min(open.len() - 1)].clone())
        };
        if let Some(quest) = quest {
            chosen.push(quest);
        }
    }
    chosen
}

/// Dice for `learner` on `day`, from 0 up to but not 1: the same each time
/// for the same two, so the quests chosen again, should keeping them fail,
/// are the same three. Mobile's own, number for number: FNV-1a of
/// `learner:day`, then mulberry32.
pub fn dice_for(learner: &str, day: &str) -> impl FnMut() -> f64 {
    let mut seed: u32 = 0x811c_9dc5;
    // JavaScript's `charCodeAt(0)` of each code point: its first UTF-16 unit.
    for char in format!("{learner}:{day}").chars() {
        let mut units = [0u16; 2];
        let unit = char.encode_utf16(&mut units)[0];
        seed = (seed ^ u32::from(unit)).wrapping_mul(0x0100_0193);
    }
    move || {
        seed = seed.wrapping_add(0x6d2b_79f5);
        let mut t = seed;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
}

/// The quests kept as JSON, read back: anything unreadable, or of a kind
/// this app does not know, is left out, so a bad row costs a quest, never
/// Home.
pub fn read_quests(text: &str) -> Vec<Quest> {
    let Ok(serde_json::Value::Array(raw)) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    raw.into_iter()
        .filter_map(|value| serde_json::from_value::<Quest>(value).ok())
        .filter(|quest| quest.need >= 1 && !quest.title.trim().is_empty())
        .collect()
}

// ------------------------------------------------------------ progress

/// A talk the learner spoke in today, by the kind it is kept as: `None` for
/// a talk on a topic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayTalk {
    pub kind: Option<String>,
}

impl DayTalk {
    fn is(&self, kind: &str) -> bool {
        self.kind.as_deref() == Some(kind)
    }
}

/// How far the learner is with `quest`, from the day's `talks` and its XP.
pub fn have_of(quest: &Quest, talks: &[DayTalk], xp_today: u32) -> u32 {
    let count = |keep: &dyn Fn(&DayTalk) -> bool| {
        u32::try_from(talks.iter().filter(|talk| keep(talk)).count()).unwrap_or(u32::MAX)
    };
    match quest.kind {
        QuestKind::Talks => count(&|talk| !talk.is(PLACEMENT)),
        QuestKind::Xp => xp_today,
        QuestKind::Lesson => count(&|talk| talk.is(LESSON)),
        QuestKind::Word => count(&|talk| talk.is(WORD)),
        QuestKind::News => count(&|talk| talk.is(NEWS)),
    }
}

/// `quest` with how far the learner is: `have` at most its need.
fn view_of(quest: &Quest, have: u32) -> QuestView {
    QuestView {
        kind: quest.kind,
        need: quest.need,
        title: quest.title.clone(),
        have: have.min(quest.need),
        done: have >= quest.need,
    }
}

/// The day's `quests` as they stand, with `talks` its talks and `xp_today`
/// its XP, and its chest: open once `opened` says the shells it held were
/// kept; else ready once every quest is done.
pub fn standing(
    day: &str,
    quests: &[Quest],
    talks: &[DayTalk],
    xp_today: u32,
    opened: Option<u32>,
) -> QuestsView {
    let quests: Vec<QuestView> =
        quests.iter().map(|quest| view_of(quest, have_of(quest, talks, xp_today))).collect();
    let all = !quests.is_empty() && quests.iter().all(|quest| quest.done);
    let chest = match opened {
        Some(shells) => Chest { state: ChestState::Open, shells: Some(shells) },
        None => Chest {
            state: if all { ChestState::Ready } else { ChestState::Locked },
            shells: None,
        },
    };
    QuestsView { day: day.to_owned(), quests, chest }
}

/// The day's `quests` as the learner can do them today: a news quest still
/// to do while there is no story to talk about (`story`, Home's News talk
/// card, which is not there offline, nor before the proxy has told one since
/// the app opened, nor for a story talked about on another day) is today's
/// word instead, so the chest never waits on a story that is not there. The
/// two share a slot when chosen, so the day never asks for today's word
/// twice. Once that word quest is done it stays, a story come since or not,
/// so a quest done never turns back into one to do. `talks` are the day's.
pub fn as_doable(quests: Vec<Quest>, talks: &[DayTalk], story: bool, revises: bool) -> Vec<Quest> {
    quests
        .into_iter()
        .map(|quest| {
            if quest.kind != QuestKind::News || have_of(&quest, talks, 0) >= quest.need {
                return quest;
            }
            let instead = word(revises);
            if !story || have_of(&instead, talks, 0) >= instead.need {
                instead
            } else {
                quest
            }
        })
        .collect()
}

/// The quests a talk finished: those done with it and not without it.
/// `before` and `xp_before` are the day as it was without the talk, `after`
/// and `xp_after` with it.
pub fn finished_by(
    quests: &[Quest],
    before: &[DayTalk],
    xp_before: u32,
    after: &[DayTalk],
    xp_after: u32,
) -> Vec<QuestKind> {
    quests
        .iter()
        .filter(|quest| {
            have_of(quest, before, xp_before) < quest.need
                && have_of(quest, after, xp_after) >= quest.need
        })
        .map(|quest| quest.kind)
        .collect()
}

// ------------------------------------------------------------ the chests

/// Up to `most` at random, as `roll` (from 0 up to but not 1) has it.
fn bonus(most: u32, roll: f64) -> u32 {
    ((roll * f64::from(most + 1)).floor() as u32).min(most)
}

/// The shells in the day's chest: [`CHEST_SHELLS`], and up to [`CHEST_BONUS`]
/// more as `roll` (from 0 up to but not 1) has it.
pub fn daily_chest_shells(roll: f64) -> u32 {
    CHEST_SHELLS + bonus(CHEST_BONUS, roll)
}

/// The day before `day`, both `YYYY-MM-DD`; `None` for a day it cannot read.
fn day_before(day: &str) -> Option<String> {
    let date = chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
    Some(date.pred_opt()?.format("%Y-%m-%d").to_string())
}

/// Whether the chest of `day` can still be opened `today`: today's, and
/// yesterday's, for a learner whose day ended as they tapped it. One from
/// before that has gone.
pub fn chest_still_open(day: &str, today: &str) -> bool {
    day == today || day_before(today).as_deref() == Some(day)
}

/// What opening the day's chest answers: the shells it held, all the
/// learner has now, and the day's quests after, when the chest was today's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChestOpened {
    pub shells: u32,
    pub total: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quests: Option<QuestsView>,
}

/// What crossing an island hands over, out of the chest on its card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IslandChest {
    /// The shells the crossing earns.
    pub shells: u32,
    /// The small bonus at random on top; 0 for none.
    pub bonus: u32,
    /// The island's souvenir, for the pet's closet (`crate::pets`); absent
    /// for an island with none, and for a learner who had no pet yet when
    /// they crossed it: theirs all the same, it waits in the closet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub souvenir: Option<Souvenir>,
}

/// An island's souvenir, as its chest hands it over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Souvenir {
    pub id: String,
    pub name: String,
}

/// The chest crossing an island opens: [`ISLAND_SHELLS`], and a bonus of up
/// to [`ISLAND_CHEST_BONUS`] as `roll` (from 0 up to but not 1) has it.
pub fn island_chest(roll: f64) -> IslandChest {
    IslandChest { shells: ISLAND_SHELLS, bonus: bonus(ISLAND_CHEST_BONUS, roll), souvenir: None }
}
