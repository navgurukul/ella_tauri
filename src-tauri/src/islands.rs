//! The island map: Ella Mobile's `islands.ts`, rule for rule.
//!
//! - The learner walks a path of stops across each island. A stop is two
//!   successful talks and then Ella's lesson, by her own count
//!   (`crate::lesson`): a lesson taken since they stepped on clears a stop.
//! - Each island has goals besides: words made the learner's own, counted
//!   over every talk they have had (`crate::vocab`), and talks of its mode,
//!   Word builder or News talk, since they stepped on.
//! - It is crossed once the path is walked and every goal met, by the talk
//!   whose end made it so. The next island is stepped onto at once.
//! - Sri Lanka ends in a game, Guess it, and the Maldives in Word chain:
//!   the island's last goal, open once the rest is done, and only a talk of
//!   it crosses the island.
//! - The last island, Andaman, repeats: each lap is its path again, with ten
//!   new words of the learner's own and its talks.
//! - Islands are apart from levels: a learner can be on any island at any
//!   level.
//!
//! A learner steps onto the first island when first shown the map, and only
//! learners shown it ([`enabled`]) ever are: until then nothing here is kept.
//!
//! Everything here is worked out from what the caller read: the islands the
//! learner has stepped onto, as the database keeps them
//! (`Database::islands`), their words, their talks since they stepped on
//! (`Database::talks_since`), and where they are with Ella's lessons.

use serde::{Deserialize, Serialize};

/// The environment switch that shows the map. Off unless set to `1`, `true`
/// or `on`, so no release shows it until it is switched on.
pub const SWITCH: &str = "ELLA_ISLAND_MAP";

/// Whether this laptop shows the island map (`SWITCH`).
pub fn enabled() -> bool {
    switched_on(std::env::var(SWITCH).ok().as_deref())
}

fn switched_on(value: Option<&str>) -> bool {
    matches!(value.map(|value| value.trim().to_ascii_lowercase()).as_deref(), Some("1" | "true" | "on"))
}

/// The kind of talk an island's other goal is in, by the kind the database
/// keeps a talk as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Word,
    News,
}

impl Mode {
    pub fn kind(self) -> &'static str {
        match self {
            Mode::Word => WORD_KIND,
            Mode::News => NEWS_KIND,
        }
    }
}

/// One island on the route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Island {
    /// Kept with the learner's islands. Not the route order: Greenland was
    /// added after the islands around it.
    pub id: u32,
    pub name: &'static str,
    /// The stops on its path: a lesson each.
    pub stops: u32,
    /// The words the learner must have made their own, over every talk.
    pub words: u32,
    /// The mode of its other goal, and how many talks of it since stepping on.
    pub mode: Mode,
    pub talks: u32,
    /// The island's own game, by the kind its talks are kept as: played
    /// last, and only a talk of it crosses. `None` for an island with none.
    pub game: Option<&'static str>,
}

const fn island(id: u32, name: &'static str, stops: u32, words: u32, mode: Mode, talks: u32) -> Island {
    Island { id, name, stops, words, mode, talks, game: None }
}

/// An island that ends in a game, of kind `game`.
const fn with_game(island: Island, game: &'static str) -> Island {
    Island { game: Some(game), ..island }
}

/// The last island, walked again and again in laps.
pub const ANDAMAN: Island = island(16, "Andaman", 5, 210, Mode::Word, 4);

/// The new words of their own each lap of Andaman after the first takes.
pub const REPEAT_WORDS: u32 = 10;

/// Every island, in the order the route crosses them.
pub const ISLANDS: [Island; 17] = [
    with_game(island(0, "Sri Lanka", 4, 10, Mode::Word, 1), GUESS_KIND),
    with_game(island(1, "Maldives", 4, 25, Mode::Word, 2), CHAIN_KIND),
    island(2, "Mauritius", 5, 50, Mode::News, 1),
    island(3, "Madagascar", 5, 80, Mode::Word, 3),
    island(4, "Venice", 5, 100, Mode::Word, 4),
    island(6, "Great Britain", 5, 110, Mode::Word, 4),
    island(7, "Iceland", 5, 115, Mode::Word, 4),
    island(5, "Greenland", 5, 120, Mode::Word, 4),
    island(8, "Manhattan", 5, 130, Mode::Word, 4),
    island(9, "Jamaica", 5, 140, Mode::Word, 4),
    island(10, "Galápagos", 5, 150, Mode::Word, 4),
    island(11, "Hawaii", 5, 160, Mode::Word, 4),
    island(12, "New Zealand", 5, 170, Mode::Word, 4),
    island(13, "Japan", 5, 180, Mode::Word, 4),
    island(14, "Komodo", 5, 190, Mode::Word, 4),
    island(15, "Singapore", 5, 200, Mode::Word, 4),
    ANDAMAN,
];

/// The kinds talks are kept as, which goals and stats are counted by.
pub const LESSON_KIND: &str = "lesson";
pub const PLACEMENT_KIND: &str = "placement";
pub const WORD_KIND: &str = "word";
pub const NEWS_KIND: &str = "news";
pub const GUESS_KIND: &str = "guess";
pub const CHAIN_KIND: &str = "chain";
/// The goal of words made the learner's own.
pub const WORDS_GOAL: &str = "words";

/// An island the learner has stepped onto, as the database keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IslandRow {
    /// Which island, by [`Island::id`].
    pub island: u32,
    /// The newest talk when this island, or this lap of Andaman, began, by
    /// the session's rowid; 0 before any.
    pub entered_seq: i64,
    /// How many words were the learner's when it began.
    pub entered_words: u32,
    /// Whether they have crossed it: the one they have not is the one they
    /// are on. Andaman stays crossed once its first lap is.
    pub crossed: bool,
    /// What crossing it took, as JSON ([`IslandStats`]); `None` until crossed.
    pub stats: Option<String>,
    /// Laps of Andaman finished.
    pub laps: u32,
}

/// The learner's talks of one kind since some talk (`Database::talks_since`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KindTalks {
    /// As the database keeps it; `talk` for a plain talk.
    pub kind: String,
    /// How many of them the learner answered in.
    pub spoken: u32,
    /// How many were successful talks (`sessions.counted`).
    pub counted: u32,
    /// How long the mic listened to their answers in them.
    pub listening_ms: u64,
}

/// One goal and how far the learner is with it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GoalView {
    /// [`WORDS_GOAL`], or a mode's kind.
    pub kind: String,
    pub have: u32,
    pub need: u32,
}

/// What crossing an island took.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct IslandStats {
    /// Talks the learner answered in, lessons and the placement aside.
    pub talks: u32,
    pub lessons: u32,
    /// Words made theirs while on it.
    pub words: u32,
    /// Minutes the mic listened to them.
    pub minutes: u32,
}

/// An island crossed, for the recap's card.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Crossing {
    /// Its place on the route.
    pub island: usize,
    pub name: String,
    #[serde(flatten)]
    pub stats: IslandStats,
    /// On Andaman, the lap just finished, from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lap: Option<u32>,
    /// The game crossing it put on Home, by its kind: Guess it after Sri
    /// Lanka, Word chain after the Maldives (Mobile's `unlocks`). Absent for
    /// an island with none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unlocks: Option<String>,
    /// The chest on its card (`crate::quests::island_chest`): the shells the
    /// crossing earned and the bonus on top. Only on an island's first
    /// crossing, and on Andaman's first lap, as on Mobile, and only once
    /// daily quests are on; absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chest: Option<crate::quests::IslandChest>,
    /// The friend who waits on the island it brought the learner to
    /// (`crate::pets::friend_on_arrival`), for the card to say so: absent
    /// for an island no friend lives on, a lap of Andaman, a learner with no
    /// pet yet, and one they have met.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friend: Option<crate::pets::FriendWaiting>,
}

/// An island as the map shows it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PathIsland {
    pub name: String,
    pub stops: u32,
    /// What crossing it took, once it is crossed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crossed: Option<IslandStats>,
    /// Passed by without being stepped onto, as a learner already far along
    /// when an island was added before theirs would be.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bypassed: bool,
}

/// Where the learner is on the map: Ella Mobile's `PathView`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PathView {
    /// The island they are on, by its place on the route.
    pub island: usize,
    pub islands: Vec<PathIsland>,
    /// The stops cleared on it.
    pub walked: u32,
    /// The way to the next stop: successful talks towards Ella's next
    /// lesson, 0 to `LESSON_AFTER`; at `LESSON_AFTER` once it is ready.
    pub part: u32,
    /// Ella has a lesson ready: the learner stands on the next stop.
    pub ready: bool,
    /// Successful talks until she has, as [`LessonNow::talks_left`]; absent
    /// where there is no counting them, and the map shows no count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub talks_left: Option<u32>,
    pub goals: Vec<GoalView>,
    /// Crossed, with nowhere further to go. Never on Andaman, which repeats.
    pub done: bool,
    /// On Andaman, the lap they are on, from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lap: Option<u32>,
}

/// Where the learner is with Ella's lessons, as Home shows it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LessonNow {
    /// She has one ready.
    pub ready: bool,
    /// Successful talks until she has (`lesson::talks_to_lesson`).
    pub talks_left: Option<u32>,
}

/// What a learner can move today: whether News talk is open to them. Word
/// builder always is on the laptop, so it stands in where News is not.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Offered {
    pub news: bool,
}

/// The place on the route of the furthest island the learner has stepped
/// onto; `None` before any.
pub fn reached(rows: &[IslandRow]) -> Option<usize> {
    ISLANDS.iter().rposition(|island| rows.iter().any(|row| row.island == island.id))
}

/// The island the learner should step onto now, and the words it counts
/// from: the first, from none, when they are first shown the map; the one
/// after the last they crossed, from those theirs now (`yours`), should
/// there be one they have not stepped onto. `None` when they are where they
/// should be.
pub fn to_step_onto(rows: &[IslandRow], yours: u32) -> Option<(u32, u32)> {
    let Some(index) = reached(rows) else {
        return Some((ISLANDS[0].id, 0));
    };
    let last = row_of(rows, ISLANDS[index].id)?;
    if !last.crossed {
        return None;
    }
    ISLANDS.get(index + 1).map(|next| (next.id, yours))
}

/// The island the learner is on, by its place on the route, and its row;
/// `None` before they are shown the map.
pub fn here(rows: &[IslandRow]) -> Option<(usize, &IslandRow)> {
    let index = reached(rows)?;
    Some((index, row_of(rows, ISLANDS[index].id)?))
}

/// Whether talks since the learner stepped onto `index` count only those
/// finished: on Andaman, where a lap's boundary must not take in a talk begun
/// before it.
pub fn finished_only(index: usize) -> bool {
    ISLANDS[index] == ANDAMAN
}

/// The learner's path. `rows` are their islands, stepped onto as
/// [`to_step_onto`] says; `yours` the words theirs now; `talks` theirs since
/// they stepped onto the island they are on (`finished_only` for it).
pub fn path(rows: &[IslandRow], yours: u32, talks: &[KindTalks], lesson: LessonNow, offered: Offered) -> Option<PathView> {
    let (index, here) = here(rows)?;
    let island = ISLANDS[index];
    let andaman = island == ANDAMAN;
    let done = here.crossed && !andaman;
    let after = crate::lesson::LESSON_AFTER;
    let towards = lesson.talks_left.map_or(0, |left| after.saturating_sub(left));
    let walked = if done { island.stops } else { lessons_taken(talks).min(island.stops) };
    Some(PathView {
        island: index,
        islands: ISLANDS
            .iter()
            .enumerate()
            .map(|(i, each)| {
                let entry = row_of(rows, each.id);
                PathIsland {
                    name: each.name.to_owned(),
                    stops: each.stops,
                    crossed: entry.filter(|row| row.crossed).map(|row| kept_stats(row.stats.as_deref())),
                    bypassed: i < index && entry.is_none(),
                }
            })
            .collect(),
        walked,
        part: if lesson.ready { after } else { towards.min(after) },
        ready: lesson.ready,
        talks_left: lesson.talks_left,
        goals: goals_of(&island, yours, talks, here, offered),
        done,
        lap: andaman.then_some(here.laps + 1),
    })
}

/// Whether the learner's path on the island they are on is walked and its
/// talks had: the cheap part of [`crossing`], asked first so their words
/// are counted only when this talk, of kind `ended`, could be the one. On an
/// island with a game only a talk of it can.
pub fn walked_and_talked(rows: &[IslandRow], talks: &[KindTalks], offered: Offered, ended: &str) -> bool {
    let Some((index, here)) = here(rows) else {
        return false;
    };
    let island = ISLANDS[index];
    if here.crossed && island != ANDAMAN {
        return false;
    }
    if island.game.is_some_and(|game| game != ended) {
        return false;
    }
    lessons_taken(talks) >= island.stops && moved_by(talks, goal_mode(&island, offered)) >= island.talks
}

/// How the island the learner is on is crossed now, if every goal is met.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrossNow {
    /// The crossing, as the recap shows it.
    pub crossing: Crossing,
    /// Its row's island, and on Andaman the laps it had.
    pub island: u32,
    pub laps: u32,
    pub andaman: bool,
    /// The island stepped onto next, by its id; `None` on Andaman.
    pub next: Option<u32>,
    /// The words theirs now, which the next island or lap counts from.
    pub yours: u32,
}

/// The crossing the talk that has just ended, of kind `ended`, makes, if the
/// island the learner is on now has its path walked and every goal met;
/// `None` otherwise. The island's game is no goal to meet first: it is this
/// very talk. Arguments as for [`path`].
pub fn crossing(rows: &[IslandRow], yours: u32, talks: &[KindTalks], offered: Offered, ended: &str) -> Option<CrossNow> {
    if !walked_and_talked(rows, talks, offered, ended) {
        return None;
    }
    let (index, here) = here(rows)?;
    let island = ISLANDS[index];
    let goals = goals_of(&island, yours, talks, here, offered);
    if !goals.iter().all(|goal| Some(goal.kind.as_str()) == island.game || goal.have >= goal.need) {
        return None;
    }
    let andaman = island == ANDAMAN;
    Some(CrossNow {
        crossing: Crossing {
            island: index,
            name: island.name.to_owned(),
            stats: stats_of(talks, yours.saturating_sub(here.entered_words)),
            lap: andaman.then_some(here.laps + 1),
            unlocks: island.game.map(str::to_owned),
            chest: None,
            friend: None,
        },
        island: here.island,
        laps: here.laps,
        andaman,
        next: if andaman { None } else { ISLANDS.get(index + 1).map(|next| next.id) },
        yours,
    })
}

/// What crossing `island` takes besides its path, and how far the learner is.
fn goals_of(island: &Island, yours: u32, talks: &[KindTalks], here: &IslandRow, offered: Offered) -> Vec<GoalView> {
    let mode = goal_mode(island, offered);
    let (have, need) = if *island == ANDAMAN && here.laps > 0 {
        (yours.saturating_sub(here.entered_words), REPEAT_WORDS)
    } else {
        (yours, island.words)
    };
    let mut goals = vec![
        GoalView { kind: WORDS_GOAL.into(), have, need },
        GoalView { kind: mode.kind().into(), have: moved_by(talks, mode), need: island.talks },
    ];
    // The island's own game, played last: one talk of it, which crosses the
    // island. So none counts before that talk, and one played early leaves
    // it still to play.
    if let Some(game) = island.game {
        goals.push(GoalView { kind: game.into(), have: 0, need: 1 });
    }
    goals
}

/// The mode of an island's other goal for this learner: one they can move
/// today. News talk where it is open to them; otherwise Word builder stands
/// in, for as many talks.
fn goal_mode(island: &Island, offered: Offered) -> Mode {
    match island.mode {
        Mode::News if offered.news => Mode::News,
        _ => Mode::Word,
    }
}

fn row_of(rows: &[IslandRow], id: u32) -> Option<&IslandRow> {
    rows.iter().find(|row| row.island == id)
}

/// The lessons taken among `talks`: those that were successful talks themselves.
fn lessons_taken(talks: &[KindTalks]) -> u32 {
    talks.iter().find(|t| t.kind == LESSON_KIND).map_or(0, |t| t.counted)
}

/// How many of `talks` move a goal of `mode`: its own talks the learner
/// answered in, and for News talk Word builder talks too, so a laptop that
/// never gets a story from the proxy can still meet it.
fn moved_by(talks: &[KindTalks], mode: Mode) -> u32 {
    match mode {
        Mode::Word => spoken_in(talks, WORD_KIND),
        Mode::News => spoken_in(talks, NEWS_KIND) + spoken_in(talks, WORD_KIND),
    }
}

/// How many talks of `kind` among `talks` the learner answered in.
fn spoken_in(talks: &[KindTalks], kind: &str) -> u32 {
    talks.iter().find(|t| t.kind == kind).map_or(0, |t| t.spoken)
}

/// What an island took: `talks` are those since the learner stepped on,
/// `words` those won on it.
fn stats_of(talks: &[KindTalks], words: u32) -> IslandStats {
    let listened: u64 = talks.iter().map(|t| t.listening_ms).sum();
    IslandStats {
        talks: talks
            .iter()
            .filter(|t| t.kind != LESSON_KIND && t.kind != PLACEMENT_KIND)
            .map(|t| t.spoken)
            .sum(),
        lessons: lessons_taken(talks),
        words,
        minutes: ((listened as f64) / 60_000.0).round() as u32,
    }
}

/// A crossing's stats as they were kept, read back. Anything unreadable is
/// none, so a bad row costs a number on a card, never the map.
pub fn kept_stats(text: Option<&str>) -> IslandStats {
    let value: serde_json::Value = text.and_then(|text| serde_json::from_str(text).ok()).unwrap_or_default();
    let count = |key: &str| {
        value
            .get(key)
            .and_then(serde_json::Value::as_f64)
            .filter(|n| n.is_finite() && *n > 0.0)
            .map_or(0, |n| n.round() as u32)
    };
    IslandStats {
        talks: count("talks"),
        lessons: count("lessons"),
        words: count("words"),
        minutes: count("minutes"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(island: u32, crossed: bool) -> IslandRow {
        IslandRow { island, entered_seq: 0, entered_words: 0, crossed, stats: None, laps: 0 }
    }

    fn talks(list: &[(&str, u32, u32, u64)]) -> Vec<KindTalks> {
        list.iter()
            .map(|(kind, spoken, counted, ms)| KindTalks {
                kind: (*kind).into(),
                spoken: *spoken,
                counted: *counted,
                listening_ms: *ms,
            })
            .collect()
    }

    const WAITING: LessonNow = LessonNow { ready: false, talks_left: Some(2) };

    #[test]
    fn the_map_is_off_unless_switched_on() {
        assert!(!switched_on(None));
        assert!(!switched_on(Some("")));
        assert!(!switched_on(Some("0")));
        assert!(!switched_on(Some("off")));
        assert!(switched_on(Some("1")));
        assert!(switched_on(Some(" ON ")));
        assert!(switched_on(Some("true")));
    }

    #[test]
    fn the_route_is_mobile_s() {
        let names: Vec<_> = ISLANDS.iter().map(|island| island.name).collect();
        assert_eq!(names.first(), Some(&"Sri Lanka"));
        assert_eq!(names.last(), Some(&"Andaman"));
        assert_eq!(names[7], "Greenland", "after Iceland, kept with the id it was added with");
        assert_eq!(ISLANDS[7].id, 5);
        let mut ids: Vec<_> = ISLANDS.iter().map(|island| island.id).collect();
        ids.sort_unstable();
        assert_eq!(ids, (0..17).collect::<Vec<_>>(), "each id once");
        assert!(ISLANDS.windows(2).all(|pair| pair[0].words < pair[1].words), "the words goal only grows");
        // Madagascar keeps the fourth island's crossing requirements.
        assert_eq!((ISLANDS[3].name, ISLANDS[3].stops, ISLANDS[3].words, ISLANDS[3].talks), ("Madagascar", 5, 80, 3));
    }

    #[test]
    fn a_learner_first_shown_the_map_steps_onto_the_first_island_counting_every_word() {
        assert_eq!(to_step_onto(&[], 37), Some((0, 0)));
        assert_eq!(to_step_onto(&[row(0, false)], 37), None, "seen again, they are where they were");
        assert_eq!(to_step_onto(&[row(0, true)], 37), Some((1, 37)), "a later island counts the words since");
        assert_eq!(to_step_onto(&[row(0, true), row(1, false)], 40), None);
        assert!(path(&[], 0, &[], WAITING, Offered::default()).is_none(), "no path before the map");
    }

    #[test]
    fn a_new_learner_s_path_starts_on_sri_lanka_with_words_from_every_talk() {
        let rows = [row(0, false)];
        // A lesson from before they stepped on is not in `talks`; Ella's own
        // count of talks to her lesson is hers, map or no map.
        let path = path(&rows, 10, &talks(&[("talk", 1, 1, 0)]), LessonNow { ready: false, talks_left: Some(1) }, Offered::default()).unwrap();
        assert_eq!((path.island, path.walked, path.part, path.ready, path.done, path.lap), (0, 0, 1, false, false, None));
        assert_eq!(
            path.goals,
            [
                GoalView { kind: "words".into(), have: 10, need: 10 },
                GoalView { kind: "word".into(), have: 0, need: 1 },
                GoalView { kind: "guess".into(), have: 0, need: 1 },
            ],
            "its game last"
        );
        assert_eq!(path.islands.len(), 17);
        assert!(path.islands.iter().all(|island| island.crossed.is_none() && !island.bypassed));
    }

    #[test]
    fn a_stop_is_two_talks_and_then_ella_s_lesson() {
        let rows = [row(0, false)];
        let at = |talks: &[KindTalks], lesson| {
            let path = path(&rows, 0, talks, lesson, Offered::default()).unwrap();
            (path.walked, path.part, path.ready)
        };
        assert_eq!(at(&[], WAITING), (0, 0, false));
        assert_eq!(at(&[], LessonNow { ready: false, talks_left: Some(1) }), (0, 1, false));
        assert_eq!(at(&[], LessonNow { ready: true, talks_left: None }), (0, 2, true));
        // A lesson left before it counted clears nothing; one that counted does.
        assert_eq!(at(&talks(&[("lesson", 1, 0, 0)]), LessonNow { ready: true, talks_left: None }), (0, 2, true));
        assert_eq!(at(&talks(&[("lesson", 1, 1, 0)]), WAITING), (1, 0, false));
        // Lessons past the island's last stop walk no further.
        assert_eq!(at(&talks(&[("lesson", 6, 6, 0)]), WAITING).0, 4);
        // No lesson Ella can teach: nothing to count towards.
        assert_eq!(at(&[], LessonNow::default()), (0, 0, false));
    }

    #[test]
    fn the_window_is_told_the_talks_left_and_told_nothing_where_there_is_no_count() {
        let rows = [row(0, false)];
        let sent = |lesson| serde_json::to_value(path(&rows, 0, &[], lesson, Offered::default()).unwrap()).unwrap();
        assert_eq!(sent(WAITING)["talks_left"], 2);
        assert_eq!(sent(LessonNow { ready: false, talks_left: Some(1) })["talks_left"], 1);
        // Ready, and with no lesson Ella can teach, there is no count: part 0
        // alone would read as two talks to go.
        assert!(sent(LessonNow { ready: true, talks_left: None }).get("talks_left").is_none());
        let none = sent(LessonNow::default());
        assert!(none.get("talks_left").is_none());
        assert_eq!(none["part"], 0);
    }

    #[test]
    fn an_island_s_other_goal_is_news_talk_where_it_is_open_and_word_builder_otherwise() {
        let rows = [row(0, true), row(1, true), row(2, false)];
        let had = talks(&[("news", 1, 0, 0), ("word", 2, 0, 0)]);
        let goal = |news| path(&rows, 50, &had, WAITING, Offered { news }).unwrap().goals[1].clone();
        // News talk counts its own talks and Word builder's.
        assert_eq!(goal(true), GoalView { kind: "news".into(), have: 3, need: 1 });
        assert_eq!(goal(false), GoalView { kind: "word".into(), have: 2, need: 1 });
    }

    #[test]
    fn a_learner_who_never_gets_a_story_still_meets_the_news_goal_with_word_builder() {
        // Mauritius, its path walked, with no News talk ever: a laptop that
        // stays offline gets no story from the proxy.
        let rows = [row(0, true), row(1, true), row(2, false)];
        let words_only = talks(&[("lesson", 5, 5, 0), ("word", 2, 0, 0)]);
        let goal = path(&rows, 99, &words_only, WAITING, Offered { news: true }).unwrap().goals[1].clone();
        assert_eq!(goal, GoalView { kind: "news".into(), have: 2, need: ISLANDS[2].talks });
        assert!(walked_and_talked(&rows, &words_only, Offered { news: true }, "lesson"));
        assert!(crossing(&rows, 99, &words_only, Offered { news: true }, "lesson").is_some());
        // Word builder still counts only its own talks.
        assert_eq!(moved_by(&talks(&[("news", 3, 0, 0), ("word", 1, 0, 0)]), Mode::Word), 1);
    }

    #[test]
    fn the_maldives_is_crossed_by_word_chain_once_every_other_goal_is_met() {
        let rows = [row(0, true), row(1, false)];
        let had = talks(&[("lesson", 4, 4, 60_000), ("word", 2, 0, 60_000), ("talk", 2, 2, 60_000), ("placement", 1, 0, 0)]);
        // Every other goal met: the last lesson, a word talk or a talk cannot cross it.
        for ended in ["lesson", "word", "talk", "guess"] {
            assert!(!walked_and_talked(&rows, &had, Offered::default(), ended), "{ended}");
            assert!(crossing(&rows, 25, &had, Offered::default(), ended).is_none(), "{ended}");
        }
        // Its game, last: none counts before the talk that crosses.
        let goals = path(&rows, 25, &had, WAITING, Offered::default()).unwrap().goals;
        assert_eq!(goals[2], GoalView { kind: "chain".into(), have: 0, need: 1 });
        // Short of words: not yet.
        assert!(crossing(&rows, 24, &had, Offered::default(), "chain").is_none());
        // Short of a lesson: not yet, words or no.
        let short = talks(&[("lesson", 4, 3, 0), ("word", 2, 0, 0)]);
        assert!(!walked_and_talked(&rows, &short, Offered::default(), "chain"));
        assert!(crossing(&rows, 99, &short, Offered::default(), "chain").is_none());
        // Short of Word talks: not yet.
        assert!(crossing(&rows, 99, &talks(&[("lesson", 4, 4, 0), ("word", 1, 0, 0)]), Offered::default(), "chain").is_none());

        let crossed = crossing(&rows, 25, &had, Offered::default(), "chain").unwrap();
        assert_eq!(
            crossed.crossing,
            Crossing {
                island: 1,
                name: "Maldives".into(),
                stats: IslandStats { talks: 4, lessons: 4, words: 25, minutes: 3 },
                lap: None,
                unlocks: Some("chain".into()),
                chest: None,
                friend: None,
            }
        );
        assert_eq!((crossed.island, crossed.next, crossed.andaman, crossed.yours), (1, Some(2), false, 25));
        // Crossed, it is not crossed again.
        assert!(crossing(&[row(0, true), row(1, true)], 25, &had, Offered::default(), "chain").is_none());
    }

    #[test]
    fn sri_lanka_is_crossed_only_by_its_game_once_everything_else_is_done() {
        let rows = [row(0, false)];
        let had = talks(&[("lesson", 4, 4, 0), ("word", 1, 0, 0), ("guess", 2, 0, 0)]);
        // Every other goal met: a lesson, a word talk or a talk cannot cross it.
        for ended in ["lesson", "word", "talk"] {
            assert!(!walked_and_talked(&rows, &had, Offered::default(), ended), "{ended}");
            assert!(crossing(&rows, 10, &had, Offered::default(), ended).is_none(), "{ended}");
        }
        // A game played while the rest is still to do crosses nothing.
        assert!(crossing(&rows, 9, &had, Offered::default(), "guess").is_none(), "short of words");
        let short = talks(&[("lesson", 4, 3, 0), ("word", 1, 0, 0)]);
        assert!(crossing(&rows, 10, &short, Offered::default(), "guess").is_none(), "short of a lesson");
        // Games played before count for nothing: the goal waits for this one.
        let path = path(&rows, 10, &had, WAITING, Offered::default()).unwrap();
        assert_eq!(path.goals[2], GoalView { kind: "guess".into(), have: 0, need: 1 });

        let crossed = crossing(&rows, 10, &had, Offered::default(), "guess").unwrap();
        assert_eq!((crossed.crossing.name.as_str(), crossed.next), ("Sri Lanka", Some(1)));
        assert_eq!(crossed.crossing.unlocks.as_deref(), Some("guess"), "Guess it joins Home");
        assert_eq!(crossed.crossing.stats.talks, 3, "the games count among its talks");
        // The Maldives ends in Word chain; no island after it has a game.
        assert_eq!(ISLANDS[1].game, Some("chain"));
        assert!(ISLANDS[2..].iter().all(|island| island.game.is_none()));
    }

    #[test]
    fn a_crossed_island_shows_what_it_took_and_one_passed_by_is_bypassed() {
        let mut first = row(0, true);
        first.stats = Some(r#"{"talks":3,"lessons":4,"words":10,"minutes":2.4}"#.into());
        let rows = [first, row(2, false)];
        let path = path(&rows, 60, &[], WAITING, Offered::default()).unwrap();
        assert_eq!(path.island, 2);
        assert_eq!(path.islands[0].crossed, Some(IslandStats { talks: 3, lessons: 4, words: 10, minutes: 2 }));
        assert!(path.islands[1].bypassed);
        assert!(!path.islands[2].bypassed && path.islands[2].crossed.is_none());
    }

    #[test]
    fn kept_stats_that_cannot_be_read_are_none() {
        assert_eq!(kept_stats(None), IslandStats::default());
        assert_eq!(kept_stats(Some("not json")), IslandStats::default());
        assert_eq!(kept_stats(Some(r#"{"talks":-2,"words":"ten"}"#)), IslandStats::default());
    }

    #[test]
    fn andaman_repeats_in_laps_of_ten_new_words() {
        let mut rows: Vec<IslandRow> = ISLANDS[..16].iter().map(|island| row(island.id, true)).collect();
        rows.push(IslandRow { island: 16, entered_seq: 40, entered_words: 200, crossed: false, stats: None, laps: 0 });
        let first = path(&rows, 200, &[], WAITING, Offered::default()).unwrap();
        assert_eq!((first.island, first.lap, first.done), (16, Some(1), false));
        assert_eq!(first.goals[0], GoalView { kind: "words".into(), have: 200, need: 210 });
        assert!(finished_only(16));
        assert!(!finished_only(15));

        let had = talks(&[("lesson", 5, 5, 0), ("word", 4, 0, 0)]);
        let lap = crossing(&rows, 210, &had, Offered::default(), "lesson").unwrap();
        assert_eq!((lap.andaman, lap.next, lap.laps, lap.crossing.lap), (true, None, 0, Some(1)));
        assert_eq!(lap.crossing.stats.words, 10);

        // After a lap: crossed, yet still walked, with ten new words to win.
        let andaman = rows.last_mut().unwrap();
        andaman.crossed = true;
        andaman.laps = 1;
        andaman.entered_words = 210;
        let second = path(&rows, 215, &[], WAITING, Offered::default()).unwrap();
        assert_eq!((second.lap, second.done, second.walked), (Some(2), false, 0));
        assert_eq!(second.goals[0], GoalView { kind: "words".into(), have: 5, need: 10 });
        assert!(crossing(&rows, 219, &had, Offered::default(), "lesson").is_none());
        assert_eq!(crossing(&rows, 220, &had, Offered::default(), "lesson").unwrap().crossing.lap, Some(2));
        assert_eq!(to_step_onto(&rows, 220), None, "nowhere further to step");
    }
}
