//! Quick practice: the step before each of Ella's lessons, Ella Mobile's
//! `lesson_steps.ts` (#490), rule for rule. Something short that gets the
//! learner ready for what the lesson teaches: on Mobile a talk in one of
//! Ella's own modes when one suits the skill (telling a story → Story time),
//! or a written step: five questions, each answered by picking one of three.
//!
//! - A stop on the island path is still two talks and then Ella's lesson
//!   (`crate::islands`). Once she has the lesson ready, its step comes first,
//!   and the lesson opens only once the step is done.
//! - A lesson's step is its skill's, and only a step done to its end is
//!   done: a written step once every question has its answer. All of it is
//!   counted since the last lesson taken, so each lesson has its own.
//! - A lesson once begun has no step: one left part way never sends the
//!   learner back to it.
//! - A step is never scored, and the lesson is told nothing of it.
//!
//! The steps are Mobile's word for word, in `shared/lesson_steps.json`. Its
//! steps in a mode name Mobile's One-minute talk, Story time and Picture
//! talk, which Desktop does not have yet: such a step is never
//! [`counted`], so its lesson comes with no step, as Mobile's does for a
//! mode it cannot tell has run its course. Two of Mobile's steps are left
//! out, being on skills Desktop's curriculum has not taken up (the file's
//! `_left_out`).

use std::{collections::HashSet, sync::OnceLock};

use serde::{Deserialize, Serialize};

/// One written question: a sentence to finish, or one to say the meaning of.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StepQuestion {
    /// What the card shows. A blank to fill is written [`BLANK`].
    pub text: String,
    /// The three answers. The first is the right one: they are shown in
    /// another order ([`shown_order`]).
    pub options: [String; 3],
    /// Why the right one is right, in one short line. It follows "Yes!" and
    /// "Not yet." alike.
    pub why: String,
}

/// A written step: its name, as the learner is shown it, what Ella asks
/// them to do with each question, and its questions.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WrittenStep {
    pub title: String,
    /// Said over each question: "Tap what fits in the blank."
    pub ask: String,
    pub questions: Vec<StepQuestion>,
}

/// The step before a lesson: written, or a talk in one of Mobile's modes,
/// by the mode's id.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum LessonStep {
    Written(WrittenStep),
    Mode { mode: String },
}

/// How many questions a written step asks.
pub const QUESTIONS_PER_STEP: usize = 5;

/// The blank in a question's text.
pub const BLANK: &str = "___";

#[derive(Debug, Deserialize)]
struct Steps {
    steps: std::collections::BTreeMap<String, LessonStep>,
}

/// Each skill's step, by its progress key (`curriculum::skill_key`). A skill
/// without one is not here.
pub fn lesson_steps() -> &'static std::collections::BTreeMap<String, LessonStep> {
    static STEPS: OnceLock<Steps> = OnceLock::new();
    &STEPS
        .get_or_init(|| {
            serde_json::from_str(include_str!("../../shared/lesson_steps.json"))
                .expect("shared/lesson_steps.json is checked in, and a test reads it")
        })
        .steps
}

/// The step before a lesson on the skill `key` names; `None` for a skill
/// without one.
pub fn step_for(key: &str) -> Option<&'static LessonStep> {
    lesson_steps().get(key)
}

/// Whether `step` can be done at all: a written one can. One in a mode
/// cannot until Desktop has the mode and can tell a talk of it ran its
/// course, or it would keep the lesson waiting for ever.
pub fn counted(step: &LessonStep) -> bool {
    matches!(step, LessonStep::Written(_))
}

/// Where the learner is with the steps since the last lesson they took.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StepState {
    /// A lesson has been begun since: it has no step any more.
    pub begun: bool,
    /// The skills whose written step was done since.
    pub written: HashSet<String>,
}

/// Whether the step for the skill `key` names is still to do, by `state`:
/// not once a lesson is begun, nor once done since the last lesson taken,
/// and never for a step that is not [`counted`].
pub fn still_to_do(key: &str, step: &LessonStep, state: &StepState) -> bool {
    counted(step) && !state.begun && !state.written.contains(key)
}

/// Where the right answer is shown for each of a step's questions, from 0:
/// a step takes one row. Each row uses every place and none more than
/// twice, with no beat to it.
const PLACES: [[usize; 5]; 6] = [
    [1, 0, 2, 2, 0],
    [2, 1, 0, 1, 2],
    [0, 2, 1, 0, 1],
    [1, 2, 0, 1, 0],
    [2, 0, 1, 2, 1],
    [0, 1, 2, 0, 2],
];

/// The order the answers of a step's question are shown in, as places in
/// [`StepQuestion::options`]: `index` is the question's place in the step
/// for the skill `key` names, from 0. It is the same every time, so the
/// answer a learner picked can be read back from its place
/// ([`read_answers`]). And within a step the right answer moves about
/// ([`PLACES`]), so tapping one place all the way through is never right
/// every time.
pub fn shown_order(key: &str, index: usize) -> [usize; 3] {
    let mut seed: u64 = 7;
    for char in key.chars() {
        seed = (seed * 31 + u64::from(char)) % 1_000_003;
    }
    let places = PLACES[(seed % PLACES.len() as u64) as usize];
    // A step longer than a row of places goes round it again, one place on.
    let right = (places[index % places.len()] + index / places.len()) % 3;
    // The two wrong answers take the places left, either way round.
    let mut order = if (seed + index as u64).is_multiple_of(2) { vec![1, 2] } else { vec![2, 1] };
    order.insert(right, 0);
    [order[0], order[1], order[2]]
}

/// A written question as the window is sent it: its answers as shown, and
/// which one is right.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionView {
    pub text: String,
    pub options: Vec<String>,
    /// The right answer's place in `options`, from 0.
    pub answer: usize,
    pub why: String,
}

/// A step as the window is sent it, with the skill of the lesson it is
/// before. Only a written step is ever sent: Desktop has none of the modes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum StepView {
    Written { title: String, skill: String, ask: String, questions: Vec<QuestionView> },
}

/// The step for the skill `key` names as the window is sent it. A written
/// step comes whole, with its answers and why each is right, so the window
/// marks an answer at once: nothing rides on the answers. `None` for a step
/// in a mode, which Desktop cannot open.
pub fn step_view(key: &str, step: &LessonStep) -> Option<StepView> {
    let LessonStep::Written(written) = step else {
        return None;
    };
    Some(StepView::Written {
        title: written.title.clone(),
        skill: key.to_owned(),
        ask: written.ask.clone(),
        questions: written
            .questions
            .iter()
            .enumerate()
            .map(|(index, question)| {
                let order = shown_order(key, index);
                QuestionView {
                    text: question.text.clone(),
                    options: order.iter().map(|&from| question.options[from].clone()).collect(),
                    answer: order.iter().position(|&from| from == 0).unwrap_or(0),
                    why: question.why.clone(),
                }
            })
            .collect(),
    })
}

/// What Ella reads out once a question is answered right, as Ella Mobile's
/// `StepQuestion.spoken` has it: the sentence with the right answer in its
/// blank. With no blank, the answer itself where the question asks
/// something ("What does this sentence mean?"), else the sentence.
pub fn spoken(question: &StepQuestion) -> String {
    let right = &question.options[0];
    if question.text.contains(BLANK) {
        question.text.replacen(BLANK, right, 1)
    } else if question.text.trim_end().ends_with('?') {
        right.clone()
    } else {
        question.text.clone()
    }
}

/// What keeping a step's answers came to: `done` once every question has
/// its answer, and the lesson is then the learner's to start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptStep {
    pub done: bool,
}

/// What a learner picked for one question of a written step, as it is kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptAnswer {
    pub picked: String,
    pub right: bool,
}

/// The answers the window sent to the written step for the skill `key`
/// names, read: `picks` has one character for each question, the place of
/// the answer picked as it was shown ([`shown_order`]), from 0, or `-` for a
/// question not answered, which leaves it `None`. `None` for anything else,
/// and for a skill whose step is not a written one.
pub fn read_answers(key: &str, picks: &str) -> Option<Vec<Option<KeptAnswer>>> {
    let Some(LessonStep::Written(step)) = step_for(key) else {
        return None;
    };
    let chars: Vec<char> = picks.chars().collect();
    if chars.len() != step.questions.len() || !chars.iter().all(|c| matches!(c, '0' | '1' | '2' | '-')) {
        return None;
    }
    Some(
        step.questions
            .iter()
            .zip(chars)
            .enumerate()
            .map(|(index, (question, pick))| {
                let place = pick.to_digit(10)? as usize;
                let from = shown_order(key, index)[place];
                Some(KeptAnswer { picked: question.options[from].clone(), right: from == 0 })
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests;
