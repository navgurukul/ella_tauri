//! What the cloud's model is asked in a Guess it talk, and how its answers
//! are read: Ella Mobile's `askNext`, `answerAsk` and `fitAsk` (`guess.ts`),
//! word for word.
//!
//! The game is the app's own (`crate::guess`): the model never moves it on.
//! It words Ella's next question or guess in her game, her answer to the
//! learner's question in theirs, and judges whether a written thing fits the
//! game's scene. Each answers in JSON, read here; anything unusable is
//! `None`, and the talk says its fixed line instead (`guess::scripted_ask`,
//! `guess::scripted_answer`), or, for the fit, ends with no claim either way
//! (`guess::UNJUDGED_NOTE`).

use std::sync::OnceLock;

use regex::Regex;
use serde_json::{json, Value};

use crate::{
    curriculum,
    infrastructure::word_prompt::SAFETY_RULES,
    guess::{bare, named, names, scene_of, transcript_of, Answered, Asked, Fit, GuessTalk, Move, Scene, MOST_QUESTIONS},
};

/// How Ella's asking prompt begins.
pub const ASK_OPENING: &str = "You are Ella, playing a guessing game in spoken English";

/// How Ella's answering prompt begins.
pub const ANSWER_OPENING: &str = "You are Ella, answering in a guessing game in spoken English";

/// How Ella's asking and answering prompts close, after their JSON: as Word
/// builder's and News talk's, the model says first whether it heard what
/// needs her line on help.
pub const CONCERN_FIELD: &str = "- concern: write it first. true only as the safety rules say, else false.";

/// Whether the model heard, in the learner's answer or question, what needs
/// Ella's fixed line on help (`SAFETY_RULES`).
pub fn heard_concern(value: &Value) -> bool {
    value.get("concern") == Some(&Value::Bool(true))
}

/// How the fit prompt begins.
pub const FIT_OPENING: &str = "You judge one word in a guessing game";

fn learner_level(level: &str) -> String {
    format!("with a learner whose English level is {} ({level}).", curriculum::level_name(level))
}

/// What Ella is told to ask next in her game with: her next question, or
/// her guess; on her `last` question, always a guess.
pub fn ask_prompt(scene: &Scene, talk: &GuessTalk, level: &str, last: bool) -> String {
    [
        format!("{ASK_OPENING} {}", learner_level(level)),
        format!("The learner thought of {} and wrote it down. You cannot see it.", scene.about),
        "You find it by asking yes-or-no questions, one at a time.".into(),
        format!(
            "You have asked {} of {MOST_QUESTIONS} questions; a guess counts as a question.",
            talk.asked
        ),
        "Rules:".into(),
        "- Say one short, warm line of at most 14 words: react to their answer in two to four words, then ask ONE new yes-or-no question, or guess.".into(),
        "- Use simple, everyday words the learner knows. Never repeat a question you already asked.".into(),
        "- When you are fairly sure, guess like this: \"Is it a banana?\"".into(),
        "- Naming one particular thing (\"Is it a towel?\") is a guess: use move \"guess\", with that thing in guess. A question about a kind or a feature (\"Is it a fruit?\", \"Is it soft?\") is move \"ask\".".into(),
        if last {
            "- This is your LAST question: you MUST guess now.".into()
        } else {
            "- If their answer was unclear, ask your question again, more simply.".into()
        },
        SAFETY_RULES.into(),
        "Answer with JSON only: {\"concern\": false, \"move\": \"ask\" or \"guess\", \"say\": \"your line\", \"guess\": \"the thing you guess, a word or two, or empty when you ask\"}".into(),
        CONCERN_FIELD.into(),
    ]
    .join("\n")
}

/// The messages for Ella's next line in her game, after the learner's answer `said`.
pub fn ask_messages(talk: &GuessTalk, level: &str, said: &str, last: bool) -> Vec<Value> {
    let scene = scene_of(&talk.scene);
    vec![
        json!({"role": "system", "content": ask_prompt(scene, talk, level, last)}),
        json!({
            "role": "user",
            "content": format!(
                "The game so far:\n{}\nYou just asked: {}\nThey said: {said}",
                so_far(talk),
                talk.line
            ),
        }),
    ]
}

fn so_far(talk: &GuessTalk) -> String {
    let transcript = transcript_of(talk);
    if transcript.is_empty() {
        "(nothing yet)".into()
    } else {
        transcript
    }
}

/// Ella's next question or guess out of the model's JSON; `None` when it is
/// no use. A question naming one of the scene's own things is a guess,
/// whatever the model called it, and a guess is always said.
pub fn read_asked(value: &Value, last: bool, scene: &Scene) -> Option<Asked> {
    static NAMING: OnceLock<Regex> = OnceLock::new();
    if !value.is_object() {
        return None;
    }
    let mut say = string_field(value, "say").map(str::trim).unwrap_or_default().to_owned();
    let mut step = match string_field(value, "move") {
        Some("guess") => Move::Guess,
        Some("ask") => Move::Ask,
        _ => return None,
    };
    let mut guess = string_field(value, "guess").map(bare).unwrap_or_default();
    if say.is_empty() {
        return None;
    }
    let naming = NAMING.get_or_init(|| {
        Regex::new(r"(?i)\bis it (?:an? |the )?([a-z][a-z ]{1,24})\?\s*$").expect("a fixed pattern")
    });
    let named_thing = naming.captures(&say).map(|found| found[1].trim().to_lowercase());
    if let Some(thing) = named_thing {
        if step == Move::Ask && scene.things.contains(&thing.as_str()) {
            step = Move::Guess;
            guess = thing;
        }
    }
    if step == Move::Guess && guess.is_empty() {
        return None;
    }
    if last && step != Move::Guess {
        return None;
    }
    // Her guess is always said, so the learner knows what the Yes and No answer.
    if step == Move::Guess && !say.to_lowercase().contains(&guess.to_lowercase()) {
        say = format!("Is it {}?", named(&guess).lower);
    }
    let guess = if step == Move::Guess { guess } else { String::new() };
    Some(Asked { step, say, guess })
}

/// What the model is told to judge `word`, the thing the learner wrote, with:
/// whether it fits the talk's scene, read as they meant it.
pub fn fit_prompt(scene: &Scene) -> String {
    [
        format!(
            "{FIT_OPENING}: a learner of English was asked to think of {}, and wrote it down.",
            scene.about
        ),
        "They may have misspelt it, or written it in Hindi or Hinglish (\"kela\" is banana); read it as they meant it.".into(),
        format!("Decide: {}", scene.fits),
        "Answer with JSON only: {\"english\": \"the thing in simple English, a word or two\", \"fits\": true or false}".into(),
    ]
    .join("\n")
}

/// The messages for judging the written thing `word`.
pub fn fit_messages(talk: &GuessTalk, word: &str) -> Vec<Value> {
    vec![
        json!({"role": "system", "content": fit_prompt(scene_of(&talk.scene))}),
        json!({"role": "user", "content": format!("They wrote: {word}")}),
    ]
}

/// The model's judgement of a written thing; `None` when it is no use.
pub fn read_fit(value: &Value) -> Option<Fit> {
    if !value.is_object() {
        return None;
    }
    let fits = value.get("fits")?.as_bool()?;
    let english = string_field(value, "english").map(bare).unwrap_or_default();
    Some(Fit { english, fits })
}

/// What Ella is told to answer the learner's question in their game with:
/// she knows her thing, `thing`, and never says it.
pub fn answer_prompt(scene: &Scene, thing: &str, level: &str) -> String {
    [
        format!("{ANSWER_OPENING} {}", learner_level(level)),
        format!(
            "You are thinking of {}: \"{thing}\". The learner asks yes-or-no questions to find it.",
            scene.about_mine
        ),
        "Rules:".into(),
        "- Answer their question truthfully and simply in one warm line of at most 14 words. Start with \"Yes\" or \"No\" when you can.".into(),
        format!("- NEVER say \"{thing}\" or any part of it, unless they guessed it."),
        "- If they guessed it (a plural, a close mishearing or another name for it counts), set found to true.".into(),
        "- If they did not ask a question, set question to false and help them ask one, with an example like \"Is it big?\".".into(),
        SAFETY_RULES.into(),
        "Answer with JSON only: {\"concern\": false, \"found\": true or false, \"question\": true or false, \"say\": \"your line\"}".into(),
        CONCERN_FIELD.into(),
    ]
    .join("\n")
}

/// Ella's thing in the learner's game: her own, or the scene's first should none be kept.
pub fn thing_of(talk: &GuessTalk) -> String {
    talk.thing.clone().unwrap_or_else(|| scene_of(&talk.scene).things[0].into())
}

/// The messages for Ella's answer to the learner's question `said`.
pub fn answer_messages(talk: &GuessTalk, level: &str, said: &str) -> Vec<Value> {
    let scene = scene_of(&talk.scene);
    vec![
        json!({"role": "system", "content": answer_prompt(scene, &thing_of(talk), level)}),
        json!({
            "role": "user",
            "content": format!("The game so far:\n{}\nThey said: {said}", so_far(talk)),
        }),
    ]
}

/// Ella's answer out of the model's JSON; `None` when it is no use, as one
/// that lets her thing slip out before it is found.
pub fn read_answered(value: &Value, thing: &str) -> Option<Answered> {
    if !value.is_object() {
        return None;
    }
    let say = string_field(value, "say").map(str::trim).unwrap_or_default().to_owned();
    let found = value.get("found")?.as_bool()?;
    if say.is_empty() {
        return None;
    }
    if !found && names(&say, thing) {
        return None;
    }
    Some(Answered { found, question: value.get("question") != Some(&Value::Bool(false)), say })
}

fn string_field<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guess::{move_on, plan_guess, Game, Phase};

    fn asking() -> GuessTalk {
        move_on(&plan_guess("bag", true, 0), "A1").unwrap().0
    }

    #[test]
    fn her_asking_and_answering_prompts_listen_for_a_concern() {
        let talk = asking();
        for prompt in [ask_prompt(scene_of("bag"), &talk, "A1", false), answer_prompt(scene_of("bag"), "hat", "A1")] {
            assert!(prompt.contains(SAFETY_RULES), "{prompt}");
            assert!(prompt.contains("{\"concern\": false, "), "{prompt}");
            assert!(prompt.ends_with(CONCERN_FIELD), "{prompt}");
        }
        assert!(!fit_prompt(scene_of("bag")).contains("concern"), "a written thing is not a learner's words to her");
        assert!(heard_concern(&json!({"concern": true, "move": "ask", "say": "Is it soft?"})));
        assert!(!heard_concern(&json!({"concern": false, "found": false})));
        assert!(!heard_concern(&json!({"concern": "true"})));
    }

    #[test]
    fn ellas_asking_prompt_names_the_scene_her_questions_and_on_the_last_a_guess() {
        let talk = asking();
        let prompt = ask_prompt(scene_of("bag"), &talk, "A1", false);
        assert!(prompt.starts_with(ASK_OPENING));
        assert!(prompt.contains("(A1)."));
        assert!(prompt.contains("one thing they would pack in their bag for a short boat trip"));
        assert!(prompt.contains("You have asked 1 of 12 questions"));
        assert!(prompt.contains("ask your question again, more simply"));
        assert!(ask_prompt(scene_of("bag"), &talk, "A1", true).contains("LAST question: you MUST guess now"));
        let messages = ask_messages(&talk, "A1", "No", false);
        let message = messages[1]["content"].as_str().unwrap();
        assert_eq!(message, "The game so far:\n(nothing yet)\nYou just asked: Okay! Is it something you can eat?\nThey said: No");
    }

    #[test]
    fn a_question_naming_one_of_the_scenes_things_is_a_guess_and_a_guess_is_always_said() {
        let bag = scene_of("bag");
        let asked = read_asked(&json!({"move": "ask", "say": "Hmm! Is it a towel?", "guess": ""}), false, bag).unwrap();
        assert_eq!((asked.step, asked.guess.as_str()), (Move::Guess, "towel"));
        // A kind or a feature stays a question.
        let kind = read_asked(&json!({"move": "ask", "say": "Is it a fruit?", "guess": ""}), false, bag).unwrap();
        assert_eq!((kind.step, kind.guess.as_str()), (Move::Ask, ""));
        // A guess whose line does not say it is said for her.
        let unsaid = read_asked(&json!({"move": "guess", "say": "I think I know!", "guess": "an umbrella"}), false, bag).unwrap();
        assert_eq!((unsaid.say.as_str(), unsaid.guess.as_str()), ("Is it an umbrella?", "umbrella"));
        // Her last question must be a guess; a guess must name a thing.
        assert!(read_asked(&json!({"move": "ask", "say": "Is it soft?", "guess": ""}), true, bag).is_none());
        assert!(read_asked(&json!({"move": "guess", "say": "Is it?", "guess": ""}), false, bag).is_none());
        assert!(read_asked(&json!({"move": "dance", "say": "Hi", "guess": ""}), false, bag).is_none());
        assert!(read_asked(&json!("Is it a hat?"), false, bag).is_none());
    }

    #[test]
    fn the_fit_judge_reads_hindi_as_meant_and_wants_a_verdict() {
        let talk = plan_guess("bag", true, 0);
        let messages = fit_messages(&talk, "kela");
        let system = messages[0]["content"].as_str().unwrap();
        assert!(system.starts_with(FIT_OPENING));
        assert!(system.contains("Decide: Would it fit in a small bag for a boat trip?"));
        assert_eq!(messages[1]["content"], "They wrote: kela");
        assert_eq!(read_fit(&json!({"english": "a banana", "fits": true})), Some(Fit { english: "banana".into(), fits: true }));
        assert_eq!(read_fit(&json!({"english": "car", "fits": "no"})), None);
    }

    #[test]
    fn ellas_answers_never_give_her_thing_away() {
        let mut talk = plan_guess("fruit", false, 0);
        talk.game = Game::You;
        talk.phase = Phase::Ask;
        talk.thing = Some("mango".into());
        let system = answer_messages(&talk, "B1", "Is it red?")[0]["content"].as_str().unwrap().to_owned();
        assert!(system.starts_with(ANSWER_OPENING));
        assert!(system.contains("You are thinking of a fruit: \"mango\"."));
        assert!(system.contains("NEVER say \"mango\""));
        assert!(read_answered(&json!({"found": false, "question": true, "say": "No, mangoes are yellow."}), "mango").is_none());
        assert_eq!(
            read_answered(&json!({"found": false, "say": "No, it isn't red."}), "mango"),
            Some(Answered { found: false, question: true, say: "No, it isn't red.".into() })
        );
        let found = read_answered(&json!({"found": true, "question": true, "say": "Yes, a mango!"}), "mango").unwrap();
        assert!(found.found);
        let chat = read_answered(&json!({"found": false, "question": false, "say": "Ask me, like Is it big?"}), "mango").unwrap();
        assert!(!chat.question);
    }
}
