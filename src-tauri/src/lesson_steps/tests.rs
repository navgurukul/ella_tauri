//! Quick practice's steps and rules, as Ella Mobile's
//! `lesson_step_questions_test.ts` holds the questions to their shape and
//! `lesson_steps_test.ts` checks the order answers are shown in, a step as
//! sent and the answers read back.

use regex::Regex;

use super::*;
use crate::curriculum;

/// What fits on the step's card, its answers and Ella's line after one, in characters.
const LONGEST_TEXT: usize = 72;
const LONGEST_OPTION: usize = 34;
const LONGEST_WHY: usize = 90;

/// What Ella says over a question stays on one line with what she says first.
const LONGEST_ASK: usize = 34;

/// A skill of Share Stories' first step, where a new learner starts.
const PRESENT_PERFECT: &str = "A2:U1-GRA-01";
/// A skill of Share Stories' first step whose step is a One-minute talk.
const REPHRASING: &str = "A2:U1-FLU-01";
/// A skill whose step Desktop leaves out: Mobile's is on another skill.
const EVERYDAY_PHRASES: &str = "A2:U1-VOC-02";

fn written() -> Vec<(&'static str, &'static WrittenStep)> {
    lesson_steps()
        .iter()
        .filter_map(|(key, step)| match step {
            LessonStep::Written(written) => Some((key.as_str(), written)),
            LessonStep::Mode { .. } => None,
        })
        .collect()
}

fn written_for(key: &str) -> &'static WrittenStep {
    match step_for(key) {
        Some(LessonStep::Written(written)) => written,
        other => panic!("{key}: {other:?}"),
    }
}

fn mode(name: &str) -> LessonStep {
    LessonStep::Mode { mode: name.to_owned() }
}

fn blanks(text: &str) -> usize {
    text.matches(BLANK).count()
}

fn keys_of(code: &str) -> Vec<(String, &'static str)> {
    let level = curriculum::level(code).unwrap();
    level
        .steps
        .iter()
        .flat_map(|step| step.skills.iter().map(|skill| (curriculum::skill_key(code, &skill.id), skill.label.as_str())))
        .collect()
}

#[test]
fn every_step_is_for_a_skill_the_curriculum_has_but_indirect_questions_not_yet_taken_up() {
    let missing: Vec<&str> =
        lesson_steps().keys().map(String::as_str).filter(|key| curriculum::skill_at(key).is_none()).collect();
    assert_eq!(missing, ["A2:U5-GRA-02"]);
}

#[test]
fn every_level_has_steps_for_all_but_the_skills_none_readies_and_the_two_left_out() {
    let without = |code: &str| -> Vec<&'static str> {
        keys_of(code).into_iter().filter(|(key, _)| step_for(key).is_none()).map(|(_, label)| label).collect()
    };
    assert_eq!(without("A0"), Vec::<&str>::new());
    assert_eq!(without("A1"), Vec::<&str>::new());
    // Idioms and Cleft sentences: Mobile's steps on those keys are on other
    // skills, since Mobile's curriculum was revised.
    assert_eq!(without("A2"), ["Idioms", "Formal and casual", "Switching topics", "Joining in"]);
    assert_eq!(without("B1"), ["Staying coherent", "Cleft sentences", "Spontaneous talk", "Being myself"]);
    assert_eq!(without("B2"), ["Feeling natural"]);
    assert_eq!(without("C1"), ["English as mine", "No barriers"]);
}

#[test]
fn a_written_step_says_what_to_do_with_its_questions_in_one_short_line() {
    let sentence = Regex::new(r"^[A-Z].*[.?]$").unwrap();
    for (key, step) in written() {
        assert!(!step.ask.is_empty() && step.ask.chars().count() <= LONGEST_ASK, "{key}: {}", step.ask);
        assert!(sentence.is_match(&step.ask), "{key}: {}", step.ask);
        // Only a step of blanks speaks of one.
        if step.ask.contains("blank") {
            assert_eq!(blanks(&step.questions[0].text), 1, "{key}");
        }
    }
}

#[test]
fn a_written_step_asks_five_questions_none_of_them_twice() {
    for (key, step) in written() {
        assert!(!step.title.trim().is_empty(), "{key}");
        assert_eq!(step.questions.len(), QUESTIONS_PER_STEP, "{key}");
        let texts: HashSet<&str> = step.questions.iter().map(|each| each.text.as_str()).collect();
        assert_eq!(texts.len(), QUESTIONS_PER_STEP, "{key}");
    }
}

#[test]
fn a_steps_questions_are_all_blanks_to_fill_or_none_of_them_is() {
    for (key, step) in written() {
        let counts: HashSet<usize> = step.questions.iter().map(|each| blanks(&each.text)).collect();
        assert!(counts.len() == 1 && *counts.iter().next().unwrap() <= 1, "{key}: {counts:?} blanks");
    }
}

#[test]
fn a_question_fits_its_card_short_whole_and_never_a_levels_code() {
    let code = Regex::new(r"\b(A0|A1|A2|B1|B2|C1)\b").unwrap();
    let run_in = Regex::new(&format!(r"\w{BLANK}|{BLANK}\w")).unwrap();
    for (key, step) in written() {
        for StepQuestion { text, .. } in &step.questions {
            let at = format!("{key}: \"{text}\"");
            assert!(text == text.trim() && text.chars().count() <= LONGEST_TEXT, "{at}");
            assert!(text.ends_with(['.', '?', '!']), "{at} does not end a sentence");
            assert!(!code.is_match(text), "{at}");
            // A blank stands alone, never run into a word.
            assert!(!run_in.is_match(text), "{at}");
        }
    }
}

#[test]
fn a_question_has_three_different_answers_each_short_enough_for_its_pill() {
    for (key, step) in written() {
        for StepQuestion { text, options, .. } in &step.questions {
            let at = format!("{key}: \"{text}\"");
            let different: HashSet<String> = options.iter().map(|each| each.to_lowercase()).collect();
            assert_eq!(different.len(), 3, "{at}");
            for option in options {
                assert!(option == option.trim() && !option.is_empty(), "{at}: \"{option}\"");
                assert!(option.chars().count() <= LONGEST_OPTION, "{at}: \"{option}\"");
            }
        }
    }
}

#[test]
fn a_blanks_answers_are_words_to_put_in_it_any_other_questions_are_whole_lines() {
    for (key, step) in written() {
        for StepQuestion { text, options, .. } in &step.questions {
            for option in options {
                let whole = option.ends_with(['.', '?', '!']);
                assert_eq!(whole, blanks(text) == 0, "{key}: \"{text}\": \"{option}\"");
            }
        }
    }
}

#[test]
fn an_answer_that_starts_a_sentence_is_written_with_a_capital_any_other_without() {
    let starts = Regex::new(&format!(r"(^|[.?!] ){BLANK}")).unwrap();
    for (key, step) in written() {
        for StepQuestion { text, options, .. } in step.questions.iter().filter(|each| blanks(&each.text) == 1) {
            for option in options {
                // "I think" starts with a capital wherever it stands.
                if option.starts_with("I ") {
                    continue;
                }
                let capital = option.starts_with(|c: char| c.is_ascii_uppercase());
                assert_eq!(capital, starts.is_match(text), "{key}: \"{text}\": \"{option}\"");
            }
        }
    }
}

#[test]
fn why_is_one_short_line_that_can_follow_yes_and_not_yet_alike() {
    let verdict = Regex::new(r"^(Yes|No|Not yet|Right|Wrong|Correct)\b").unwrap();
    for (key, step) in written() {
        for StepQuestion { text, why, .. } in &step.questions {
            let at = format!("{key}: \"{text}\": \"{why}\"");
            assert!(why == why.trim() && !why.is_empty() && why.chars().count() <= LONGEST_WHY, "{at}");
            assert!(why.ends_with(['.', '?', '!']), "{at}");
            assert!(why.starts_with(|c: char| c.is_ascii_uppercase()), "{at}");
            assert!(!verdict.is_match(why), "{at}");
        }
    }
}

#[test]
fn why_names_the_right_answer_or_the_words_it_stands_in() {
    for (key, step) in written() {
        for StepQuestion { text, options: [right, ..], why } in &step.questions {
            // An idiom's line gives its meaning; a line to say is too long to quote.
            if blanks(text) == 0 {
                continue;
            }
            let said = why.to_lowercase();
            assert!(
                right.to_lowercase().split(' ').any(|word| said.contains(word)),
                "{key}: \"{text}\": \"{why}\" never says \"{right}\""
            );
        }
    }
}

#[test]
fn a_step_in_one_of_mobiles_modes_is_never_counted_so_its_lesson_comes_without_one() {
    let in_modes: Vec<(&String, &LessonStep)> =
        lesson_steps().iter().filter(|(_, step)| matches!(step, LessonStep::Mode { .. })).collect();
    assert_eq!(in_modes.len(), 20);
    for (key, step) in in_modes {
        let LessonStep::Mode { mode } = step else { unreachable!() };
        assert!(["minute", "story", "picture"].contains(&mode.as_str()), "{key}: {mode}");
        assert!(!counted(step), "{key}");
        assert!(!still_to_do(key, step, &StepState::default()), "{key}");
        assert_eq!(step_view(key, step), None, "{key}");
    }
    assert!(written().iter().all(|(_, step)| counted(&LessonStep::Written((*step).clone()))));
}

#[test]
fn step_for_gives_a_skill_its_step_and_nothing_for_a_skill_without_one() {
    let past = written_for("A2:U2-GRA-01");
    assert_eq!((past.title.as_str(), past.ask.as_str()), ("Fill in the blanks", "Tap what fits in the blank."));
    assert_eq!(
        past.questions[0],
        StepQuestion {
            text: "While I ___ dinner, the lights went out.".into(),
            options: ["was cooking".into(), "cook".into(), "am cooking".into()],
            why: "The cooking was going on when the lights went out.".into(),
        }
    );
    assert_eq!(step_for("A2:U2-FLU-01"), Some(&mode("story")));
    assert_eq!(step_for("A2:U4-FLU-01"), Some(&mode("minute")));
    assert_eq!(step_for("A2:U5-FLU-02"), None);
    assert_eq!(written_for("B1:U2-GRA-01").questions[0].options, ["would have passed", "will pass", "have passed"]);
    // Story time stops at Share Stories: Explain Ideas's talks are a minute long.
    assert_eq!(step_for("B1:U1-FLU-01"), Some(&mode("minute")));
    assert_eq!(step_for("B1:U5-FLU-02"), None);
    assert_eq!(written_for("B2:U1-GRA-01").questions[0].options, ["have I met", "I have met", "I met"]);
    assert_eq!(step_for("B2:U3-FLU-01"), Some(&mode("minute")));
    assert_eq!(step_for("B2:U5-FLU-02"), None);
    assert_eq!(written_for("C1:U1-GRA-01").questions[0].options, ["Were", "Had", "Did"]);
    assert_eq!(step_for("C1:U2-FLU-01"), Some(&mode("minute")));
    assert_eq!(step_for("C1:U5-FLU-02"), None);
    assert_eq!(written_for("A0:U1-GRA-01").questions[1].options, ["The", "A", "Is"]);
    // Naming things and describing a place are Picture talks, made for these two levels.
    assert_eq!(step_for("A0:U1-FLU-01"), Some(&mode("picture")));
    assert_eq!(step_for("A1:U1-FLU-01"), Some(&mode("picture")));
    // Story time opens at Everyday Talk, not before.
    assert_eq!(step_for("A1:U5-GRA-01"), Some(&mode("story")));
    let keep_going = written_for("A0:U5-FLU-01");
    assert_eq!(
        (keep_going.title.as_str(), keep_going.ask.as_str()),
        ("Keep it going", "Tap what keeps the talk going.")
    );
    assert_eq!(written_for("A1:U2-GRA-02").questions[0].options, ["went", "goed", "go"]);
    assert_eq!(step_for("Z9:U1-VOC-01"), None);
    // The two left out, on skills Desktop's curriculum has not taken up.
    assert_eq!(step_for(EVERYDAY_PHRASES), None);
    assert_eq!(step_for("B1:U4-GRA-02"), None);
}

#[test]
fn a_questions_answers_are_shown_in_an_order_of_its_own_the_same_every_time() {
    let mut places = [0usize; 3];
    let steps = written();
    for (key, step) in &steps {
        let mut right = Vec::new();
        for index in 0..step.questions.len() {
            let order = shown_order(key, index);
            let mut sorted = order;
            sorted.sort_unstable();
            assert_eq!(sorted, [0, 1, 2], "{key} {index}");
            assert_eq!(shown_order(key, index), order);
            let at = order.iter().position(|&from| from == 0).unwrap();
            right.push(at);
            places[at] += 1;
        }
        // A learner who taps the same place all the way is never right every
        // time, nor even most of the time.
        for place in 0..3 {
            let there = right.iter().filter(|&&each| each == place).count();
            assert!((1..=2).contains(&there), "{key}: the right answer's places are {right:?}");
        }
    }
    // Over every question, the right answer has no usual place.
    let all = steps.len() * QUESTIONS_PER_STEP;
    for count in places {
        assert!(count * 5 >= all && count * 2 <= all, "{places:?}");
    }
    // A longer step goes on mixing, and the two wrong answers swap about too.
    let long: Vec<[usize; 3]> = (0..15).map(|index| shown_order(EVERYDAY_PHRASES, index)).collect();
    let rights: HashSet<usize> = long.iter().map(|order| order.iter().position(|&from| from == 0).unwrap()).collect();
    assert_eq!(rights.len(), 3);
    let orders: HashSet<[usize; 3]> = long.into_iter().collect();
    assert!(orders.len() >= 5);
}

#[test]
fn the_order_answers_are_shown_in_is_mobiles_to_the_place() {
    // Worked out by Mobile's own shownOrder, so a step reads the same on both.
    assert_eq!(
        (0..5).map(|index| shown_order(PRESENT_PERFECT, index)).collect::<Vec<_>>(),
        MOBILE_PRESENT_PERFECT
    );
}

/// `shownOrder("A2:U1-GRA-01", 0..5)` on Ella Mobile.
const MOBILE_PRESENT_PERFECT: [[usize; 3]; 5] = [[0, 1, 2], [2, 1, 0], [1, 0, 2], [0, 2, 1], [1, 0, 2]];

#[test]
fn a_written_step_is_sent_whole_its_answers_as_shown_the_right_one_marked_and_why() {
    let step = step_for(PRESENT_PERFECT).unwrap();
    let written = written_for(PRESENT_PERFECT);
    let Some(StepView::Written { title, skill, ask, questions }) = step_view(PRESENT_PERFECT, step) else {
        panic!("a written step is sent");
    };
    assert_eq!(
        (title.as_str(), skill.as_str(), ask.as_str()),
        ("Fill in the blanks", PRESENT_PERFECT, "Tap what fits in the blank.")
    );
    assert_eq!(questions.len(), QUESTIONS_PER_STEP);
    for (question, written) in questions.iter().zip(&written.questions) {
        assert_eq!(question.text, written.text);
        assert_eq!(question.why, written.why);
        let mut shown = question.options.clone();
        shown.sort();
        let mut options = written.options.to_vec();
        options.sort();
        assert_eq!(shown, options);
        assert_eq!(question.options[question.answer], written.options[0]);
    }
    // A step in a mode is not sent: Desktop has none of the modes.
    assert_eq!(step_view(REPHRASING, step_for(REPHRASING).unwrap()), None);
    // As the window reads it.
    let json = serde_json::to_value(step_view(PRESENT_PERFECT, step).unwrap()).unwrap();
    assert_eq!(json["kind"], "written");
    assert_eq!(json["skill"], PRESENT_PERFECT);
    assert_eq!(json["questions"][0]["text"], written.questions[0].text.as_str());
}

#[test]
fn the_answers_the_window_sends_are_read_back_by_where_each_was_shown() {
    let written = written_for(PRESENT_PERFECT);
    let Some(StepView::Written { questions, .. }) = step_view(PRESENT_PERFECT, step_for(PRESENT_PERFECT).unwrap())
    else {
        panic!("a written step is sent");
    };
    // Right, wrong, not answered, right, wrong.
    let wrong = |i: usize| (questions[i].answer + 1) % 3;
    let picks = format!("{}{}-{}{}", questions[0].answer, wrong(1), questions[3].answer, wrong(4));
    let kept = |picked: &str, right: bool| Some(KeptAnswer { picked: picked.to_owned(), right });
    assert_eq!(
        read_answers(PRESENT_PERFECT, &picks),
        Some(vec![
            kept(&written.questions[0].options[0], true),
            kept(&questions[1].options[wrong(1)], false),
            None,
            kept(&written.questions[3].options[0], true),
            kept(&questions[4].options[wrong(4)], false),
        ])
    );
    assert_eq!(read_answers(PRESENT_PERFECT, "-----"), Some(vec![None, None, None, None, None]));
    for bad in ["", "0", "0000", "000000", "3----", "0 ---", "0,1,2", "abcde", "٠----"] {
        assert_eq!(read_answers(PRESENT_PERFECT, bad), None, "\"{bad}\"");
    }
    // A step that is a talk, and a skill with none, have no answers to read.
    assert_eq!(read_answers(REPHRASING, "0----"), None);
    assert_eq!(read_answers("A2:U5-FLU-02", "0----"), None);
}

#[test]
fn ella_reads_out_the_sentence_with_its_right_answer_in_it() {
    let question = |text: &str| StepQuestion {
        text: text.into(),
        options: ["was cooking".into(), "cook".into(), "am cooking".into()],
        why: "Why.".into(),
    };
    assert_eq!(
        spoken(&question("While I ___ dinner, the lights went out.")),
        "While I was cooking dinner, the lights went out."
    );
    // A question with no blank: what it asks is answered.
    assert_eq!(spoken(&question("What does it mean to break the ice?")), "was cooking");
    // A line to say back: the line it is said to.
    assert_eq!(spoken(&question("Hi! How are you?  ")), "was cooking");
    assert_eq!(spoken(&question("I am new here.")), "I am new here.");
    // Every written step's: never a blank left in it.
    for (key, step) in written() {
        for question in &step.questions {
            assert!(!spoken(question).contains(BLANK), "{key}: {}", question.text);
        }
    }
}

#[test]
fn a_step_is_to_do_until_done_since_the_last_lesson_or_a_lesson_is_begun() {
    let step = step_for(PRESENT_PERFECT).unwrap();
    assert!(still_to_do(PRESENT_PERFECT, step, &StepState::default()));
    let done = StepState { begun: false, written: HashSet::from([PRESENT_PERFECT.to_owned()]) };
    assert!(!still_to_do(PRESENT_PERFECT, step, &done));
    // Another skill's step done is not this one.
    let other = StepState { begun: false, written: HashSet::from(["A2:U2-GRA-01".to_owned()]) };
    assert!(still_to_do(PRESENT_PERFECT, step, &other));
    let begun = StepState { begun: true, written: HashSet::new() };
    assert!(!still_to_do(PRESENT_PERFECT, step, &begun));
}
