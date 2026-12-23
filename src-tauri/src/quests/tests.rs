//! Daily quests' rules, as Ella Mobile's `quests_test.ts` checks them, and
//! the dice and choices checked against Mobile's own code, number for number.

use super::*;

/// Dice that roll the same every time.
fn always(value: f64) -> impl FnMut() -> f64 {
    move || value
}

const ABLE: Able = Able { xp: true, word: true, revises: false, news: true };

fn quest(kind: QuestKind, need: u32, title: &str) -> Quest {
    Quest { kind, need, title: title.to_owned() }
}

fn kinds(quests: &[Quest]) -> Vec<(QuestKind, u32, &str)> {
    quests.iter().map(|quest| (quest.kind, quest.need, quest.title.as_str())).collect()
}

fn talk(kind: Option<&str>) -> DayTalk {
    DayTalk { kind: kind.map(str::to_owned) }
}

#[test]
fn the_days_three_are_one_a_talk_does_one_of_effort_and_one_that_stretches() {
    assert_eq!(
        kinds(&choose_quests(ABLE, &mut always(0.0))),
        [
            (QuestKind::Word, 1, "Learn today's word"),
            (QuestKind::Xp, 20, "Earn 20 XP"),
            (QuestKind::Lesson, 1, "Finish one of Ella's lessons"),
        ]
    );
    assert_eq!(
        choose_quests(Able { revises: true, ..ABLE }, &mut always(0.0))[0].title,
        "Revise today's words"
    );
    assert_eq!(
        kinds(&choose_quests(ABLE, &mut always(0.99))),
        [
            (QuestKind::News, 1, "Talk about today's news"),
            (QuestKind::Xp, 40, "Earn 40 XP"),
            (QuestKind::Talks, 3, "Have 3 talks"),
        ]
    );
}

#[test]
fn with_less_to_choose_from_the_quests_are_what_is_left_never_one_asked_twice() {
    // Neither today's word nor news: a talk does the first.
    assert_eq!(
        kinds(&choose_quests(Able { word: false, news: false, ..ABLE }, &mut always(0.99))),
        [
            (QuestKind::Talks, 1, "Have a talk with Ella"),
            (QuestKind::Xp, 40, "Earn 40 XP"),
            (QuestKind::Lesson, 1, "Finish one of Ella's lessons"),
        ]
    );
    // No XP to see: two talks, and so the stretch is a lesson.
    assert_eq!(
        kinds(&choose_quests(Able { xp: false, ..ABLE }, &mut always(0.99))),
        [
            (QuestKind::News, 1, "Talk about today's news"),
            (QuestKind::Talks, 2, "Have 2 talks"),
            (QuestKind::Lesson, 1, "Finish one of Ella's lessons"),
        ]
    );
    // Nothing but talks and lessons: two quests.
    let nothing = Able { xp: false, word: false, revises: false, news: false };
    assert_eq!(
        kinds(&choose_quests(nothing, &mut always(0.0))),
        [
            (QuestKind::Talks, 1, "Have a talk with Ella"),
            (QuestKind::Lesson, 1, "Finish one of Ella's lessons"),
        ]
    );
}

/// What Mobile's own `diceFor` rolls, three times, for these two, run in
/// Node from `quests.ts` at 84344479.
const MOBILE_ROLLS: [(&str, &str, [f64; 3]); 5] = [
    ("learner-1", "2026-07-22", [0.17987465835176408, 0.1325713787227869, 0.29776069265790284]),
    ("learner-1", "2026-07-23", [0.0398338483646512, 0.43066782085224986, 0.300410526804626]),
    ("learner-2", "2026-07-22", [0.6315011316910386, 0.1497336884494871, 0.1166596869006753]),
    (
        "7f3c9a2e-1b4d-4e8f-9a6c-2d5e8f1a3b7c",
        "2026-12-22",
        [0.36203706660307944, 0.11035584518685937, 0.32153933495283127],
    ),
    // A name beyond ASCII, as JavaScript reads it a UTF-16 unit at a time.
    ("Ānanya", "2026-12-22", [0.5426862300373614, 0.44919194793328643, 0.43043864239007235]),
];

#[test]
fn the_dice_roll_as_mobiles_do_number_for_number() {
    for (learner, day, rolls) in MOBILE_ROLLS {
        let mut dice = dice_for(learner, day);
        assert_eq!([dice(), dice(), dice()], rolls, "{learner} on {day}");
    }
}

#[test]
fn a_learners_dice_roll_the_same_on_a_day_and_differently_on_another() {
    let roll = |mut dice: Box<dyn FnMut() -> f64>| [dice(), dice(), dice()];
    let on = |learner: &'static str, day: &'static str| Box::new(dice_for(learner, day));
    assert_eq!(roll(on("learner-1", "2026-07-22")), roll(on("learner-1", "2026-07-22")));
    assert_ne!(roll(on("learner-1", "2026-07-22")), roll(on("learner-1", "2026-07-23")));
    assert_ne!(roll(on("learner-1", "2026-07-22")), roll(on("learner-2", "2026-07-22")));
    for value in roll(on("learner-1", "2026-07-22")) {
        assert!((0.0..1.0).contains(&value));
    }
}

/// A learner, a day, what they can do, and the three quests Mobile gives them.
type Given = (&'static str, &'static str, Able, [(QuestKind, u32, &'static str); 3]);

#[test]
fn the_same_learner_on_the_same_day_is_given_the_quests_mobile_would_give() {
    // Mobile's `chooseQuests(able, diceFor(learner, day))`, run in Node.
    let revising = Able { revises: true, ..ABLE };
    let cases: [Given; 3] = [
        (
            "learner-1",
            "2026-07-22",
            ABLE,
            [
                (QuestKind::Word, 1, "Learn today's word"),
                (QuestKind::Xp, 20, "Earn 20 XP"),
                (QuestKind::Lesson, 1, "Finish one of Ella's lessons"),
            ],
        ),
        (
            "learner-2",
            "2026-07-22",
            revising,
            [
                (QuestKind::News, 1, "Talk about today's news"),
                (QuestKind::Xp, 20, "Earn 20 XP"),
                (QuestKind::Lesson, 1, "Finish one of Ella's lessons"),
            ],
        ),
        (
            "7f3c9a2e-1b4d-4e8f-9a6c-2d5e8f1a3b7c",
            "2026-12-22",
            Able { news: false, ..revising },
            [
                (QuestKind::Word, 1, "Revise today's words"),
                (QuestKind::Xp, 20, "Earn 20 XP"),
                (QuestKind::Lesson, 1, "Finish one of Ella's lessons"),
            ],
        ),
    ];
    for (learner, day, able, expected) in cases {
        assert_eq!(kinds(&choose_quests(able, &mut dice_for(learner, day))), expected, "{learner}");
    }
    let nothing = Able { xp: false, word: false, revises: false, news: false };
    assert_eq!(
        kinds(&choose_quests(nothing, &mut dice_for("learner-1", "2026-07-23"))),
        [
            (QuestKind::Talks, 1, "Have a talk with Ella"),
            (QuestKind::Lesson, 1, "Finish one of Ella's lessons"),
        ]
    );
}

#[test]
fn kept_quests_read_back_as_they_were_and_what_cannot_be_read_is_left_out() {
    let kept = vec![quest(QuestKind::Talks, 2, "Have 2 talks")];
    assert_eq!(read_quests(&serde_json::to_string(&kept).unwrap()), kept);
    let mixed = serde_json::json!([
        { "kind": "match", "need": 1, "title": "Play a Word battle" },
        { "kind": "xp", "need": 0, "title": "Earn no XP" },
        { "kind": "xp", "need": 1.5, "title": "Earn some XP" },
        { "kind": "lesson", "need": 1, "title": " " },
        null,
        { "kind": "talks", "need": 2, "title": "Have 2 talks" },
    ]);
    assert_eq!(read_quests(&mixed.to_string()), kept);
    assert_eq!(read_quests("not json"), []);
    assert_eq!(read_quests(r#"{"kind":"talks"}"#), []);
}

#[test]
fn how_far_a_learner_is_with_each_quest_from_the_days_talks_and_xp() {
    let talks = [
        talk(Some("placement")),
        talk(Some("lesson")),
        talk(Some("word")),
        talk(None),
    ];
    let have = |kind| have_of(&quest(kind, 1, ""), &talks, 17);
    assert_eq!(have(QuestKind::Talks), 3, "the level check aside");
    assert_eq!(have(QuestKind::Xp), 17);
    assert_eq!(have(QuestKind::Lesson), 1);
    assert_eq!(have(QuestKind::Word), 1);
    assert_eq!(have(QuestKind::News), 0);
}

const TALK: (QuestKind, u32, &str) = (QuestKind::Talks, 1, "Have a talk with Ella");
const XP: (QuestKind, u32, &str) = (QuestKind::Xp, 1, "Earn 1 XP");
const DAY_WORD: (QuestKind, u32, &str) = (QuestKind::Word, 1, "Learn today's word");

fn day_of(quests: &[(QuestKind, u32, &str)]) -> Vec<Quest> {
    quests.iter().map(|&(kind, need, title)| quest(kind, need, title)).collect()
}

#[test]
fn talks_tick_the_days_quests_off_and_each_talks_end_says_which() {
    let quests = day_of(&[TALK, XP, DAY_WORD]);
    // A talk earning one XP finishes the talk and the XP.
    let first = [talk(None)];
    assert_eq!(
        finished_by(&quests, &[], 0, &first, 1),
        [QuestKind::Talks, QuestKind::Xp]
    );
    let after = standing("2026-07-22", &quests, &first, 1, None);
    assert_eq!(
        after.quests,
        [
            QuestView { kind: QuestKind::Talks, need: 1, title: TALK.2.into(), have: 1, done: true },
            QuestView { kind: QuestKind::Xp, need: 1, title: XP.2.into(), have: 1, done: true },
            QuestView { kind: QuestKind::Word, need: 1, title: DAY_WORD.2.into(), have: 0, done: false },
        ]
    );
    assert_eq!(after.chest, Chest { state: ChestState::Locked, shells: None });

    // Today's word, the last of the three: the chest is ready.
    let second = [talk(None), talk(Some("word"))];
    assert_eq!(finished_by(&quests, &first, 1, &second, 1), [QuestKind::Word]);
    let ready = standing("2026-07-22", &quests, &second, 1, None);
    assert_eq!(ready.chest, Chest { state: ChestState::Ready, shells: None });

    // A talk after it finishes nothing more.
    let third = [talk(None), talk(Some("word")), talk(None)];
    assert_eq!(finished_by(&quests, &second, 1, &third, 1), []);

    // Opened, it says what it held.
    let open = standing("2026-07-22", &quests, &third, 1, Some(15));
    assert_eq!(open.chest, Chest { state: ChestState::Open, shells: Some(15) });
}

#[test]
fn have_is_held_to_need_and_a_day_without_quests_has_no_chest_to_open() {
    let quests = day_of(&[(QuestKind::Xp, 20, "Earn 20 XP")]);
    let view = standing("2026-07-22", &quests, &[], 35, None);
    assert_eq!((view.quests[0].have, view.quests[0].done), (20, true));
    assert_eq!(standing("2026-07-22", &[], &[talk(None)], 50, None).chest.state, ChestState::Locked);
}

#[test]
fn the_window_is_sent_the_names_mobiles_app_reads() {
    let quests = day_of(&[TALK]);
    let after = QuestsAfterTalk {
        view: standing("2026-07-22", &quests, &[talk(None)], 0, None),
        finished: vec![QuestKind::Talks],
    };
    assert_eq!(
        serde_json::to_value(&after).unwrap(),
        serde_json::json!({
            "day": "2026-07-22",
            "quests": [{ "kind": "talks", "need": 1, "title": "Have a talk with Ella", "have": 1, "done": true }],
            "chest": { "state": "ready" },
            "finished": ["talks"],
        })
    );
    let open = standing("2026-07-22", &quests, &[], 0, Some(12));
    assert_eq!(
        serde_json::to_value(open.chest).unwrap(),
        serde_json::json!({ "state": "open", "shells": 12 })
    );
}

#[test]
fn the_days_chest_holds_ten_shells_and_up_to_ten_more() {
    assert_eq!(daily_chest_shells(0.0), CHEST_SHELLS);
    assert_eq!(daily_chest_shells(0.5), CHEST_SHELLS + 5);
    assert_eq!(daily_chest_shells(0.999), CHEST_SHELLS + CHEST_BONUS);
}

#[test]
fn todays_chest_and_yesterdays_can_be_opened_and_none_from_before() {
    assert!(chest_still_open("2026-12-22", "2026-12-22"));
    assert!(chest_still_open("2026-12-21", "2026-12-22"));
    assert!(chest_still_open("2026-12-31", "2027-01-01"));
    assert!(!chest_still_open("2026-12-20", "2026-12-22"));
    assert!(!chest_still_open("2026-12-23", "2026-12-22"));
    assert!(!chest_still_open("yesterday", "2026-12-22"));
}

#[test]
fn an_islands_chest_holds_its_shells_and_a_bonus_at_random() {
    assert_eq!(island_chest(0.0), IslandChest { shells: ISLAND_SHELLS, bonus: 0, souvenir: None });
    assert_eq!(island_chest(0.999), IslandChest { shells: ISLAND_SHELLS, bonus: 10, souvenir: None });
    assert_eq!(island_chest(0.5), IslandChest { shells: ISLAND_SHELLS, bonus: 5, souvenir: None });
}

const NEWS_QUEST: (QuestKind, u32, &str) = (QuestKind::News, 1, "Talk about today's news");

#[test]
fn a_news_quest_with_no_story_to_talk_about_is_todays_word_so_the_chest_never_waits_on_one() {
    let quests = day_of(&[NEWS_QUEST, XP, TALK]);
    // No story (offline, none told yet, or one talked about on another
    // day): today's word instead, as Home offers it; the rest as kept.
    assert_eq!(
        kinds(&as_doable(quests.clone(), &[], false, true)),
        [(QuestKind::Word, 1, "Revise today's words"), XP, TALK]
    );
    assert_eq!(kinds(&as_doable(quests.clone(), &[], false, false))[0], DAY_WORD);
    // With a story, the news as kept.
    assert_eq!(kinds(&as_doable(quests.clone(), &[], true, true)), [NEWS_QUEST, XP, TALK]);
    // Done, it stays the news, story or not.
    let news = [talk(Some(NEWS))];
    assert_eq!(kinds(&as_doable(quests.clone(), &news, false, true))[0], NEWS_QUEST);
    // Today's word done in its place stays done when a story comes after.
    let word = [talk(Some(WORD))];
    let done = as_doable(quests.clone(), &word, true, true);
    assert_eq!(kinds(&done)[0], (QuestKind::Word, 1, "Revise today's words"));
    assert!(standing("2026-12-23", &done, &word, 1, None).quests[0].done);
    // A day without a news quest is as kept.
    let other = day_of(&[DAY_WORD, XP, TALK]);
    assert_eq!(as_doable(other.clone(), &[], false, true), other);
}
