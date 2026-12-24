use super::*;

fn day(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
}

fn days(list: &[&str]) -> Vec<String> {
    list.iter().map(|day| (*day).to_owned()).collect()
}

#[test]
fn the_choices_are_the_next_three_up_the_ladder() {
    assert_eq!(goal_choices(0), vec![7, 14, 30]);
    assert_eq!(goal_choices(1), vec![7, 14, 30]);
    assert_eq!(goal_choices(7), vec![14, 30, 50]);
    assert_eq!(goal_choices(64), vec![100, 365]);
    assert_eq!(goal_choices(365), Vec::<u32>::new());
    assert_eq!(goal_shells(7), Some(25));
    assert_eq!(goal_shells(365), Some(1500));
    assert_eq!(goal_shells(3), None);
}

#[test]
fn a_run_counts_back_from_today_or_yesterday_and_names_its_first_day() {
    let talked = days(&["2026-12-20", "2026-12-21", "2026-12-22", "2026-12-18"]);
    assert_eq!(run_of(&talked, day("2026-12-22")), Run { days: 3, start: Some(day("2026-12-20")) });
    // Today not talked yet: the run that reached yesterday still stands.
    assert_eq!(run_of(&talked, day("2026-12-23")), Run { days: 3, start: Some(day("2026-12-20")) });
    // A missed day ends it.
    assert_eq!(run_of(&talked, day("2026-12-24")), Run { days: 0, start: None });
    assert_eq!(run_of(&[], day("2026-12-24")), Run { days: 0, start: None });
}

#[test]
fn where_a_learner_stands_as_mobile_has_it() {
    // No streak: nothing.
    assert_eq!(standing(None, 0), GoalStanding::default());
    // A streak with no goal: asked, from the next three.
    assert_eq!(standing(None, 2), GoalStanding { goal: None, choices: vec![7, 14, 30], ask: true });
    // "Not now": not asked this run, the goals still there to choose.
    assert_eq!(standing(Some(0), 2), GoalStanding { goal: None, choices: vec![7, 14, 30], ask: false });
    // A goal running: nothing to choose, nothing asked.
    assert_eq!(
        standing(Some(7), 4),
        GoalStanding { goal: Some(Goal { days: 7, reached: false }), choices: vec![], ask: false }
    );
    // Reached: asked for the next.
    assert_eq!(
        standing(Some(7), 7),
        GoalStanding { goal: Some(Goal { days: 7, reached: true }), choices: vec![14, 30, 50], ask: true }
    );
    // Past the top of the ladder there is nothing more to ask.
    assert_eq!(
        standing(Some(365), 400),
        GoalStanding { goal: Some(Goal { days: 365, reached: true }), choices: vec![], ask: false }
    );
}

#[test]
fn the_window_is_sent_only_what_is_there() {
    let json = |standing: GoalStanding| serde_json::to_value(standing).unwrap();
    assert_eq!(json(standing(None, 0)), serde_json::json!({}));
    assert_eq!(json(standing(None, 2)), serde_json::json!({"choices": [7, 14, 30], "ask": true}));
    assert_eq!(json(standing(Some(7), 4)), serde_json::json!({"goal": {"days": 7, "reached": false}}));
}

#[test]
fn a_goal_is_reached_only_by_the_talk_that_takes_the_run_to_it() {
    let run = Some(day("2026-12-18"));
    let reached = standing(Some(7), 7);
    assert_eq!(reached_now(&reached, run, 7, false), Some(("2026-12-18".to_owned(), 7)));
    // A second talk that day: today counted already.
    assert_eq!(reached_now(&reached, run, 7, true), None);
    // The days after: the run is past the goal.
    assert_eq!(reached_now(&standing(Some(7), 8), run, 8, false), None);
    // Running, "Not now", or none.
    assert_eq!(reached_now(&standing(Some(7), 6), run, 6, false), None);
    assert_eq!(reached_now(&standing(Some(0), 7), run, 7, false), None);
    assert_eq!(reached_now(&standing(None, 7), run, 7, false), None);
    assert_eq!(goal_ref("2026-12-18", 7), "2026-12-18:7");
}

#[test]
fn a_goal_is_set_as_mobile_s_route_allows() {
    // A goal needs a streak.
    assert!(matches!(may_set(None, 0, 7), Err(EllaError::Validation(line)) if line == "A goal needs a streak: talk with Ella first."));
    // One of the choices, or "Not now".
    assert!(may_set(None, 2, 7).unwrap());
    assert!(may_set(None, 2, 0).unwrap());
    assert!(matches!(may_set(None, 2, 50), Err(EllaError::Validation(line)) if line == "That goal can't be chosen now."));
    // The same again changes nothing.
    assert!(!may_set(Some(7), 4, 7).unwrap());
    assert!(!may_set(Some(0), 4, 0).unwrap());
    // "Not now" never drops a goal that runs, nor may another be set over it.
    assert!(may_set(Some(7), 4, 0).is_err());
    assert!(may_set(Some(7), 4, 14).is_err());
    // After "Not now" a goal can still be chosen.
    assert!(may_set(Some(0), 4, 14).unwrap());
    // Reached: the next, or "Not now"; not one below the streak.
    assert!(may_set(Some(7), 7, 14).unwrap());
    assert!(may_set(Some(7), 7, 0).unwrap());
    assert!(may_set(Some(7), 7, 7).is_err());
    assert!(may_set(Some(7), 7, 100).is_err());
}
