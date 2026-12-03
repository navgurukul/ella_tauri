//! `ella-prompts` for the prompt playground (`supabase/functions/ella-playground`),
//! compiled to WebAssembly by `scripts/build-prompts-wasm.sh`.
//!
//! Every call takes JSON text and gives JSON text back, in the playground's
//! words (camelCase), so the function never depends on how the Rust types are
//! laid out. A call that cannot be read throws.

use ella_prompts::{
    curriculum,
    domain::{focus_for, Message, Pitch, Speaker},
    lesson_prompt,
    questions::{answered_questions, repeated_question, without_repeated_questions},
    reply::take_signal,
    talk, topics,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::json;
use wasm_bindgen::prelude::*;

/// What a playground talk can be set up with: the curriculum's levels, steps
/// and skills, every topic, and how long talks and lessons run.
#[wasm_bindgen]
pub fn catalog() -> String {
    let levels: Vec<_> = curriculum::levels()
        .iter()
        .map(|level| {
            json!({
                "code": level.code,
                "name": level.name,
                "goal": level.goal,
                "steps": level.steps.iter().map(|step| json!({
                    "number": step.number,
                    "title": step.title,
                    "focus": step.focus,
                    "skills": step.skills.iter().map(|skill| json!({
                        "key": curriculum::skill_key(&level.code, &skill.id),
                        "label": skill.label,
                        "text": skill.text,
                    })).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let topics: Vec<_> = topics::all()
        .iter()
        .map(|topic| {
            json!({
                "id": topic.id,
                "label": topic.label,
                "kind": topic.kind,
                "levels": topic.levels,
                "minAge": topic.min_age,
            })
        })
        .collect();
    to_json(&json!({
        "levels": levels,
        "topics": topics,
        "talkTurns": talk::FREE_TOPIC_TURNS,
        "lessonEndingAt": lesson_prompt::LESSON_ENDING_AT,
        "lessonGoodbyeBy": lesson_prompt::LESSON_GOODBYE_BY,
    }))
}

/// One line of a talk as the playground keeps it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Line {
    /// `ella` or `learner`.
    speaker: String,
    content: String,
    /// The line's id, which a lesson's marks are kept by.
    id: Option<String>,
}

/// Who a playground talk is with, and what it is on.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TalkSetup {
    learner_name: String,
    topic_id: String,
    /// The CEFR code the talk is pitched at.
    level: String,
    /// The progress key of the skill the talk aims at, if it aims at one.
    skill: Option<String>,
}

/// A free talk's turn: the talk so far, from Ella's opening, and the
/// learner's latest answer.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TalkTurn {
    #[serde(flatten)]
    setup: TalkSetup,
    lines: Vec<Line>,
    learner_text: String,
}

/// That turn and what the model wrote for it; `rewrite` is its second try,
/// when the first asked an answered question again.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TalkReply {
    #[serde(flatten)]
    turn: TalkTurn,
    reply: String,
    rewrite: Option<String>,
}

/// A talk's first line, as the app opens it.
#[wasm_bindgen(js_name = talkOpening)]
pub fn talk_opening(setup: &str) -> Result<String, JsError> {
    let setup: TalkSetup = read(setup)?;
    Ok(to_json(&json!({ "line": talk::opening_for(&setup.topic_id, &setup.learner_name) })))
}

/// What the cloud's model is asked for this turn's reply, and the notes the
/// app adds on it.
#[wasm_bindgen(js_name = talkTurn)]
pub fn talk_turn(turn: &str) -> Result<String, JsError> {
    let turn: TalkTurn = read(turn)?;
    let asked = Asked::of(&turn)?;
    let number = asked.turn().turn;
    Ok(to_json(&json!({
        "messages": talk::cloud_messages(&asked.turn()),
        "turn": number,
        "closing": talk::free_closing_note(number),
        "aim": asked.pitch.focus.as_ref().filter(|_| talk::aims_at_skill(number)).map(talk::aim_note),
    })))
}

/// What becomes of the model's reply, as the app has it: the line Ella says
/// (`text`), or, when it asks again a question the learner has answered,
/// the question (`repeated`) and what the model is asked instead (`rewrite`).
#[wasm_bindgen(js_name = talkReply)]
pub fn talk_reply(reply: &str) -> Result<String, JsError> {
    let reply: TalkReply = read(reply)?;
    let asked = Asked::of(&reply.turn)?;
    let answered = answered_questions(&asked.messages, Some(&reply.turn.learner_text));
    let (first, _) = take_signal(&reply.reply);
    if let Some(already) = repeated_question(&first, &answered) {
        match &reply.rewrite {
            None => {
                return Ok(to_json(&json!({
                    "repeated": already,
                    "rewrite": talk::rewrite_messages(&asked.turn(), &already),
                })))
            }
            Some(second) => {
                let (second, _) = take_signal(second);
                let second = without_repeated_questions(&second, &answered).unwrap_or(second);
                if !second.is_empty() {
                    return Ok(to_json(&json!({ "text": second, "rewritten": true })));
                }
            }
        }
    }
    let text = without_repeated_questions(&first, &answered)
        .filter(|kept| !kept.is_empty())
        .unwrap_or(first);
    Ok(to_json(&json!({ "text": text, "rewritten": false })))
}

/// A free talk's turn as the app's types hold it.
struct Asked {
    learner_name: String,
    topic_id: String,
    topic_label: String,
    pitch: Pitch,
    messages: Vec<Message>,
    learner_text: String,
}

impl Asked {
    fn of(turn: &TalkTurn) -> Result<Self, JsError> {
        let setup = &turn.setup;
        let topic = topics::find(&setup.topic_id)
            .ok_or_else(|| JsError::new(&format!("no topic {}", setup.topic_id)))?;
        let focus = match &setup.skill {
            Some(key) => Some(focus_for(key).ok_or_else(|| JsError::new(&format!("no skill {key}")))?),
            None => None,
        };
        Ok(Self {
            learner_name: setup.learner_name.clone(),
            topic_id: topic.id.clone(),
            topic_label: topic.label.clone(),
            pitch: Pitch { level: setup.level.clone(), focus },
            messages: messages(&turn.lines)?,
            learner_text: turn.learner_text.clone(),
        })
    }

    fn turn(&self) -> talk::Turn<'_> {
        talk::Turn {
            learner_name: &self.learner_name,
            topic_id: &self.topic_id,
            topic_label: &self.topic_label,
            pitch: &self.pitch,
            messages: &self.messages,
            learner_text: &self.learner_text,
            turn: answers(&self.messages) + 1,
        }
    }
}

/// The playground's lines as the app keeps a talk's messages: each turn
/// numbered by the learner's answers so far, Ella's opening turn 0.
fn messages(lines: &[Line]) -> Result<Vec<Message>, JsError> {
    let mut turn = 0;
    lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let speaker = match line.speaker.as_str() {
                "ella" => Speaker::Ella,
                "learner" => {
                    turn += 1;
                    Speaker::Learner
                }
                other => return Err(JsError::new(&format!("no speaker {other}"))),
            };
            Ok(Message {
                id: line.id.clone().unwrap_or_else(|| format!("line-{index}")),
                speaker,
                content: line.content.clone(),
                turn,
                created_at: String::new(),
            })
        })
        .collect()
}

fn answers(messages: &[Message]) -> u32 {
    messages.iter().filter(|message| message.speaker == Speaker::Learner).count() as u32
}

fn read<T: DeserializeOwned>(text: &str) -> Result<T, JsError> {
    serde_json::from_str(text).map_err(|error| JsError::new(&format!("could not read the request: {error}")))
}

fn to_json(value: &impl Serialize) -> String {
    serde_json::to_string(value).expect("plain JSON values")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn the_catalog_has_every_level_and_topic() {
        let catalog: Value = serde_json::from_str(&catalog()).unwrap();
        assert_eq!(catalog["levels"].as_array().unwrap().len(), curriculum::levels().len());
        assert_eq!(catalog["topics"].as_array().unwrap().len(), topics::all().len());
        let first = &catalog["levels"][0]["steps"][0]["skills"][0];
        assert!(first["key"].as_str().unwrap().contains(':'), "{first}");
        assert_eq!(catalog["talkTurns"], talk::FREE_TOPIC_TURNS);
    }
}
