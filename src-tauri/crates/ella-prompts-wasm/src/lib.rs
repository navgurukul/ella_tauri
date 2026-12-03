//! `ella-prompts` for the prompt playground (`supabase/functions/ella-playground`),
//! compiled to WebAssembly by `scripts/build-prompts-wasm.sh`.
//!
//! Every call takes JSON text and gives JSON text back, in the playground's
//! words (camelCase), so the function never depends on how the Rust types are
//! laid out. A call that cannot be read throws.

use ella_prompts::{curriculum, lesson_prompt, talk, topics};
use serde::Serialize;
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
