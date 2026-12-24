//! Ella's introduction in onboarding (Ella Mobile #747, `onboarding_intro.dart`
//! and `onboarding_answers.ts`): after the PIN and before the mic check, Ella
//! says who she is, four cards say what she does and how to use her, and
//! three questions ask about the learner. None tests their English, and none
//! repeats what the placement chat asks. With the island map on only.
//!
//! The answers are kept with the learner, for features to use later: the time
//! and the minutes, for reminders that fit them. Each is one of its choices,
//! or none, when it was skipped. Nothing here leaves the laptop.

use serde::{Deserialize, Serialize};

use crate::error::{EllaError, EllaResult};

/// The pages, in order: her hello, the four cards, the three questions.
pub const PAGES: usize = 8;

/// The cards' titles and lines, pages 1 to 4 (`introCards`).
const CARDS: [(&str, &str); 4] = [
    ("I'm your English friend.", "We talk, just you and me. No class, no marks."),
    ("Tap the mic and speak.", "Say it your way. Mistakes are okay."),
    (
        "Stuck somewhere? I'm here to help.",
        "You can type instead, or tap my line to see it in Hindi.",
    ),
    ("A few minutes a day.", "Talk with me every day to keep your streak going."),
];

/// A question about the learner: its field, as Mobile's server names it, the
/// question Ella asks, and its choices' values.
pub struct Question {
    pub field: &'static str,
    pub question: &'static str,
    pub choices: &'static [&'static str],
}

/// The questions, pages 5 to 7 (`introQuestions`, `ONBOARDING_CHOICES`).
pub const QUESTIONS: [Question; 3] = [
    Question {
        field: "mother_tongue",
        question: "What is your mother tongue?",
        choices: &[
            "hindi",
            "marathi",
            "bengali",
            "gujarati",
            "punjabi",
            "tamil",
            "telugu",
            "kannada",
            "malayalam",
            "odia",
            "other",
        ],
    },
    Question {
        field: "practice_time",
        question: "When do you want to practise English?",
        choices: &["morning", "afternoon", "evening", "night"],
    },
    Question {
        field: "daily_minutes",
        question: "How many minutes a day do you want to talk?",
        choices: &["5", "10", "15", "20"],
    },
];

/// What Ella says as she rises into view (`introHello`, `introHelloLine`).
pub fn hello(name: &str) -> String {
    let first = name.trim();
    let hi = if first.is_empty() { "Hi! I'm Ella.".to_string() } else { format!("Hi {first}! I'm Ella.") };
    format!("{hi} I'll help you speak English.")
}

/// What Ella says aloud on `page` (`introLine`): her hello, a card's title
/// and line, or a question. Chosen by its place, never by text the window
/// sends.
pub fn line(page: usize, name: &str) -> EllaResult<String> {
    match page {
        0 => Ok(hello(name)),
        1..=4 => {
            let (title, line) = CARDS[page - 1];
            Ok(format!("{title} {line}"))
        }
        5..=7 => Ok(QUESTIONS[page - 5].question.to_string()),
        _ => Err(EllaError::NotFound("Ella's introduction has no such page.".into())),
    }
}

/// What the learner answered, each one of its choices, or none.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct OnboardingAnswers {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mother_tongue: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub practice_time: Option<String>,
    /// Minutes a day they want to talk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daily_minutes: Option<u32>,
}

/// An answer to keep: the column it goes in and its value, `None` for a
/// question skipped. Refused unless it is one of the question's choices.
pub fn answer(field: &str, value: Option<&str>) -> EllaResult<(&'static str, Option<String>)> {
    let question = QUESTIONS
        .iter()
        .find(|question| question.field == field)
        .ok_or_else(|| EllaError::Validation("Ella does not ask that.".into()))?;
    match value {
        None => Ok((question.field, None)),
        Some(value) if question.choices.contains(&value) => Ok((question.field, Some(value.to_string()))),
        Some(_) => Err(EllaError::Validation("That is not one of the choices.".into())),
    }
}

#[cfg(test)]
mod tests;
