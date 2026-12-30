use super::*;

#[test]
fn ella_says_each_page_as_mobile_does() {
    assert_eq!(line(0, "Asha").unwrap(), "Hi Asha! I'm Ella. I'll help you speak English.");
    assert_eq!(line(0, "  ").unwrap(), "Hi! I'm Ella. I'll help you speak English.");
    assert_eq!(line(1, "Asha").unwrap(), "I'm your English friend. We talk, just you and me. No class, no marks.");
    assert_eq!(line(4, "Asha").unwrap(), "A few minutes a day. Talk with me every day to keep your streak going.");
    assert_eq!(line(5, "Asha").unwrap(), "What is your mother tongue?");
    assert_eq!(line(7, "Asha").unwrap(), "How many minutes a day do you want to talk?");
    assert!(line(PAGES, "Asha").is_err());
}

#[test]
fn only_a_question_s_own_choices_are_kept_and_a_skip_keeps_none() {
    assert_eq!(answer("mother_tongue", Some("tamil")).unwrap(), ("mother_tongue", Some("tamil".into())));
    assert_eq!(answer("daily_minutes", Some("15")).unwrap(), ("daily_minutes", Some("15".into())));
    assert_eq!(answer("practice_time", None).unwrap(), ("practice_time", None));
    assert!(matches!(answer("practice_time", Some("noon")), Err(EllaError::Validation(_))));
    assert!(matches!(answer("daily_minutes", Some("30")), Err(EllaError::Validation(_))));
    assert!(matches!(answer("heard_from", Some("friend")), Err(EllaError::Validation(_))));
}

#[test]
fn no_question_tests_english_or_repeats_the_placement_chat() {
    for question in &QUESTIONS {
        let asked = question.question.to_lowercase();
        for banned in ["your day", "level", "grammar", "translate", "favourite", "hobby"] {
            assert!(!asked.contains(banned), "{asked} asks about {banned}");
        }
    }
    assert_eq!(QUESTIONS.map(|question| question.field), ["mother_tongue", "practice_time", "daily_minutes"]);
}
