//! Mobile's `tests/pets_test.ts`, case for case, for the rules alone: what
//! the tables keep is the backend's to test.

use std::collections::{BTreeMap, HashSet};

use chrono::{DateTime, Duration, TimeZone, Utc};

use super::*;

const MONDAY: &str = "2026-11-02";

fn at(day: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 2, 9, 0, 0).unwrap() + Duration::days(day)
}

fn on(day: i64) -> String {
    at(day).format("%Y-%m-%d").to_string()
}

fn a2(step: u8) -> Position {
    Position::new("A2", step)
}

fn title(step: u8) -> String {
    curriculum::step(&a2(step)).unwrap().title.clone()
}

/// A learner who chose `animal` on day 0, and has met no other friend.
fn pet(animal: &str) -> KeptPet {
    KeptPet {
        animal: animal.into(),
        wears: BTreeMap::new(),
        friends: vec![Met {
            animal: animal.into(),
            at: at(0),
            on: on(0),
        }],
        away: Vec::new(),
        growth: Vec::new(),
    }
}

/// A step finished on day `day`, as the talk that finished it keeps it.
fn grow(pet: &mut KeptPet, day: i64) {
    let step = u8::try_from(pet.growth.len() % 5 + 1).unwrap();
    pet.growth.push(Growth {
        at: at(day),
        on: on(day),
        step: a2(step),
    });
}

/// Choosing `animal`, kept as the backend keeps it on day `day`.
fn switch_to(pet: &mut KeptPet, animal: &str, day: i64, meet_only: bool) {
    if pet.met(animal).is_none() {
        pet.friends.push(Met {
            animal: animal.into(),
            at: at(day),
            on: on(day),
        });
    }
    if meet_only {
        return;
    }
    pet.away.retain(|left| left.animal != pet.animal);
    pet.away.push(Left {
        animal: pet.animal.clone(),
        at: at(day),
    });
    pet.animal = animal.into();
}

fn days_from(start: &str, count: i64) -> Vec<String> {
    let first = NaiveDate::parse_from_str(start, "%Y-%m-%d").unwrap();
    (0..count)
        .map(|day| (first + Duration::days(day)).format("%Y-%m-%d").to_string())
        .collect()
}

fn ids(things: &[&Thing]) -> Vec<&'static str> {
    things.iter().map(|thing| thing.id).collect()
}

fn refused<T: std::fmt::Debug>(result: EllaResult<T>) -> String {
    result.expect_err("refused").to_string()
}

fn friend<'a>(friends: &'a [FriendView], id: &str) -> &'a FriendView {
    friends.iter().find(|friend| friend.id == id).unwrap()
}

fn grew_away_of(friends: &[FriendView]) -> BTreeMap<&'static str, u32> {
    friends
        .iter()
        .filter_map(|friend| friend.grew_away.map(|times| (friend.id, times)))
        .collect()
}

fn earned(island: usize, crossed: &[u32], streak: u32) -> Earned {
    Earned {
        island,
        crossed: crossed.iter().copied().collect(),
        streak,
    }
}

fn wears(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(slot, id)| ((*slot).to_owned(), (*id).to_owned()))
        .collect()
}

/// The route's place of the island with id `id`.
fn route_of(id: u32) -> usize {
    ISLANDS.iter().position(|island| island.id == id).unwrap()
}

// ------------------------------------------------------------ shells

#[test]
fn a_learner_starts_with_shells_for_the_cheapest_thing_in_the_shop() {
    assert_eq!(shells_of(0), 20);
    let cheapest = CLOSET.iter().filter_map(|thing| match thing.source {
        Source::Shop(price) => Some(i64::from(price)),
        _ => None,
    });
    assert_eq!(cheapest.min(), Some(SHELLS_TO_START));
    assert_eq!(too_few(1), "You need 1 more shell.");
    assert_eq!(too_few(30), "You need 30 more shells.");
}

#[test]
fn the_days_first_talk_earns_shells_by_the_day_and_a_talk_turned_to_support_none() {
    let talk = TalkDone {
        id: "talk-1".into(),
        ..TalkDone::default()
    };
    assert_eq!(
        earnings(&talk, MONDAY),
        vec![Earning {
            reason: DAY_REASON,
            of: MONDAY.into(),
            shells: EARN_DAY,
            days: None
        }]
    );
    assert_eq!(
        earnings(
            &TalkDone {
                support: true,
                ..talk
            },
            MONDAY
        ),
        Vec::new()
    );
}

#[test]
fn ellas_lesson_a_stop_on_the_map_earns_shells_as_a_successful_talk() {
    let lesson = TalkDone {
        id: "talk-1".into(),
        kind: Some(LESSON_KIND.into()),
        counted: true,
        ..TalkDone::default()
    };
    let stop = Earning {
        reason: STOP_REASON,
        of: "talk-1".into(),
        shells: EARN_STOP,
        days: None,
    };
    assert_eq!(earnings(&lesson, MONDAY)[1], stop);
    // Not a successful talk, or not a lesson: no stop.
    assert_eq!(
        earnings(
            &TalkDone {
                counted: false,
                ..lesson.clone()
            },
            MONDAY
        )
        .len(),
        1
    );
    assert_eq!(
        earnings(
            &TalkDone {
                kind: Some("word_builder".into()),
                ..lesson.clone()
            },
            MONDAY
        )
        .len(),
        1
    );
    // Turned to support, it earns its stop all the same.
    assert_eq!(
        earnings(
            &TalkDone {
                support: true,
                ..lesson
            },
            MONDAY
        ),
        vec![stop]
    );
}

#[test]
fn a_streak_milestone_earns_its_bonus_by_the_day_and_says_its_days() {
    let talk = TalkDone {
        id: "talk-1".into(),
        milestone: Some(7),
        ..TalkDone::default()
    };
    assert_eq!(
        earnings(&talk, MONDAY),
        vec![
            Earning {
                reason: DAY_REASON,
                of: MONDAY.into(),
                shells: EARN_DAY,
                days: None
            },
            Earning {
                reason: MILESTONE_REASON,
                of: MONDAY.into(),
                shells: 15,
                days: Some(7)
            },
        ]
    );
    // A streak that is no milestone earns nothing for it.
    assert_eq!(
        earnings(
            &TalkDone {
                milestone: Some(8),
                ..talk
            },
            MONDAY
        )
        .len(),
        1
    );
}

#[test]
fn only_the_talk_that_makes_the_day_count_reaches_a_milestone() {
    let reached: Vec<u32> = (1..=400)
        .filter_map(|days| milestone_reached(days, false))
        .collect();
    assert_eq!(reached, STREAK_MILESTONES);
    assert_eq!(milestone_reached(3, true), None);
    assert_eq!(
        STREAK_MILESTONES.map(|days| milestone_shells(days).unwrap()),
        [5, 15, 25, 50, 75, 100, 300]
    );
}

#[test]
fn an_island_crossed_and_a_level_finished_earn_shells_the_island_as_its_chest_keeps_it() {
    let talk = TalkDone {
        id: "talk-1".into(),
        kind: Some(LESSON_KIND.into()),
        counted: true,
        crossed: Some(5),
        level_up: Some("A2".into()),
        milestone: Some(3),
        ..TalkDone::default()
    };
    let kept: Vec<(&str, String, u32)> = earnings(&talk, MONDAY)
        .into_iter()
        .map(|earning| (earning.reason, earning.of, earning.shells))
        .collect();
    assert_eq!(
        kept,
        vec![
            (DAY_REASON, MONDAY.to_owned(), 5),
            (MILESTONE_REASON, MONDAY.to_owned(), 5),
            (STOP_REASON, "talk-1".to_owned(), 10),
            (crate::quests::ISLAND_REASON, "5".to_owned(), 30),
            (LEVEL_REASON, "A2".to_owned(), 100),
        ]
    );
}

// ------------------------------------------------------------ streaks

#[test]
fn a_streaks_closet_rewards_unlock_on_the_day_a_run_first_reaches_them() {
    // The third day in a row unlocks the Flame clip, and nothing else.
    assert_eq!(
        ids(&streak_unlocks(&days_from("2026-08-01", 3), "2026-08-03")),
        ["flame"]
    );
    // Two days in, nothing yet.
    assert!(streak_unlocks(&days_from("2026-08-01", 2), "2026-08-02").is_empty());
    // A later run to three days unlocks nothing new: the clip is already theirs.
    let mut again = days_from("2026-08-01", 3);
    again.extend(days_from("2026-08-10", 3));
    assert!(streak_unlocks(&again, "2026-08-12").is_empty());
    // The thirtieth day unlocks the Moon clip.
    assert_eq!(
        ids(&streak_unlocks(&days_from("2026-08-01", 30), "2026-08-30")),
        ["moon"]
    );
}

#[test]
fn the_longest_run_counts_days_in_a_row_each_once() {
    assert_eq!(longest_run(&[]), 0);
    let mut days = days_from("2026-08-30", 4);
    days.extend(days_from("2026-08-01", 2));
    days.push("2026-08-31".into());
    days.push("not a day".into());
    assert_eq!(longest_run(&days), 4);
}

// ------------------------------------------------------------ friends

#[test]
fn ella_introduces_taru_first_and_each_island_unlocks_its_own_friend() {
    assert_eq!(
        friend_state(None, "leopard", "Sri Lanka", 0),
        FriendState::Open
    );
    assert_eq!(
        friend_state(None, "lemur", "Madagascar", 16),
        FriendState::Locked
    );
    assert_eq!(
        refused(choose(None, "lemur", false, 16)),
        "Meet Taru in Sri Lanka first."
    );
    assert_eq!(
        refused(choose(None, "cat", false, 0)),
        "There is no friend like that to choose."
    );
    assert_eq!(choose(None, "leopard", false, 0).unwrap(), Choice::First);

    let mut kept = pet("leopard");
    grow(&mut kept, 1);
    grow(&mut kept, 2);
    for (island, animal) in [(2, "dodo"), (3, "lemur"), (5, "polarbear")] {
        if animal == "polarbear" {
            // The islands put before Greenland have later ids.
            for inserted in [6, 7] {
                let view = friends(Some(&kept), route_of(inserted));
                assert_eq!(friend(&view, "polarbear").state, FriendState::Locked);
            }
        }
        let before = route_of(island) - 1;
        let refusal = refused(choose(Some(&kept), animal, false, before));
        let friend_of = animal_of(animal).unwrap();
        assert_eq!(
            refusal,
            format!("Reach {} to meet {}.", friend_of.from, friend_of.name)
        );
        let reached = route_of(island);
        assert_eq!(
            friend(&friends(Some(&kept), reached), animal).state,
            FriendState::Open
        );
        assert_eq!(
            choose(Some(&kept), animal, true, reached).unwrap(),
            Choice::Meet { switch: false }
        );
        switch_to(&mut kept, animal, 3, true);
        // Met again: nothing changes.
        assert_eq!(
            choose(Some(&kept), animal, true, reached).unwrap(),
            Choice::Nothing
        );
        let view = friends(Some(&kept), reached);
        assert_eq!(
            (friend(&view, animal).state, friend(&view, animal).stage),
            (FriendState::Met, Some(Stage::Baby))
        );
        assert_eq!(kept.animal, "leopard");
        assert_eq!(
            choose(Some(&kept), animal, false, reached).unwrap(),
            Choice::Back(None)
        );
        switch_to(&mut kept, animal, 3, false);
        assert_eq!(
            choose(Some(&kept), animal, false, reached).unwrap(),
            Choice::Nothing
        );
        switch_to(&mut kept, "leopard", 3, false);
    }
}

#[test]
fn tilly_is_met_in_new_zealand_and_waits_there_for_a_learner_with_a_pet() {
    let tilly = animal_of("devil").unwrap();
    assert_eq!(
        (tilly.from, meeting_island(tilly)),
        ("Tasmania", "New Zealand")
    );
    let kept = pet("leopard");
    assert_eq!(
        friend_on_arrival(Some(&kept), "New Zealand").map(|friend| friend.id),
        Some("devil")
    );
    assert_eq!(
        friend_on_arrival(Some(&kept), "Sri Lanka"),
        None,
        "met already"
    );
    assert_eq!(
        friend_on_arrival(Some(&kept), "Maldives"),
        None,
        "no friend lives there"
    );
    assert_eq!(friend_on_arrival(None, "Mauritius"), None, "no pet yet");
}

#[test]
fn every_friend_grows_while_it_is_away_and_coming_back_to_one_that_got_bigger_says_how() {
    let away = |kept: &KeptPet, animal: &str| match choose(Some(kept), animal, false, 16).unwrap() {
        Choice::Back(away) => away,
        _ => None,
    };
    let mut kept = pet("leopard");
    grow(&mut kept, 1);
    // Pip's island reached, and Pip with them: new, so never away.
    assert_eq!(
        choose(Some(&kept), "dodo", false, route_of(2)).unwrap(),
        Choice::Meet { switch: true }
    );
    switch_to(&mut kept, "dodo", 2, false);
    // Two steps with Pip: Taru grows too, away, baby to young.
    grow(&mut kept, 3);
    grow(&mut kept, 4);
    let view = friends(Some(&kept), route_of(2));
    assert_eq!(
        (
            friend(&view, "leopard").state,
            friend(&view, "leopard").stage
        ),
        (FriendState::Met, Some(Stage::Young))
    );
    assert_eq!(
        (friend(&view, "dodo").state, friend(&view, "dodo").stage),
        (FriendState::With, Some(Stage::Young))
    );
    assert_eq!(grew_away_of(&view), BTreeMap::from([("leopard", 2)]));

    // Back to Taru: it grew twice while it was away, baby to young.
    assert_eq!(
        away(&kept, "leopard"),
        Some(PetAway {
            animal: "leopard".into(),
            stage: Stage::Young,
            was: Stage::Baby,
            times: 2
        })
    );
    switch_to(&mut kept, "leopard", 5, false);
    assert_eq!(
        grew_away_of(&friends(Some(&kept), 16)),
        BTreeMap::new(),
        "Pip has only just left"
    );
    // Chosen again, as a choice sent twice is: nothing more to say.
    assert_eq!(
        choose(Some(&kept), "leopard", false, 16).unwrap(),
        Choice::Nothing
    );
    // Pip, after a step with Taru: grew once while away, but is young still.
    grow(&mut kept, 6);
    assert_eq!(grew_away_of(&friends(Some(&kept), 16)), BTreeMap::new());
    assert_eq!(away(&kept, "dodo"), None);
    switch_to(&mut kept, "dodo", 7, false);
    // Back and forth with no step between: nothing grew.
    assert_eq!(away(&kept, "leopard"), None);
    switch_to(&mut kept, "leopard", 8, false);

    // A friend only met has been away since: Kiko grows from then.
    switch_to(&mut kept, "lemur", 9, true);
    grow(&mut kept, 10);
    assert_eq!(grew_away_of(&friends(Some(&kept), 16)), BTreeMap::new());
    grow(&mut kept, 11);
    assert_eq!(
        grew_away_of(&friends(Some(&kept), 16)),
        BTreeMap::from([("lemur", 2)])
    );
    assert_eq!(
        away(&kept, "lemur"),
        Some(PetAway {
            animal: "lemur".into(),
            stage: Stage::Young,
            was: Stage::Baby,
            times: 2
        })
    );
    switch_to(&mut kept, "lemur", 12, false);
    // Pip grows up while away. Taru, grown already, grows no bigger.
    grow(&mut kept, 13);
    let view = friends(Some(&kept), 16);
    assert_eq!(friend(&view, "leopard").stage, Some(Stage::Grown));
    assert_eq!(grew_away_of(&view), BTreeMap::from([("dodo", 3)]));
}

#[test]
fn a_pet_is_drawn_baby_then_young_then_grown_as_it_grows() {
    assert_eq!(stage_at(0), Stage::Baby);
    assert_eq!(stage_at(YOUNG_AT - 1), Stage::Baby);
    assert_eq!(stage_at(YOUNG_AT), Stage::Young);
    assert_eq!(stage_at(GROWN_AT - 1), Stage::Young);
    assert_eq!(stage_at(GROWN_AT), Stage::Grown);
    assert_eq!(stage_at(30), Stage::Grown);
}

#[test]
fn a_pets_way_to_its_next_stage_counts_the_steps_that_stage_takes() {
    assert_eq!(
        toward_next(0),
        Some(Toward {
            done: 0,
            of: YOUNG_AT
        })
    );
    assert_eq!(
        toward_next(1),
        Some(Toward {
            done: 1,
            of: YOUNG_AT
        })
    );
    // Just grown young: none yet of the steps to grown.
    assert_eq!(
        toward_next(YOUNG_AT),
        Some(Toward {
            done: 0,
            of: GROWN_AT - YOUNG_AT
        })
    );
    assert_eq!(
        toward_next(GROWN_AT - 1),
        Some(Toward {
            done: GROWN_AT - YOUNG_AT - 1,
            of: GROWN_AT - YOUNG_AT
        })
    );
    assert_eq!(toward_next(GROWN_AT), None);
    assert_eq!(toward_next(30), None);
}

#[test]
fn a_pet_gets_bigger_only_as_it_reaches_a_new_stage_so_many_steps_on() {
    assert_eq!(steps_to_next(0), Some(YOUNG_AT));
    assert_eq!(steps_to_next(YOUNG_AT - 1), Some(1));
    assert_eq!(steps_to_next(YOUNG_AT), Some(GROWN_AT - YOUNG_AT));
    assert_eq!(steps_to_next(GROWN_AT - 1), Some(1));
    assert_eq!(steps_to_next(GROWN_AT), None);
    // Every step grows it; only these make it bigger.
    let bigger: Vec<u32> = (1..=10).filter(|times| grew_up(*times, 1)).collect();
    assert_eq!(bigger, [YOUNG_AT, GROWN_AT]);
    // Several at once, as while away: bigger when they reach a new stage.
    assert!(grew_up(YOUNG_AT + 1, 2));
    assert!(!grew_up(YOUNG_AT + 2, 2));
    assert!(grew_up(GROWN_AT + 3, 5));
    assert!(!grew_up(GROWN_AT + 3, 3));
    assert!(!grew_up(YOUNG_AT, 0));
}

#[test]
fn a_step_finished_grows_the_pet_and_its_end_and_story_say_so_when_it_gets_bigger() {
    let mut kept = pet("leopard");
    // Young in two steps: not the one they are on.
    let home = home_pet(&kept, &a2(1));
    assert_eq!(
        (home.stage, home.grows_on, home.grows_in),
        (Stage::Baby, None, Some(YOUNG_AT))
    );

    // Step 1 finished: a baby still, one step nearer young.
    kept.growth.push(Growth {
        at: at(2),
        on: on(2),
        step: a2(1),
    });
    assert_eq!(
        grown_at_end(&kept, &a2(1)),
        (
            None,
            Some(PetNext {
                animal: "leopard".into(),
                steps: 1
            })
        )
    );
    // Its story has no line for a step that left it the same size; the
    // step they are on now makes it young, as Home says.
    assert_eq!(
        pet_view(&kept, &a2(2)).story,
        vec![
            StoryEntry::Next {
                stage: Stage::Young,
                step: title(2)
            },
            StoryEntry::Met {
                on: MONDAY.into(),
                stage: Stage::Baby
            },
        ]
    );
    let home = home_pet(&kept, &a2(2));
    assert_eq!(
        (home.stage, home.grows_on, home.grows_in),
        (Stage::Baby, Some(title(2)), Some(1))
    );

    // Another step finished: young, which its end says it was not before.
    kept.growth.push(Growth {
        at: at(2),
        on: on(2),
        step: a2(2),
    });
    assert_eq!(
        grown_at_end(&kept, &a2(2)),
        (
            Some(PetGrew {
                animal: "leopard".into(),
                stage: Stage::Young,
                was: Stage::Baby,
                step: title(2)
            }),
            None
        )
    );
    // Grown next after four more steps, counting the one they are on: the
    // story names the last of them.
    let view = pet_view(&kept, &a2(2));
    assert_eq!(
        view.story,
        vec![
            StoryEntry::Next {
                stage: Stage::Grown,
                step: title(5)
            },
            StoryEntry::Grew {
                on: on(2),
                stage: Stage::Young,
                step: title(2)
            },
            StoryEntry::Met {
                on: MONDAY.into(),
                stage: Stage::Baby
            },
        ]
    );
    assert_eq!(
        (view.name.as_str(), view.kind, view.from, view.stage),
        ("Taru", "Sri Lankan leopard", "Sri Lanka", Stage::Young)
    );
    let home = home_pet(&kept, &a2(2));
    assert_eq!(
        (home.stage, home.grows_on, home.grows_in),
        (Stage::Young, None, Some(GROWN_AT - YOUNG_AT))
    );

    // Grown, a step says nothing more, and Home nothing of growing.
    for day in 3..7 {
        grow(&mut kept, day);
    }
    assert_eq!(
        grown_at_end(&kept, &a2(1)).0.map(|grew| grew.stage),
        Some(Stage::Grown)
    );
    grow(&mut kept, 7);
    assert_eq!(grown_at_end(&kept, &a2(1)), (None, None));
    let home = home_pet(&kept, &a2(1));
    assert_eq!(
        (home.stage, home.grows_on, home.grows_in),
        (Stage::Grown, None, None)
    );
}

#[test]
fn steps_finished_before_the_learner_had_their_pet_count_for_nothing() {
    let mut kept = pet("leopard");
    kept.growth.push(Growth {
        at: at(-1),
        on: on(-1),
        step: a2(1),
    });
    let story: Vec<(&str, Stage)> = pet_view(&kept, &a2(2))
        .story
        .iter()
        .map(|entry| match entry {
            StoryEntry::Next { stage, .. } => ("next", *stage),
            StoryEntry::Grew { stage, .. } => ("grew", *stage),
            StoryEntry::Met { stage, .. } => ("met", *stage),
        })
        .collect();
    assert_eq!(story, [("next", Stage::Young), ("met", Stage::Baby)]);
}

// ------------------------------------------------------------ the closet

#[test]
fn the_closet_says_what_is_theirs_what_shells_buy_and_what_is_still_to_come_in_words() {
    let mut kept = pet("leopard");
    // A pin it wore on its body, before the closet had no body slot.
    kept.wears = wears(&[("body", "bubble")]);
    assert_eq!(SLOTS, ["head", "face", "neck"]);
    assert_eq!(worn_of(&kept), BTreeMap::new());
    assert_eq!(pet_view(&kept, &a2(1)).wears, BTreeMap::new());
    assert_eq!(home_pet(&kept, &a2(1)).wears, BTreeMap::new());

    let shelf = closet(Some(&kept), &HashSet::new(), &earned(0, &[], 0));
    let shown: Vec<(&str, ThingState, String)> = shelf
        .iter()
        .map(|thing| {
            (
                thing.id,
                thing.state,
                thing.price.map_or_else(
                    || thing.badge.clone().unwrap_or_default(),
                    |price| price.to_string(),
                ),
            )
        })
        .collect();
    let expected = [
        ("bowtie", ThingState::Open, "20"),
        ("cap", ThingState::Open, "30"),
        ("glasses", ThingState::Open, "40"),
        ("whaleshark", ThingState::Open, "60"),
        ("chefhat", ThingState::Open, "120"),
        ("shellcrown", ThingState::Open, "400"),
        // Each island's souvenir comes with crossing it.
        ("tea", ThingState::Locked, "Cross Sri Lanka"),
        ("snorkel", ThingState::Locked, "Cross Maldives"),
        ("trochetia", ThingState::Locked, "Cross Mauritius"),
        ("lemurscarf", ThingState::Locked, "Cross Madagascar"),
        ("boater", ThingState::Locked, "Cross Venice"),
        ("pompom", ThingState::Locked, "Cross Iceland"),
        ("goggles", ThingState::Locked, "Cross Greenland"),
        ("foamcrown", ThingState::Locked, "Cross Manhattan"),
        ("binoculars", ThingState::Locked, "Cross Galápagos"),
        ("lei", ThingState::Locked, "Cross Hawaii"),
        ("woolscarf", ThingState::Locked, "Cross New Zealand"),
        ("crane", ThingState::Locked, "Cross Japan"),
        ("merlionhat", ThingState::Locked, "Cross Singapore"),
        ("flame", ThingState::Locked, "3-day streak"),
        ("moon", ThingState::Locked, "30-day streak"),
    ];
    let expected: Vec<(&str, ThingState, String)> = expected
        .iter()
        .map(|(id, state, said)| (*id, *state, (*said).to_owned()))
        .collect();
    assert_eq!(shown, expected);
    let tea = shelf.iter().find(|thing| thing.id == "tea").unwrap();
    assert_eq!(
        serde_json::to_value(tea).unwrap(),
        serde_json::json!({
            "id": "tea", "name": "Tea leaves", "slot": "head", "from": "island",
            "state": "locked", "badge": "Cross Sri Lanka",
        })
    );

    // Three days of talks running, and Sri Lanka crossed.
    let later = closet(Some(&kept), &HashSet::new(), &earned(1, &[0], 3));
    let state = |shelf: &[ClosetThing], id: &str| {
        let thing = shelf.iter().find(|thing| thing.id == id).unwrap();
        (thing.state, thing.badge.clone().unwrap_or_default())
    };
    assert_eq!(
        state(&later, "flame"),
        (ThingState::Yours, "3-day streak".into())
    );
    assert_eq!(
        state(&later, "tea"),
        (ThingState::Yours, "Sri Lanka".into())
    );
    assert_eq!(
        state(&later, "snorkel"),
        (ThingState::Locked, "Cross Maldives".into())
    );
    // What is theirs comes first.
    assert_eq!(
        later
            .iter()
            .take(2)
            .map(|thing| thing.id)
            .collect::<Vec<_>>(),
        ["tea", "flame"]
    );
    // Souvenirs go by the islands' ids: Greenland's is 5, after Iceland.
    let greenland = closet(
        Some(&kept),
        &HashSet::new(),
        &earned(route_of(5), &[0, 5], 3),
    );
    assert_eq!(
        state(&greenland, "goggles"),
        (ThingState::Yours, "Greenland".into())
    );
    assert_eq!(
        state(&greenland, "boater"),
        (ThingState::Locked, "Cross Venice".into())
    );
    assert_eq!(souvenir_of(5).map(|thing| thing.id), Some("goggles"));
    assert_eq!(souvenir_of(6), None, "Great Britain has none");
    // The body's pins are gone: none can be put on.
    for pin in ["bubble", "star", "buspin", "doctorbird"] {
        let refusal = refused(wear(
            Some(&kept),
            Some(pin),
            None,
            &HashSet::new(),
            &earned(16, &[], 400),
        ));
        assert_eq!(refusal, "The closet has nothing like that.", "{pin}");
    }
}

#[test]
fn a_thing_bought_is_worn_at_once_and_paid_for_once() {
    let none = HashSet::new();
    assert_eq!(
        refused(buy(None, "bowtie", 0, &none)),
        "Choose your friend first."
    );
    let mut kept = pet("lemur");

    let (spend, worn) = buy(Some(&kept), "bowtie", 0, &none).unwrap();
    assert_eq!((spend, &worn), (Some(20), &wears(&[("neck", "bowtie")])));
    kept.wears = worn;
    let bought: HashSet<String> = HashSet::from(["bowtie".into()]);
    let shelf = closet(Some(&kept), &bought, &Earned::default());
    let bowtie = shelf.iter().find(|thing| thing.id == "bowtie").unwrap();
    assert_eq!(
        (bowtie.state, bowtie.badge.as_deref(), bowtie.price),
        (ThingState::Wearing, Some("Shop"), None)
    );
    assert_eq!(shelf[0].id, "bowtie");

    // Bought again: worn, and nothing more spent.
    assert_eq!(buy(Some(&kept), "bowtie", -20, &bought).unwrap().0, None);

    // Too few shells; a thing the shop has not; one the shop does not sell.
    assert_eq!(
        refused(buy(Some(&kept), "cap", -20, &bought)),
        "You need 30 more shells."
    );
    assert_eq!(
        refused(buy(Some(&kept), "crown", -20, &bought)),
        "The shop has nothing like that."
    );
    assert_eq!(
        refused(buy(Some(&kept), "tea", -20, &bought)),
        "The shop has nothing like that."
    );

    // With shells enough, a hat, beside the bow tie.
    let (spend, worn) = buy(Some(&kept), "cap", 180, &bought).unwrap();
    assert_eq!(
        (spend, worn),
        (Some(30), wears(&[("head", "cap"), ("neck", "bowtie")]))
    );
}

#[test]
fn the_pet_wears_a_thing_of_the_learners_in_its_slot_or_takes_it_off() {
    let none = HashSet::new();
    assert_eq!(
        refused(wear(None, Some("tea"), None, &none, &Earned::default())),
        "Choose your friend first."
    );
    let kept = pet("leopard");
    // Not theirs until Sri Lanka is crossed.
    assert_eq!(
        refused(wear(
            Some(&kept),
            Some("tea"),
            None,
            &none,
            &earned(0, &[], 0)
        )),
        "This one is not yours yet."
    );
    let crossed = earned(1, &[0], 0);
    assert_eq!(
        refused(wear(Some(&kept), Some("snorkel"), None, &none, &crossed)),
        "This one is not yours yet."
    );
    assert_eq!(
        refused(wear(Some(&kept), Some("cap"), None, &none, &crossed)),
        "Buy this one first."
    );
    assert_eq!(
        refused(wear(Some(&kept), Some("crown"), None, &none, &crossed)),
        "The closet has nothing like that."
    );

    let on = wear(Some(&kept), Some("tea"), None, &none, &crossed).unwrap();
    assert_eq!(on, wears(&[("head", "tea")]));
    let kept = KeptPet { wears: on, ..kept };
    let shelf = closet(Some(&kept), &none, &crossed);
    assert_eq!(shelf[0].id, "tea");
    assert_eq!(shelf[0].state, ThingState::Wearing);

    assert_eq!(
        refused(wear(Some(&kept), None, Some("hat"), &none, &crossed)),
        "Say what to take off."
    );
    assert_eq!(
        refused(wear(Some(&kept), None, None, &none, &crossed)),
        "Say what to take off."
    );
    let off = wear(Some(&kept), None, Some("head"), &none, &crossed).unwrap();
    assert_eq!(off, BTreeMap::new());
    let kept = KeptPet { wears: off, ..kept };
    let shelf = closet(Some(&kept), &none, &crossed);
    assert_eq!(
        shelf.iter().find(|thing| thing.id == "tea").unwrap().state,
        ThingState::Yours
    );
}

#[test]
fn a_thing_kept_in_the_wrong_slot_is_not_worn() {
    let kept = KeptPet {
        wears: wears(&[("neck", "cap"), ("face", "glasses")]),
        ..pet("leopard")
    };
    assert_eq!(worn_of(&kept), wears(&[("face", "glasses")]));
}

#[test]
fn the_page_sends_what_mobile_sends() {
    let kept = pet("devil");
    let view = friends(Some(&kept), 16);
    assert_eq!(
        serde_json::to_value(friend(&view, "devil")).unwrap(),
        serde_json::json!({
            "id": "devil", "name": "Tilly", "kind": "Tasmanian devil", "from": "Tasmania",
            "island": "New Zealand", "state": "with", "stage": "baby",
        })
    );
    assert_eq!(
        serde_json::to_value(friend(&view, "dodo")).unwrap(),
        serde_json::json!({ "id": "dodo", "name": "Pip", "kind": "Dodo", "from": "Mauritius", "state": "open" })
    );
    assert_eq!(
        serde_json::to_value(&pet_view(&kept, &a2(1)).story).unwrap(),
        serde_json::json!([
            { "kind": "next", "stage": "young", "step": title(2) },
            { "kind": "met", "on": MONDAY, "stage": "baby" },
        ])
    );
    assert_eq!(
        serde_json::to_value(home_pet(&kept, &a2(1))).unwrap(),
        serde_json::json!({ "animal": "devil", "stage": "baby", "wears": {}, "grows_in": 2 })
    );
}

#[test]
fn the_step_a_talk_finished_is_the_one_before_where_it_left_the_learner() {
    assert_eq!(step_before(&a2(3)), Some(a2(2)));
    let levels = curriculum::levels();
    let a1 = levels.iter().position(|level| level.code == "A2").unwrap() - 1;
    let below = &levels[a1];
    assert_eq!(
        step_before(&a2(1)),
        Some(Position::new(&below.code, u8::try_from(below.steps.len()).unwrap()))
    );
    assert_eq!(step_before(&Position::new(&levels[0].code, 1)), None);
    assert_eq!(step_before(&Position::new("Z9", 1)), None);
}

#[test]
fn the_page_before_a_pet_offers_taru_and_the_shop() {
    let shown = page(0, None, &a2(1), &HashSet::new(), &Earned::default());
    assert_eq!(shown.shells, SHELLS_TO_START);
    assert_eq!(shown.pet, None);
    assert_eq!(friend(&shown.animals, "leopard").state, FriendState::Open);
    let json = serde_json::to_value(&shown).unwrap();
    assert_eq!(json["next_friend_in"], serde_json::Value::Null);
    assert_eq!(json["slots"], serde_json::json!(["head", "face", "neck"]));
    assert!(json.get("grew_away").is_none());
    assert_eq!(json["closet"][0]["id"], "bowtie");
}

#[test]
fn an_islands_chest_holds_its_souvenir_for_a_learner_who_had_a_pet_when_they_crossed_it() {
    let kept = pet("leopard");
    let souvenir = chest_souvenir(0, Some(&kept), at(1)).expect("Sri Lanka's tea");
    assert_eq!((souvenir.id.as_str(), souvenir.name.as_str()), ("tea", "Tea leaves"));
    assert!(chest_souvenir(0, Some(&kept), at(0)).is_some(), "met as it was crossed");
    // Crossed before the learner chose a pet: none in the chest, though it
    // is theirs, waiting in the closet.
    assert_eq!(chest_souvenir(0, Some(&kept), at(-1)), None);
    assert_eq!(chest_souvenir(0, None, at(1)), None);
    // An island with no souvenir has none in its chest.
    assert_eq!(chest_souvenir(6, Some(&kept), at(1)), None);
    // The first friend met counts, whoever is with the learner now.
    let mut later = kept.clone();
    switch_to(&mut later, "dodo", 3, false);
    assert!(chest_souvenir(1, Some(&later), at(2)).is_some());
}

// ------------------------------------------------------------ the recap

#[test]
fn a_talks_recap_names_what_it_earned_and_leaves_the_chest_out_of_what_they_have() {
    let row = |reason: &str, of: &str, shells: u32| (reason.to_owned(), of.to_owned(), shells);
    let earned = |reason: &str, shells: u32, days: Option<u32>| ShellEarning {
        reason: reason.into(),
        shells,
        days,
    };
    // The day's shells and a 7-day streak's: the milestone says its days,
    // read from what it paid.
    let rows = [row(DAY_REASON, MONDAY, EARN_DAY), row(MILESTONE_REASON, MONDAY, 15)];
    assert_eq!(
        talk_shells(&rows, 40, 0),
        Some(ShellsEarned {
            earned: vec![earned(DAY_REASON, EARN_DAY, None), earned(MILESTONE_REASON, 15, Some(7))],
            total: SHELLS_TO_START + 40,
        })
    );
    // An island crossed with its chest on the card: its shells come out of
    // the chest there, so what they have is said without them until then.
    let rows = [row(STOP_REASON, "talk", EARN_STOP)];
    assert_eq!(talk_shells(&rows, 85, 45).map(|shells| shells.total), Some(SHELLS_TO_START + 40));
    // A streak goal says its days, read from what it is kept by.
    let rows = [row(crate::streak_goals::GOAL_REASON, "2026-12-18:7", 25)];
    assert_eq!(
        talk_shells(&rows, 25, 0).map(|shells| shells.earned),
        Some(vec![earned(crate::streak_goals::GOAL_REASON, 25, Some(7))])
    );
    // A talk that earned nothing says nothing.
    assert_eq!(talk_shells(&[], 85, 0), None);
    // Every milestone pays its own, so each is read back.
    for (days, shells) in MILESTONE_SHELLS {
        assert_eq!(milestone_days(shells), Some(days));
    }
    assert_eq!(milestone_days(1), None);
}

#[test]
fn a_talks_recap_says_how_it_grew_the_pet_as_that_talk_left_it() {
    let mut kept = pet("leopard");
    grow(&mut kept, 1);
    let first = kept.growth.len();
    grow(&mut kept, 2);
    let second = kept.growth.len();
    grow(&mut kept, 3);
    // The first step: a step nearer young, though two more have grown it since.
    assert_eq!(
        grown_by_talk(&kept, first, &a2(1)),
        (
            None,
            Some(PetNext {
                animal: "leopard".into(),
                steps: 1
            })
        )
    );
    // The second made it young, and says so asked again later.
    assert_eq!(
        grown_by_talk(&kept, second, &a2(2)).0,
        Some(PetGrew {
            animal: "leopard".into(),
            stage: Stage::Young,
            was: Stage::Baby,
            step: title(2)
        })
    );
    // Asked of the last, as the talk's end works it out.
    assert_eq!(grown_by_talk(&kept, kept.growth.len(), &a2(3)), grown_at_end(&kept, &a2(3)));
}

#[test]
fn a_crossing_says_who_waits_on_the_island_it_brought_them_to() {
    let kept = pet("leopard");
    let before = |name: &str| ISLANDS.iter().position(|island| island.name == name).unwrap() - 1;
    let pip = friend_waiting(Some(&kept), before("Mauritius"), None).expect("Pip waits on Mauritius");
    assert_eq!(
        pip,
        FriendWaiting {
            id: "dodo".into(),
            name: "Pip".into(),
            kind: "Dodo".into(),
            from: "Mauritius".into(),
            island: None,
        }
    );
    let tilly = friend_waiting(Some(&kept), before("New Zealand"), None).unwrap();
    assert_eq!((tilly.id.as_str(), tilly.island.as_deref()), ("devil", Some("New Zealand")));
    assert_eq!(friend_waiting(Some(&kept), before("Maldives"), None), None, "no friend lives there");
    assert_eq!(friend_waiting(None, before("Mauritius"), None), None, "no pet yet");
    assert_eq!(friend_waiting(Some(&kept), before("Mauritius"), Some(1)), None, "a lap of Andaman");
    assert_eq!(friend_waiting(Some(&kept), ISLANDS.len() - 1, None), None, "the last island");
    let mut met = kept.clone();
    switch_to(&mut met, "dodo", 2, true);
    assert_eq!(friend_waiting(Some(&met), before("Mauritius"), None), None, "met already");
}
