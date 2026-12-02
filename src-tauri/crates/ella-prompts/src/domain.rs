//! What a talk is made of, as the prompts read it: who said what, and the
//! level and skill a talk is pitched at.

use serde::{Deserialize, Serialize};

use crate::curriculum;

/// A topic as the window shows it, from `shared/topics.json` (`crate::topics`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Topic {
    pub id: String,
    pub label: String,
    /// `role_play`, `vocab`, `grammar`, `real_life`, `culture`, `debate` or
    /// `fluency`.
    pub kind: String,
    pub minutes: u8,
    /// The card's mono line: "ROLE-PLAY · ~5 MIN", or a cadence of its own.
    pub meta: String,
    /// The "Today's talk" card's line about it.
    pub blurb: String,
    /// What Ella says first, after greeting the learner; the tall card quotes it.
    pub opener: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Speaker {
    Learner,
    Ella,
}

impl Speaker {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Learner => "learner",
            Self::Ella => "ella",
        }
    }

    pub fn from_db(value: &str) -> Self {
        match value {
            "learner" => Self::Learner,
            _ => Self::Ella,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Message {
    pub id: String,
    pub speaker: Speaker,
    pub content: String,
    pub turn: u32,
    pub created_at: String,
}

/// What a talk's instructions say about the learner: the level to pitch Ella's
/// words at, and the one skill the talk quietly aims at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pitch {
    /// The CEFR code. It goes to the model, never to the window.
    pub level: String,
    pub focus: Option<Focus>,
}

impl Pitch {
    pub fn at(level: &str) -> Self {
        Self {
            level: level.into(),
            focus: None,
        }
    }
}

/// The skill a talk aims at, and the step it comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Focus {
    pub step_title: String,
    pub step_focus: String,
    /// "I can …", as the curriculum words it.
    pub skill: String,
    /// The skill's name, as the recap and Home give it: "Present perfect".
    pub label: String,
}

/// A skill a finished talk is judged against: its progress key and what it
/// says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scorable {
    pub key: String,
    pub text: String,
}

/// A phrase the learner said, word for word, and the same phrase said right.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Fix {
    pub said: String,
    pub better: String,
}

/// How a ledger chore ended, for the recap's role-play band.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChoreRecap {
    pub chore_id: String,
    pub character_id: String,
    pub unit: String,
    pub direction: Direction,
    pub target: i32,
    /// Where the figure stood when the talk ended.
    pub figure: i32,
    pub agreed: bool,
    /// The goal met: agreed, at or past the target.
    pub met: bool,
    /// Finished talks that met this chore's goal, this one included.
    pub times_met: u32,
    /// The character's last line, for the speech bubble.
    pub last_line: Option<String>,
}

/// Which way the learner is pushing the number. `Down` is a price to be talked
/// lower; `Up` is a refund, an extension, a larger portion.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Down,
    Up,
}

/// One skill a talk counted, for the summary: its short label and how many
/// talks have shown it so far.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkillGrowth {
    pub label: String,
    pub count: u32,
}

/// How far a skill has come, short of the numbers.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SkillStanding {
    /// Passed, as its step asks, or in a step behind the learner.
    Done,
    /// Shown in a talk, not yet enough to pass.
    Shown,
    /// A talk the learner spoke in aimed at it, and it has not shown yet.
    Practising,
    /// Neither.
    NotStarted,
}

/// How sure the judge would be of the learner's level, if asked now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confidence {
    Low,
    Medium,
    High,
}

impl Confidence {
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_lowercase().as_str() {
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            _ => None,
        }
    }
}

/// What a talk's instructions say about the skill it aims at.
pub fn focus_for(target: &str) -> Option<Focus> {
    curriculum::skill_at(target).map(|(_, step, skill)| Focus {
        step_title: step.title.clone(),
        step_focus: step.focus.clone(),
        skill: skill.text.clone(),
        label: skill.label.clone(),
    })
}

/// Whether the skill a lesson aims at is grammar, vocabulary or fluency,
/// each taught its own way.
pub fn strand_of(target: &str) -> Option<curriculum::Strand> {
    curriculum::skill_at(target).map(|(_, _, skill)| skill.strand)
}

/// What the character signed off with. Extracted from a bare token rather than
/// inferred, so no model is asked to grade anything.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TurnSignal {
    Deal,
    Walk,
}
