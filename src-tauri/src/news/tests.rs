//! Ella Mobile's News talk tests (`tests/news_test.ts`), for the talk's half.

use super::*;

fn metro() -> DayNews {
    serde_json::from_str(include_str!("metro.json")).expect("the fixture is a day's story")
}

fn told() -> TalkNews {
    TalkNews { news: metro(), day: "2026-10-10".into(), fresh: true }
}

fn talk() -> NewsTalk {
    plan_news(&metro(), "B1", "2026-10-10", true).expect("B1 has a telling")
}

fn said(text: &str) -> NewsAnswer {
    NewsAnswer::said(text)
}

fn heard(text: &str, heard: Heard) -> NewsAnswer {
    NewsAnswer { said: text.into(), heard: Some(heard), word: None }
}

fn kind(step: &NewsMove) -> &'static str {
    match step {
        NewsMove::Again { .. } => "again",
        NewsMove::Explain { .. } => "explain",
        NewsMove::Word { .. } => "word",
        NewsMove::Ask { .. } => "ask",
        NewsMove::End { .. } => "end",
    }
}

#[test]
fn each_level_hears_its_own_telling() {
    let levels: Vec<&str> = ["A0", "A2", "B1", "B2", "C1", "Z9"].into_iter().map(level_for).collect();
    assert_eq!(levels, ["A2", "A2", "B1", "B2", "C1", "B1"]);
    assert_eq!(
        plan_news(&metro(), "C1", "2026-10-10", true).unwrap().story,
        metro().tellings["C1"].story
    );
    assert!(!opens_for("A1"));
    assert!(opens_for("A2"));
    assert!(opens_for("C1"));
}

#[test]
fn ella_opens_on_the_story_and_her_first_question() {
    assert_eq!(
        opening_line(&talk()),
        "Pune has a new metro line. It goes from the city centre to the airport. \
         Trains come every ten minutes. Where does the new line go?"
    );
    let shown = talk().shown();
    assert_eq!(shown.headline, "Pune opens a new metro line");
    assert!(shown.fresh);
    assert_eq!(shown.category, "India news");
    assert_eq!(shown.headline_help, metro().headline_help);
}

#[test]
fn a_story_is_named_by_its_category_or_else_its_place() {
    let named = |category: Option<&str>, place: &str| {
        category_name(&DayNews { category: category.map(str::to_owned), place: place.into(), ..metro() })
    };
    assert_eq!(named(Some("space"), "world"), "Space news");
    assert_eq!(named(Some("Sports"), "world"), "Sports news");
    assert_eq!(named(Some("films"), "india"), "Film news");
    assert_eq!(named(Some("cars"), "india"), "India news");
    assert_eq!(named(None, "world"), "World news");
}

#[test]
fn each_answer_moves_on_a_question_and_after_the_third_the_talk_is_done() {
    let mut now = talk();
    let mut asked = Vec::new();
    for answer in ["the airport", "yes", "by bus"] {
        let (next, step) = after_answer(&now, &heard(answer, Heard::Answered));
        asked.push(move_line(&step, "Nice!"));
        now = next;
    }
    assert_eq!(
        asked,
        [
            "Nice! Is a metro good for a big city?".to_owned(),
            "Nice! How do you get around your town?".to_owned(),
            format!("Nice! {THANKS} {LAST_WORDS}"),
        ]
    );
    assert_eq!((now.question, now.done), (2, true));
    // Once done, an answer changes nothing.
    let (after, step) = after_answer(&now, &said("and trains"));
    assert_eq!(after, now);
    assert_eq!(move_line(&step, "Thank you!"), format!("Thank you! {LAST_WORDS}"));
}

#[test]
fn not_knowing_gets_an_example_an_unclear_answer_the_question_again_then_ella_moves_on() {
    let (stuck, step) = after_answer(&talk(), &said("I don't know"));
    assert_eq!(move_line(&step, ""), "For example: It goes to the airport. Now you try!");
    let (twice, step) = after_answer(&stuck, &heard("hmm", Heard::Unclear));
    assert_eq!(move_line(&step, ""), "That's okay. Is a metro good for a big city?");
    assert_eq!(twice.question, 1);

    let (_, step) = after_answer(&talk(), &heard("or after all", Heard::Unclear));
    assert_eq!(move_line(&step, ""), "Sorry, I didn't catch that. Where does the new line go?");
    // After a missed last question, Ella's thanks, as after any.
    let last = NewsTalk { question: 2, stuck: 1, ..talk() };
    let (_, step) = after_answer(&last, &said("no idea"));
    assert_eq!(move_line(&step, ""), format!("That's okay. {THANKS} {LAST_WORDS}"));
}

#[test]
fn the_models_word_counts_only_in_a_turn_that_names_it_and_says_nothing_else() {
    // An answer given beside the question is an answer, as the phrases have it.
    let beside =
        NewsAnswer { word: Some("metro".into()), ..heard("What does metro mean? I think it is a train.", Heard::Answered) };
    assert_eq!(word_asked_about(&beside.said, &talk()), None);
    assert_eq!(kind(&after_answer(&talk(), &beside).1), "ask");
    // A word they never said is not one they asked about.
    let unsaid = NewsAnswer { word: Some("airport".into()), ..heard("what exactly is this metro", Heard::Answered) };
    assert_eq!(kind(&after_answer(&talk(), &unsaid).1), "ask");
    // Asked on its own, with a "sorry" beside it, it counts.
    let sorry = NewsAnswer { word: Some("metro".into()), ..heard("Sorry. What exactly is this metro?", Heard::Answered) };
    assert_eq!(kind(&after_answer(&talk(), &sorry).1), "word");
}

#[test]
fn an_answer_that_is_not_sure_on_its_way_is_an_answer_and_only_a_short_one_is_stuck() {
    // A longer answer that says it does not know on its way is an answer,
    // as in Word builder (`words::stuck_on`).
    let (next, step) = after_answer(&talk(), &said("I'm not sure, but I think it goes to the airport."));
    assert_eq!(kind(&step), "ask");
    assert!(matches!(step, NewsMove::Ask { missed: false, .. }));
    assert_eq!((next.question, next.stuck), (1, 0));
    // Saying only that they do not know still gets an example.
    for stuck in ["I'm not sure", "I don't know", "no idea", "pata nahi"] {
        let (_, step) = after_answer(&talk(), &said(stuck));
        assert_eq!(kind(&step), "again", "{stuck}");
    }
}

#[test]
fn a_kept_talk_reads_back_and_anything_else_does_not() {
    let kept = NewsTalk { question: 1, stuck: 1, ..talk() };
    assert_eq!(read_news_talk(&keep(&kept)), Some(kept.clone()));
    assert_eq!(read_news_talk("not json"), None);
    assert_eq!(read_news_talk(r#"{"word":"brave","question":0}"#), None);
    assert_eq!(read_news_talk(&keep(&NewsTalk { question: 3, ..kept })), None);
    // In the phone's shape: camelCase, and no `explained` until it is.
    let value: serde_json::Value = serde_json::from_str(&keep(&talk())).unwrap();
    assert!(value.get("headlineHelp").is_some());
    assert!(value.get("explained").is_none());
}

#[test]
fn not_following_the_story_gets_it_put_more_simply_once_then_the_question_again() {
    let (asked, step) = after_answer(&talk(), &said("I don't understand this topic. Please explain."));
    assert_eq!(kind(&step), "explain");
    assert_eq!((asked.question, asked.stuck, asked.explained), (0, 0, true));
    assert_eq!(
        move_line(&step, "A new train now goes to the airport."),
        "Let me say it more simply. A new train now goes to the airport. Where does the new line go?"
    );
    // Asked again: as for a learner who does not know, an example, then on.
    let (again, step) = after_answer(&asked, &said("still I don't understand"));
    assert_eq!(kind(&step), "again");
    assert_eq!(after_answer(&again, &said("sorry, I can't follow")).0.question, 1);
    // A kept talk remembers it explained.
    assert!(read_news_talk(&keep(&asked)).unwrap().explained);
    // Without the model: the headline.
    assert_eq!(simply_put(&talk()), "Pune opens a new metro line.");
}

#[test]
fn asking_for_help_is_told_apart_from_an_answer_that_says_understand_or_explain() {
    for help in [
        "I don't understand",
        "I don't understand this topic. Please stain this that topic.",
        "please explain",
        "Can you explain it again?",
        "Sorry, I did not get it",
        "Say it again slowly",
        "What does it mean?",
        "repeat please",
        "samajh nahi aaya",
        "samjh nahi aaya",
        "samajh mein nahi aaya",
        "mujhe samajh me nahi aaya",
        "nahi samjha",
        "I don't understand what she said",
        "Sorry Ella, I didn't understand the story",
        "Could you please say that again?",
        "I didn't follow the story",
        "I don't understand the news",
        "I couldn't follow the news. Please explain.",
        "No, I don't understand",
        "What is the meaning?",
        "What is the meaning of this story?",
        "I don't understand. What does it mean?",
    ] {
        assert!(asked_to_explain(help), "{help}");
    }
    for answer in [
        "I don't understand why they spend so much money on it.",
        "This contest will explain how planets formed.",
        "Students will repeat the experiment at home.",
        "They want to understand Mars better.",
        "I hate the science.",
        "I can't understand anything, my father beats me every day",
        "No, I don't follow the news much, I play cricket",
        "I don't follow the news much.",
        "I do not follow news.",
        "No, I don't really follow the news",
        "Many people do not understand the value of water",
        "You explain very well",
        "Teachers explain it in class",
        "I will tell it again to my friends",
        "sorry",
        "no",
        "I don't follow it much",
        "I don't follow it much.",
        "I don't get it. Why do they need a new line?",
        "I don't get it. Why do they need a new line",
    ] {
        assert!(!asked_to_explain(answer), "{answer}");
    }
}

#[test]
fn help_asked_first_and_more_said_after_is_told_apart_from_help_alone() {
    assert!(said_more_than_help("I can't understand anything. My father beats me every day."));
    assert!(said_more_than_help("I don't understand this topic. Please stain this that topic."));
    assert!(!said_more_than_help("I don't understand this topic. Please explain."));
    assert!(!said_more_than_help("samajh nahi aaya"));
    assert!(!said_more_than_help("Many people do not understand the value of water."));
}

#[test]
fn help_then_a_question_of_their_own_is_answered_and_keeps_the_explanation() {
    let (asked, step) = after_answer(&talk(), &said("I don't get it. Why do they need a new line?"));
    assert_eq!((kind(&step), asked.question, asked.explained), ("ask", 1, false));
}

#[test]
fn a_question_about_a_word_is_told_apart_from_an_answer_and_from_losing_the_story() {
    for (asked, word) in [
        ("What is the meaning of inaugurated?", "inaugurated"),
        ("What does metro mean?", "metro"),
        ("I don't know this word budget", "budget"),
        ("Inaugurated ka matlab kya hai?", "inaugurated"),
        ("metro kya hota hai", "metro"),
        ("Sorry, what is meaning of inaugurated?", "inaugurated"),
        ("Ella, what is mean of budget", "budget"),
        ("meaning of inaugurated please", "inaugurated"),
        ("What do you mean by budget?", "budget"),
        ("I don't understand the word inaugurated.", "inaugurated"),
        ("I don't know what budget means.", "budget"),
        ("inaugurated means what", "inaugurated"),
        ("budget matlab kya hota hai", "budget"),
        ("inaugurated ko hindi mein kya kehte hain", "inaugurated"),
        ("What is airport in Hindi?", "airport"),
        ("Can you tell me the meaning of inaugurated?", "inaugurated"),
        ("What is the meaning of water metro?", "water metro"),
        ("I don't understand. What is the meaning of inaugurated?", "inaugurated"),
        ("i dont know what is the meaning of inaugurated", "inaugurated"),
        ("Mujhe samajh nahi aaya, inaugurated ka matlab kya hai?", "inaugurated"),
        ("What is metro?", "metro"),
        ("metro kya hai", "metro"),
        ("Please explain the word airport", "airport"),
    ] {
        assert_eq!(word_asked_about(asked, &talk()).as_deref(), Some(word), "{asked}");
    }
    for answer in [
        "What does it mean?",
        "What is the meaning?",
        "What is the meaning of this story?",
        "What is the meaning of this word?",
        "I don't understand. What does it mean?",
        "iska matlab kya hai",
        "It goes to the airport",
        "airport",
        "What, the airport",
        "What is your name?",
        "What is a good city?",
        "What is this?",
        "I don't know",
        "the airport means a lot to people",
        "I take the bus means I go by bus",
        "I don't get it. Why do they need a new line?",
        "What does metro mean? I think it is a train.",
    ] {
        assert_eq!(word_asked_about(answer, &talk()), None, "{answer}");
    }
}

#[test]
fn a_word_asked_about_is_explained_and_the_question_asked_again_as_often_as_they_ask() {
    let first = talk().questions[0].clone();
    let (after, step) = after_answer(&talk(), &said("What is the meaning of inaugurated?"));
    assert_eq!(step, NewsMove::Word { word: "inaugurated".into(), question: first.clone() });
    // Not a missed answer, nor the story's one explanation.
    assert_eq!(after, talk());
    assert_eq!(
        move_line(&step, "Inaugurated means opened for the first time."),
        "Inaugurated means opened for the first time. Where does the new line go?"
    );
    let (stuck, _) = after_answer(&talk(), &said("I don't know"));
    assert_eq!(after_answer(&stuck, &said("Budget ka matlab kya hai?")).0.stuck, 1);
    let (explained, _) = after_answer(&talk(), &said("I don't understand"));
    assert_eq!(kind(&after_answer(&explained, &said("What does metro mean?")).1), "word");
    // The model heard a word asked about that the phrases miss.
    let model_heard = NewsAnswer {
        said: "what exactly is this metro".into(),
        heard: Some(Heard::Answered),
        word: Some("Metro".into()),
    };
    assert_eq!(after_answer(&talk(), &model_heard).1, NewsMove::Word { word: "metro".into(), question: first });
    let named_nothing = NewsAnswer { word: Some("it".into()), ..heard("the airport", Heard::Answered) };
    assert_eq!(kind(&after_answer(&talk(), &named_nothing).1), "ask");
    // Once the talk is done, nothing moves.
    let done = NewsTalk { done: true, ..talk() };
    assert_eq!(kind(&after_answer(&done, &said("What does metro mean?")).1), "end");
}

#[test]
fn a_word_the_model_names_is_one_to_three_words_that_name_a_word() {
    assert_eq!(word_from("Inaugurated").as_deref(), Some("inaugurated"));
    assert_eq!(word_from("the word budget").as_deref(), Some("budget"));
    assert_eq!(word_from("water metro").as_deref(), Some("water metro"));
    for value in ["", "it", "this story", "big new metro line"] {
        assert_eq!(word_from(value), None, "{value}");
    }
}

#[test]
fn without_the_model_a_word_is_explained_from_the_headlines_help_or_not_at_all() {
    assert_eq!(word_put(&talk(), "metro line"), "Metro line means a fast city train and its route.");
    assert_eq!(word_put(&talk(), "inaugurated"), CANT_EXPLAIN_WORD);
}

#[test]
fn put_simply_without_the_model_a_story_from_another_day_is_never_told_as_todays() {
    let old = NewsTalk { fresh: false, story: "The track is 2.5 km long. It opens soon.".into(), ..talk() };
    assert_eq!(simply_put(&old), "The track is 2.5 km long.");
    assert_eq!(simply_put(&talk()), "Pune opens a new metro line.");
}

#[test]
fn the_scripted_reaction_never_thanks_them_twice_at_the_end() {
    let last = NewsTalk { question: 2, ..talk() };
    let (_, step) = after_answer(&last, &said("by bus"));
    assert_eq!(move_line(&step, SCRIPTED_REACTION), format!("{THANKS} {LAST_WORDS}"));
}

#[test]
fn the_headline_put_simply_ends_in_one_stop() {
    let put = |headline: &str| simply_put(&NewsTalk { headline: headline.into(), ..talk() });
    assert_eq!(put("Pune opens a new metro line"), "Pune opens a new metro line.");
    assert_eq!(put("Is water running out?"), "Is water running out?");
    assert_eq!(put("Rain in Pune:"), "Rain in Pune.");
    assert_eq!(put("Rain in Pune!"), "Rain in Pune.");
}

#[test]
fn no_talk_ends_on_well_done_whatever_the_last_answer_was() {
    let last = NewsTalk { question: 2, ..talk() };
    let (_, step) = after_answer(&last, &said("I hate the science"));
    assert_eq!(move_line(&step, "You do not like science."), format!("You do not like science. {THANKS} {LAST_WORDS}"));
}

#[test]
fn a_story_is_told_only_when_every_line_of_it_may_be_said() {
    assert_eq!(checked(told(), "A2"), Some(told()));
    // A telling missing, or a question short: not a story Ella can tell.
    let mut missing = told();
    missing.news.tellings.remove("C1");
    assert_eq!(checked(missing, "A2"), None);
    let mut short = told();
    short.news.tellings.get_mut("B1").unwrap().questions.pop();
    assert_eq!(checked(short, "A2"), None);
    // A line the laptop's filter or the news lists will not have, in the
    // learner's own telling; another level's keeps nobody from it.
    let mut sworn = told();
    sworn.news.tellings.get_mut("B2").unwrap().questions[1].example = "Hell yes, it's fucking great.".into();
    assert_eq!(checked(sworn.clone(), "B2"), None);
    assert!(checked(sworn, "A2").is_some(), "an A2 learner never hears B2's telling");
    let mut political = told();
    political.news.tellings.get_mut("A2").unwrap().story = "The minister opened a new metro line.".into();
    assert_eq!(checked(political.clone(), "A1"), None);
    assert!(checked(political, "C1").is_some());
    let mut headline = told();
    headline.news.headline = "Hell yes, it's fucking great.".into();
    assert_eq!(checked(headline, "C1"), None, "every learner reads the headline");
    // Help that will not do costs the story nothing: it just has none.
    let mut helpless = told();
    helpless.news.headline_help.as_mut().unwrap().simple = String::new();
    let kept = checked(helpless, "A2").expect("the story is still told");
    assert_eq!(kept.news.headline_help, None);
}

#[test]
fn off_limits_matches_the_proxys_lists_and_its_exceptions() {
    assert_eq!(off_limits_word("NASA crashed a probe into an asteroid.").as_deref(), Some("crashed"));
    assert_eq!(off_limits_word("A dead star spins every eight minutes.").as_deref(), Some("dead"));
    assert_eq!(off_limits_word("An ancient virus shaped the brain.").as_deref(), Some("virus"));
    assert_eq!(off_limits_word("Pune opens a new metro line to the airport."), None);
    assert_eq!(off_limits_word("Fire broke out near Pune metro").as_deref(), Some("Fire broke out"));
    // The proxy's lookarounds: calm uses pass.
    assert!(!off_limits("An ill-fated voyage is now a film."));
    assert!(off_limits("He was ill for a week."));
    assert!(!off_limits("The science congress opens in Pune."));
    assert!(off_limits("Congress wins in the state."));
    assert!(!off_limits("The student president planted trees."));
    assert!(off_limits("The president spoke today."));
    // Ella's own words are held to the shorter list.
    assert!(off_limits_said("Nobody died."));
    assert!(!off_limits_said("I hope you had no accidents."));
    assert!(off_limits("I hope you had no accidents."));
}

#[test]
fn has_word_matches_whole_words_and_phrases_case_aside() {
    assert!(has_word("Pune opens a new Metro line", "metro"));
    assert!(has_word("Pune opens a new metro   line", "metro line"));
    assert!(!has_word("Pune opens a new metropolitan line", "metro"));
    assert!(!has_word("anything", ""));
}

#[test]
fn the_filter_reads_each_sentence_on_its_own() {
    // Read whole, "airport. It" and "hit. It" trip the laptop's filter.
    for calm in [
        "A new train goes to the airport. It is fast.",
        "The film is a hit. It made a lot of money.",
        "The robot. It walks.",
    ] {
        assert!(safety::flagged(calm), "the filter alone: {calm}");
        assert!(!flagged(calm), "{calm}");
    }
    assert!(flagged("Pune has a new metro line. Shit, it is fast."));
    assert!(flagged("It is fucking fast"));
}

#[test]
fn the_proxy_falls_back_no_further_than_the_laptop_keeps_a_story() {
    let proxy = include_str!("../../../supabase/functions/ella-desktop/daily_news.ts");
    assert!(
        proxy.contains(&format!("export const RECENT_DAYS = {NEWS_KEPT_DAYS};")),
        "RECENT_DAYS in daily_news.ts must be NEWS_KEPT_DAYS ({NEWS_KEPT_DAYS})"
    );
}

#[test]
fn a_story_is_todays_news_only_on_its_own_day_and_is_dropped_once_days_old() {
    let on = |day: &str, fresh: bool| TalkNews { day: day.into(), fresh, ..told() };
    assert!(as_of(on("2026-12-14", true), "2026-12-14").unwrap().fresh);
    assert!(!as_of(on("2026-12-13", true), "2026-12-14").unwrap().fresh, "yesterday's is not today's");
    assert!(as_of(on("2026-12-12", true), "2026-12-14").is_some());
    assert_eq!(as_of(on("2026-12-11", true), "2026-12-14"), None);
    // One of Ella's own has no day, and is as it was.
    assert_eq!(as_of(on("", false), "2026-12-14"), Some(on("", false)));
}

#[test]
fn a_number_with_a_point_stays_whole_in_her_sentences() {
    let sentences: Vec<&str> = whole_sentences("The sprinter ran 100m in 10.3 seconds. He won.").collect();
    assert_eq!(sentences, ["The sprinter ran 100m in 10.3 seconds.", "He won."]);
}
