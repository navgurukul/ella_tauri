use super::*;

/// A talk on `word` as one kept before words had clues opened: whether they
/// know what it means, no clue.
fn talk(word: &str) -> WordTalk {
    WordTalk { first_clue: None, ..fresh_talk(day_word(word).unwrap()) }
}

/// A talk on `word` as one opens now, on its first clue.
fn clued(word: &str) -> WordTalk {
    fresh_talk(day_word(word).unwrap())
}

fn told(word: &str) -> WordTalk {
    WordTalk { meaning: Meaning::Told, ..talk(word) }
}

fn answer(said: &str) -> WordAnswer {
    WordAnswer { said: said.into(), ..WordAnswer::default() }
}

fn revising(words: &[&str]) -> WordTalk {
    WordTalk {
        done: true,
        question: 2,
        revise: words.iter().map(|word| ReviseWord { word: (*word).into(), had: "2026-12-01".into() }).collect(),
        revising: Some(0),
        ..told("brave")
    }
}

#[test]
fn six_lists_of_a_hundred_each_word_with_two_clues_and_three_questions() {
    let lists = lists();
    let levels: Vec<&str> = lists.iter().flat_map(|list| list.levels.iter().map(String::as_str)).collect();
    assert_eq!(levels, ["A0", "A1", "A2", "B1", "B2", "C1"]);
    let mut seen = HashSet::new();
    for list in lists {
        assert_eq!(list.words.len(), 100, "{:?}", list.levels);
        for entry in &list.words {
            assert!(seen.insert(entry.word.clone()), "{} is in two lists", entry.word);
            assert_eq!(entry.questions.len(), 3, "{}", entry.word);
            let clues = entry.clues.as_ref().unwrap_or_else(|| panic!("{} has no clues", entry.word));
            assert!(clues.iter().all(|clue| !clue.trim().is_empty()), "{}", entry.word);
            assert!(!entry.meaning.is_empty() && !entry.example.is_empty(), "{}", entry.word);
        }
    }
    // Every word a talk on the laptop could have been on still has its entry.
    for word in ["brave", "patient", "favourite", "resilient", "busy", "happy"] {
        assert!(day_word(word).is_some(), "{word}");
    }
    assert!(is_retired("patient"));
    assert!(!is_retired("brave"));
    assert!(!is_retired("not a word"));
}

#[test]
fn each_level_gets_its_own_list_and_an_unknown_one_the_start_level() {
    assert_eq!(words_for("A0")[0].word, "I");
    assert_eq!(words_for("A1")[0].word, "always");
    assert_eq!(words_for("A2")[0].word, "already");
    assert_eq!(words_for("B1")[0].word, "unless");
    assert_eq!(words_for("C1")[0].word, "albeit");
    assert_eq!(words_for("Z9")[0].word, "already");
    assert_eq!(words_for("")[0].word, "already");
}

#[test]
fn the_words_that_left_a_level_are_those_not_back_in_its_list() {
    let b1 = left_words("B1");
    assert!(b1.contains(&"brave") && b1.contains(&"patient"));
    assert!(!left_words("A1").contains(&"brave"));
    assert!(left_words("C1").contains(&"resilient") && left_words("C1").contains(&"perspective"));
    // The laptop's own lists before Word builder count too: A0/A1's and A2/B1's.
    assert!(left_words("A0").contains(&"hungry") && left_words("A2").contains(&"brave"));
    assert!(left_words("B1").contains(&"borrow"));
    // Never a word back in the level's list, nor one twice.
    assert!(!left_words("A2").contains(&"already"));
    let c1 = left_words("C1");
    assert_eq!(c1.iter().collect::<HashSet<_>>().len(), c1.len());
}

#[test]
fn a_learner_goes_through_their_list_in_order_and_then_from_the_one_had_longest_ago() {
    let kept = |word: &str| keep(&told(word));
    let first = &words_for("A2")[0].word;
    let second = &words_for("A2")[1].word;
    assert_eq!(&plan_word("A2", &[]).word, first);
    assert_eq!(&plan_word("A2", &[kept(first)]).word, second);
    // A word from another list, after a level up, takes nobody's place.
    assert_eq!(&plan_word("A2", &[kept("happy"), kept(first)]).word, second);
    let all: Vec<String> = words_for("A2").iter().map(|entry| kept(&entry.word)).collect();
    assert_eq!(&plan_word("A2", &all).word, first);
    let mut again = all.clone();
    again.push(kept(first));
    assert_eq!(&plan_word("A2", &again).word, second);
    // Unreadable rows are no word at all.
    assert_eq!(&plan_word("A2", &["not json".into()]).word, first);
    let planned = plan_word("B2", &[]);
    assert_eq!(planned.meaning, Meaning::Ask);
    assert_eq!(planned.first_clue, Some(true));
    assert_eq!((planned.question, planned.stuck, planned.done), (0, 0, false));
}

#[test]
fn a_talk_opens_on_the_first_clue_or_for_one_kept_without_clues_whether_they_know_it() {
    assert_eq!(
        opening_line(&clued("brave"), "Aarav"),
        "Hi Aarav! Today's word is brave. You are scared, but you jump in to help. What do you think it means?"
    );
    assert_eq!(clued("brave").current_ask(), GUESS_ASK);
    assert_eq!(opening_line(&talk("brave"), "Aarav"), "Hi Aarav! Today's word is brave. Do you know what it means?");
    assert_eq!(opening_line(&talk("brave"), ""), "Hi! Today's word is brave. Do you know what it means?");
    assert_eq!(talk("brave").current_ask(), KNOW_ASK);
    // A retired word has no clues to give.
    assert_eq!(
        opening_line(&clued("patient"), ""),
        "Hi! Today's word is patient. Do you know what it means?"
    );
}

#[test]
fn a_wrong_guess_or_none_gets_the_second_clue_once_then_the_meaning() {
    let start = clued("brave");
    assert_eq!(start.clues_given(), ["You are scared, but you jump in to help."]);
    let (second, line) = after_knowing(&start, Knew::Wrong);
    assert_eq!(second.meaning, Meaning::Clue);
    assert_eq!(
        line,
        "Not quite! Here is another clue: Firefighters need to be this every day. What do you think it means?"
    );
    assert_eq!(second.current_ask(), GUESS_ASK);
    assert_eq!(second.clues_given().len(), 2);
    let (_, line) = after_knowing(&start, Knew::No);
    assert!(line.starts_with("No problem! Here is another clue:"), "{line}");

    let (told_now, line) = after_knowing(&second, Knew::No);
    assert_eq!(told_now.meaning, Meaning::Told);
    assert!(told_now.clued);
    assert_eq!(told_now.clues_given().len(), 2);
    assert!(line.starts_with("No problem! Brave means"), "{line}");
    assert!(line.ends_with("When were you brave?"), "{line}");

    // A right guess on the first clue hears it told straight away.
    let (right, line) = after_knowing(&start, Knew::Right);
    assert_eq!(right.meaning, Meaning::Told);
    assert!(!right.clued);
    assert_eq!(
        line,
        "Yes, exactly! Brave means you do something hard or scary, even when you feel afraid. When were you brave?"
    );
    // A bare yes is asked for the meaning first; a second hears the next clue.
    let (asked, line) = after_knowing(&start, Knew::Yes);
    assert_eq!((asked.meaning, line.as_str()), (Meaning::Explain, "Great! Tell me what it means."));
    let (clue, line) = after_knowing(&asked, Knew::Yes);
    assert_eq!(clue.meaning, Meaning::Clue);
    assert!(line.starts_with("No problem! Here is another clue:"), "{line}");
}

#[test]
fn a_talk_without_clues_asks_for_the_meaning_once_and_anything_else_hears_it_told() {
    let (asked, line) = after_knowing(&talk("brave"), Knew::Yes);
    assert_eq!(asked.meaning, Meaning::Explain);
    assert_eq!(line, "Great! Tell me what it means.");
    let (told_now, line) = after_knowing(&asked, Knew::Yes);
    assert_eq!(told_now.meaning, Meaning::Told);
    assert!(!told_now.clued);
    assert!(line.starts_with("No problem! Brave means"), "{line}");
    let (_, close) = after_knowing(&talk("brave"), Knew::Wrong);
    assert_eq!(
        close,
        "Not quite! Brave means you do something hard or scary, even when you feel afraid. For example: My little \
         brother was brave when he got his injection. When were you brave?"
    );
}

#[test]
fn without_the_model_a_bare_yes_or_no_is_read_and_anything_else_is_thanked() {
    assert_eq!(scripted_knowing("Yes"), Knew::Yes);
    assert_eq!(scripted_knowing("Haan, I know it."), Knew::Said);
    assert_eq!(scripted_knowing("haan"), Knew::Yes);
    assert_eq!(scripted_knowing("No."), Knew::No);
    assert_eq!(scripted_knowing("I don't know"), Knew::No);
    assert_eq!(scripted_knowing("pata nahi"), Knew::No);
    assert_eq!(scripted_knowing("It means not afraid"), Knew::Said);
}

#[test]
fn only_a_short_answer_says_they_do_not_know() {
    for said in ["I don't know", "dunno", "no idea", "Hmmm", "not sure", "mujhe pata hi nahin", "nahi pata", ""] {
        assert!(stuck_on(said), "{said:?}");
    }
    for said in [
        "I don't know, maybe because she loves us very much",
        "I was brave at the dentist",
        "I know my sister is brave",
    ] {
        assert!(!stuck_on(said), "{said:?}");
    }
}

#[test]
fn the_word_is_heard_in_its_everyday_forms_but_never_in_another_word() {
    let busy = day_word("busy").unwrap();
    assert!(holds_word("I am busy today", busy));
    assert!(holds_word("I was busier last week", busy));
    assert!(!holds_word("My business is small", busy));
    let brave = day_word("brave").unwrap();
    assert!(holds_word("That was bravery!", brave));
    assert!(holds_word("He bravely went", brave));
    assert!(holds_word("She was braver", brave));
    let favourite = day_word("favourite").unwrap();
    assert!(holds_word("My favorite food", favourite));
    let patient = day_word("patient").unwrap();
    assert!(!holds_word("The patients waited", patient));
    let happy = day_word("happy").unwrap();
    assert!(holds_word("I was happier then", happy));
    assert!(holds_word("Happiness is family", happy));
    // A short word is heard only as it is: I is no "is".
    let i = day_word("I").unwrap();
    assert!(holds_word("I live here", i));
    assert!(!holds_word("It is here", i));
    assert_eq!(forms_of(i), ["i"]);
}

#[test]
fn the_newer_endings_follow_english_spelling() {
    let forms = |word: &str| {
        forms_of(&DayWord {
            word: word.into(),
            meaning: String::new(),
            example: String::new(),
            questions: Vec::new(),
            forms: Vec::new(),
            exact: false,
            clues: None,
        })
    };
    assert!(forms("watch").contains(&"watches".into()));
    assert!(!forms("help").contains(&"helpes".into()));
    assert!(forms("safe").contains(&"safest".into()));
    assert!(forms("decide").contains(&"deciding".into()));
    assert!(forms("realistic").contains(&"realistically".into()));
    assert!(forms("gentle").contains(&"gently".into()));
    assert!(forms("hypothesis").contains(&"hypotheses".into()));
    assert!(!forms("late").contains(&"lately".into()));
    assert!(!forms("cook").contains(&"cooker".into()));
    // A phrase takes no endings, and is heard as its words in a row.
    let phrase = forms("thank you");
    assert_eq!(phrase, ["thank you"]);
}

#[test]
fn a_phrase_is_heard_as_its_words_in_a_row() {
    let entry = DayWord {
        word: "as well".into(),
        meaning: String::new(),
        example: String::new(),
        questions: Vec::new(),
        forms: Vec::new(),
        exact: false,
        clues: None,
    };
    assert!(holds_word("I like tea as well.", &entry));
    assert!(!holds_word("As I said, well done", &entry));
}

#[test]
fn a_first_answer_follows_with_her_question_and_the_rest_go_on_to_the_words() {
    let start = told("brave");
    assert_eq!(start.step(), WordStep::Follow);
    let (followed, step) = after_answer(
        &start,
        &WordAnswer { ask: Some("Were you scared at first?".into()), used: Some(true), ..answer("At the dentist") },
    );
    assert_eq!(step, WordMove::Follow { ask: "Were you scared at first?".into() });
    assert!(followed.following);
    assert_eq!(followed.used, vec![0]);
    assert_eq!(followed.step(), WordStep::Next);

    let (second, step) = after_answer(&followed, &answer("Yes a little"));
    assert_eq!(second.question, 1);
    assert!(!second.following);
    assert!(matches!(step, WordMove::Ask { missed: false, .. }));
    let (third, step) = after_answer(&second, &WordAnswer { ask: Some("Why?".into()), ..answer("My grandmother is brave") });
    assert_eq!(third.question, 2);
    assert!(matches!(step, WordMove::Ask { .. }));
    assert_eq!(third.used, vec![0, 1]);
    assert_eq!(third.step(), WordStep::End);

    let (done, step) = after_answer(&third, &answer("My friend was brave on stage"));
    assert!(done.done && done.finished());
    assert_eq!(step, WordMove::End { missed: false, now: true, used: Some(true) });
    let (after, step) = after_answer(&done, &answer("Bye"));
    assert_eq!(after, done);
    assert_eq!(step, WordMove::End { missed: false, now: false, used: None });
}

#[test]
fn a_no_that_holds_the_word_is_an_answer() {
    let start = told("busy");
    let (next, step) = after_answer(&start, &answer("No, not busy"));
    assert_eq!(next.stuck, 0);
    assert!(!matches!(step, WordMove::Again { .. }));
}

#[test]
fn a_learner_who_does_not_know_gets_an_example_once_then_ella_moves_on() {
    let start = told("brave");
    let (again, step) = after_answer(&start, &answer("I don't know"));
    assert_eq!(again.stuck, 1);
    let line = move_line(&step, "", day_word("brave").unwrap(), "Aarav");
    assert_eq!(line, "For example: I was brave at the dentist. Now you try!");
    let (moved, step) = after_answer(&again, &answer("I don't know"));
    assert_eq!(moved.question, 1);
    assert_eq!(moved.stuck, 0);
    assert_eq!(
        move_line(&step, "Nice.", day_word("brave").unwrap(), "Aarav"),
        "That's okay. Who is the bravest person you know?"
    );
}

#[test]
fn an_answer_she_could_not_make_out_is_asked_again_unless_it_holds_the_word() {
    let start = told("brave");
    let unclear = WordAnswer { unclear: true, ..answer("fish table go") };
    let (_, step) = after_answer(&start, &unclear);
    assert_eq!(move_line(&step, "", day_word("brave").unwrap(), ""), "Sorry, I didn't catch that. When were you brave?");
    let heard = WordAnswer { unclear: true, ..answer("brave dentist") };
    let (next, step) = after_answer(&start, &heard);
    assert_eq!(next.question, 1);
    assert!(matches!(step, WordMove::Ask { missed: false, .. }));
}

#[test]
fn the_last_answer_ends_on_praise_only_for_a_sentence_that_used_the_word() {
    let entry = day_word("patient").unwrap();
    let last = WordTalk { question: 2, ..told("patient") };
    let (_, step) = after_answer(&last, &WordAnswer { used: Some(true), ..answer("My teacher is patient") });
    assert_eq!(
        move_line(&step, "What a kind teacher.", entry, "Aarav"),
        "What a kind teacher. Well done, Aarav! Try to use patient today."
    );
    let (_, step) = after_answer(&last, &WordAnswer { used: Some(false), ..answer("I saw his patient") });
    assert_eq!(move_line(&step, "Patient here means calm.", entry, "Aarav"), "Patient here means calm. Try to use patient today.");
    let (_, step) = after_answer(&last, &answer("My teacher is patient"));
    assert_eq!(
        move_line(&step, &scripted_reaction(entry, "My teacher is patient", WordStep::End), entry, ""),
        "You used patient! Well done! Try to use patient today."
    );
}

#[test]
fn with_words_to_revise_the_last_answer_goes_on_to_the_first() {
    let mut last = WordTalk { question: 2, ..told("brave") };
    last.revise = vec![
        ReviseWord { word: "busy".into(), had: "2026-12-01".into() },
        ReviseWord { word: "happy".into(), had: "2026-12-03".into() },
    ];
    let (next, step) = after_answer(&last, &WordAnswer { used: Some(true), ..answer("My friend was brave on stage") });
    assert!(next.done);
    assert_eq!(next.revising, Some(0));
    assert!(!next.finished());
    assert_eq!(step, WordMove::Revise { missed: false, used: Some(true), word: "busy".into(), count: 2 });
    assert_eq!(
        move_line(&step, "What a brave friend.", day_word("brave").unwrap(), "Aarav"),
        "What a brave friend. Well done, Aarav! Now, two words from before. Do you remember busy? What does it mean?"
    );
    assert_eq!(next.current_ask(), "What does busy mean?");
}

#[test]
fn each_revised_word_is_judged_told_and_kept_and_the_last_finishes_the_talk() {
    let start = revising(&["busy", "happy", "brave"]);
    let (second, line, finished) = after_revising(&start, Knew::Right, "Aarav");
    assert!(!finished);
    assert_eq!(second.revising, Some(1));
    assert_eq!(second.cards.get("busy"), Some(&true));
    assert_eq!(
        line,
        "Yes! Busy means you have a lot of work and no free time. Next, happy. What does it mean?"
    );
    // A bare yes is asked to say what it means; a second is taken for no.
    let (explain, line, _) = after_revising(&second, Knew::Yes, "Aarav");
    assert!(explain.revise_explain);
    assert_eq!(explain.revising, Some(1));
    assert_eq!(line, "Great! Tell me what it means.");
    assert_eq!(explain.current_ask(), EXPLAIN_ASK);
    let (third, line, _) = after_revising(&explain, Knew::Yes, "Aarav");
    assert!(!third.revise_explain);
    assert_eq!(third.cards.get("happy"), Some(&false));
    assert_eq!(
        line,
        "That's okay. Happy means you feel good, and you want to smile. For example: The baby is happy with her new \
         toy. We'll try it again tomorrow. Last one: brave. What does it mean?"
    );
    // One Ella could not judge is thanked and kept as neither.
    let (over, line, finished) = after_revising(&third, Knew::Said, "Aarav");
    assert!(finished && over.finished());
    assert_eq!(over.revising, Some(3));
    assert_eq!(over.cards.get("brave"), None);
    assert!(line.starts_with("Thank you! Brave means") && line.ends_with("Great revising, Aarav!"), "{line}");
    // Nothing more to revise: a word more hears the short line.
    assert_eq!(over.revising_now(), None);
    let (after, step) = after_answer(&over, &answer("bye"));
    assert_eq!(after, over);
    assert_eq!(move_line(&step, "", day_word("brave").unwrap(), ""), AFTER_END);
}

#[test]
fn the_card_shows_the_word_revised_and_the_row_of_todays_words() {
    let plain = told("brave").shown();
    assert_eq!(plain.text, "brave");
    assert!(plain.revising.is_none() && plain.today.is_empty());

    let mut before = revising(&["busy", "happy"]);
    before.done = false;
    before.revising = None;
    let shown = before.shown();
    assert_eq!(shown.text, "brave");
    let states: Vec<(&str, &str)> = shown.today.iter().map(|word| (word.text.as_str(), word.state.as_str())).collect();
    assert_eq!(states, [("brave", "now"), ("busy", "next"), ("happy", "next")]);
    assert!(shown.today[0].new && !shown.today[1].new);

    let (second, _, _) = after_revising(&revising(&["busy", "happy"]), Knew::Right, "");
    let shown = second.shown();
    assert_eq!(shown.text, "happy");
    assert_eq!(shown.revising, Some(WordRevising { at: 2, of: 2, had: "2026-12-01".into() }));
    let states: Vec<&str> = shown.today.iter().map(|word| word.state.as_str()).collect();
    assert_eq!(states, ["done", "knew", "now"]);

    let (over, _, _) = after_revising(&second, Knew::Wrong, "");
    let shown = over.shown();
    assert_eq!(shown.text, "happy", "the card stays on the last");
    let states: Vec<&str> = shown.today.iter().map(|word| word.state.as_str()).collect();
    assert_eq!(states, ["done", "knew", "again"]);
}

#[test]
fn her_words_are_cut_to_the_sentences_that_leave_her_question_room() {
    let line = fitted(
        "The dentist! You were really brave that day. I think that is wonderful and very grown up of you, truly.",
        "Who is the bravest person you know?",
    );
    assert_eq!(line, "The dentist! You were really brave that day. Who is the bravest person you know?");
    assert!(line.chars().count() <= LINE_CHARS);
    let long = "A".repeat(120);
    assert!(fitted(&format!("{long}. More."), "Q?").starts_with(&long));
}

#[test]
fn without_the_model_she_says_they_used_it_or_thanks_them() {
    let brave = day_word("brave").unwrap();
    assert_eq!(scripted_reaction(brave, "I was brave", WordStep::Next), "You used brave!");
    assert_eq!(scripted_reaction(brave, "At school", WordStep::Next), "Thank you!");
    assert_eq!(scripted_reaction(brave, "At school", WordStep::End), "");
}

#[test]
fn a_kept_talk_reads_back_and_a_talk_kept_before_the_meaning_was_asked_is_told() {
    let mut state = told("brave");
    state.used = vec![0, 2];
    state.following = true;
    assert_eq!(read_word_talk(&keep(&state)), Some(state));
    let old = read_word_talk(r#"{"word":"brave","question":1}"#).unwrap();
    assert_eq!(old.meaning, Meaning::Told);
    assert_eq!(old.question, 1);
    assert_eq!(old.first_clue, None);
    assert_eq!(read_word_talk(r#"{"question":1}"#), None);
    assert_eq!(read_word_talk("oops"), None);
}

#[test]
fn a_talk_with_clues_and_words_to_revise_keeps_in_the_phones_shape() {
    let (mut state, _, _) = after_revising(&revising(&["busy", "happy"]), Knew::Close, "");
    state.revise_explain = true;
    state.clued = true;
    state.first_clue = Some(true);
    let kept = keep(&state);
    assert!(kept.contains(r#""firstClue":true"#) && kept.contains(r#""reviseExplain":true"#), "{kept}");
    assert!(kept.contains(r#""cards":{"busy":true}"#) && kept.contains(r#""revise":[{"word":"busy","had":"2026-12-01"}"#));
    assert_eq!(read_word_talk(&kept), Some(state));
    // A plain talk keeps none of them.
    let plain = keep(&told("brave"));
    assert!(!plain.contains("revise") && !plain.contains("cards") && !plain.contains("clued"), "{plain}");
    // What does not hold is dropped.
    let odd = read_word_talk(
        r#"{"word":"brave","question":2,"done":true,"revise":[{"word":"busy","had":"yesterday"},{"word":"","had":"2026-12-01"}],"revising":5,"reviseExplain":true,"cards":{"busy":"yes","happy":false},"meaning":"clue"}"#,
    )
    .unwrap();
    assert!(odd.revise.is_empty() && odd.revising.is_none() && !odd.revise_explain);
    assert_eq!(odd.cards.len(), 1);
    assert_eq!(odd.meaning, Meaning::Clue);
}

#[test]
fn the_recap_says_they_used_the_word_and_never_fixes_the_word_misheard() {
    let mut state = told("brave");
    let answers = ["At the dentist", "Yes a little", "My grandmother is brave", "My friend was brave on stage"];
    state.used = vec![1, 2];
    assert_eq!(went_well(&state, &answers)[0], "Used brave in your own sentence");
    assert_eq!(went_well(&state, &answers).len(), 2);
    state.used = vec![0];
    assert_eq!(went_well(&state, &answers)[0], "Used brave in your answers");
    state.used = Vec::new();
    assert!(!went_well(&state, &answers)[0].contains("brave"));

    let brave = day_word("brave").unwrap();
    let fix = |said: &str, better: &str| Fix { said: said.into(), better: better.into() };
    assert!(misheard_word(&fix("I was brief", "I was brave"), brave));
    assert!(!misheard_word(&fix("I is brave", "I am brave"), brave));
    assert!(!misheard_word(&fix("I go to school", "I went to school"), brave));
}

#[test]
fn the_topic_is_word_builder_under_its_old_id() {
    let topic = topic();
    assert_eq!(topic.id, WORD_TOPIC_ID);
    assert_eq!(topic.label, "Word builder");
    assert_eq!(topic.meta, "WORD BUILDER · ~2 MIN");
}

#[test]
fn sentences_are_cut_after_their_stops() {
    assert_eq!(sentences_of("Hi Aarav! Today's word is brave. Ok?"), ["Hi Aarav!", "Today's word is brave.", "Ok?"]);
    assert_eq!(sentences_of("Wow!! Nice"), ["Wow!!", "Nice"]);
    assert!(sentences_of("  ").is_empty());
}

#[test]
fn answers_compare_without_case_punctuation_or_a_long_hum() {
    assert_eq!(comparable("Hmmmm... I DON'T know!"), "hmm i dont know");
    assert_eq!(comparable("Ummmmm"), "umm");
    assert_eq!(comparable("It’s brave"), "its brave");
}

#[test]
fn every_word_has_three_questions_the_last_for_a_sentence_and_a_meaning_that_names_it() {
    // `went_well`, the END prompt and Ella's meaning lines rely on both.
    for entry in lists().iter().flat_map(|list| &list.words).chain(&all().retired) {
        let last = &entry.questions.last().unwrap().ask;
        assert!(
            last.starts_with("Say a sentence") || last.starts_with("Use ") || last.starts_with("Say how"),
            "{}: {last}",
            entry.word
        );
        assert!(entry.meaning.to_lowercase().contains(&entry.word.to_lowercase()), "{}: {}", entry.word, entry.meaning);
    }
}

#[test]
fn no_word_is_heard_in_another_lists_word() {
    // A word that is a form of another's would count as using that one.
    let all: Vec<&DayWord> = lists().iter().flat_map(|list| &list.words).collect();
    for entry in &all {
        let heard: Vec<&str> = all
            .iter()
            .filter(|other| other.word != entry.word && !other.word.contains(' ') && holds_word(&other.word, entry))
            .map(|other| other.word.as_str())
            .collect();
        assert!(heard.is_empty(), "{} is heard in {heard:?}", entry.word);
    }
    assert!(!holds_word("explicitly", day_word("explicit").unwrap()));
    assert!(holds_word("the basics", day_word("basic").unwrap()));
}

#[test]
fn a_contraction_is_heard_as_the_words_it_stands_for() {
    let holds = |said: &str, word: &str| holds_word(said, day_word(word).unwrap());
    assert!(holds("I'm Asha.", "I"));
    assert!(holds("She says I’m funny.", "I"));
    assert!(holds("You're my friend", "you"));
    assert!(holds("I've got a cat", "have"));
    assert!(holds("It's my bag", "be"));
    assert!(holds("I can't swim", "can"));
    assert!(!holds("I'm Asha.", "you"));
    assert_eq!(in_full("Won't you? I'm here, aren't we."), "will not you? i am here, are not we.");
}

#[test]
fn only_a_pronouns_s_is_is_and_an_id_before_been_is_had() {
    let holds = |said: &str, word: &str| holds_word(said, day_word(word).unwrap());
    // On the day of be, a possessive is no form of it.
    assert!(!holds("My mother's phone", "be"));
    assert!(!holds("My sister's bag", "be"));
    for said in ["It's my bag", "He's tall", "She's my friend", "That's my phone", "There's a cat", "What's that?"] {
        assert!(holds(said, "be"), "{said:?}");
    }
    assert_eq!(in_full("My sister's bag, and that's it."), "My sister's bag, and that is it.");
    // "I'd been" is had; "I'd like" stays would.
    assert!(holds("I'd been to Delhi", "have"));
    assert!(!holds("I'd like some tea", "have"));
    assert_eq!(in_full("I'd been there. I'd go."), "i had been there. i would go.");
}

#[test]
fn only_a_bare_i_dont_know_needs_no_model() {
    for said in ["I don't know", "I don't know.", "No idea", "pata nahi", "", "hmm", "pass"] {
        assert!(only_stuck(said), "{said:?}");
    }
    for said in ["Don't know, I want to die", "Don't know, my father hits me", "Not sure, nobody talks to me"] {
        assert!(stuck_on(said), "{said:?} is stuck");
        assert!(!only_stuck(said), "{said:?} says more");
    }
    // Only a bare "I don't know": anything else is the model's to judge.
    for said in ["Umm, I don't know.", "No", "I think it means sad"] {
        assert!(!only_stuck(said), "{said:?}");
    }
}

#[test]
fn i_dont_know_holding_the_word_is_not_knowing_unless_the_model_heard_it_used() {
    let talk = told("I");
    let (_, step) = after_answer(&talk, &answer("I don't know"));
    assert!(matches!(step, WordMove::Again { unclear: false, .. }), "{step:?}");
    let used = WordAnswer { used: Some(true), ..answer("I don't know") };
    let (next, step) = after_answer(&talk, &used);
    assert!(!matches!(step, WordMove::Again { .. }) && next.used == [0], "{step:?}");
    // "No, I'm not sure." on the day of sure, as the model heard it.
    let sure = WordAnswer { used: Some(true), ..answer("No, I'm not sure.") };
    assert_eq!(after_answer(&told("sure"), &sure).0.used, [0]);
}

#[test]
fn a_revise_answer_nobody_judged_is_kept_apart_and_reads_back() {
    let (next, line, _) = after_revising(&revising(&["already", "ever"]), Knew::Said, "Asha");
    assert!(line.starts_with("Thank you! Already means"), "{line}");
    assert!(next.cards.is_empty());
    assert_eq!(next.unjudged, ["already"]);
    assert_eq!(read_word_talk(&keep(&next)).unwrap(), next);
    assert!(!keep(&revising(&["already"])).contains("unjudged"));
}

#[test]
fn a_fix_that_puts_a_word_of_the_talk_where_another_was_heard_is_dropped_but_a_small_words_is_kept() {
    let fixes = |said: &str, better: &str| ella_prompts::notes::fixes_from(&[said], &[better.to_owned()], 3);
    // "This is" heard as "These is", while revising this.
    let misheard = fixes("These is a thing near me", "This is a thing near me");
    assert_eq!(misheard.len(), 1, "fixes_from keeps it, so only this filter drops it");
    assert!(misheard_in(&misheard[0], &revising(&["this"])));
    assert!(!misheard_in(&misheard[0], &told("brave")));
    // On the day of my, "Name is Asha" is the learner's own to fix.
    let my = fixes("Name is Asha Rao", "My name is Asha Rao");
    assert_eq!(my.len(), 1);
    assert!(!misheard_in(&my[0], &told("my")));
    let be = fixes("I happy today", "I am happy today");
    assert_eq!(be.len(), 1);
    assert!(!misheard_in(&be[0], &told("be")));
}

#[test]
fn the_card_after_revising_names_todays_word() {
    let talk = WordTalk { revising: Some(1), ..revising(&["already"]) };
    assert_eq!(talk.shown().text, "already");
    assert_eq!(talk.shown_today().text, "brave");
}
