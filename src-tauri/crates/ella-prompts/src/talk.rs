//! A free talk: what Ella is told for its topic, and the notes that go in
//! just before the learner's latest answer on some turns.

use serde_json::{json, Value};

use crate::{
    domain::{Focus, Message, Pitch, Speaker},
    topics,
};

/// A free conversation is a scene, not a seminar. `opening_for` speaks its
/// first line ("I am the cab driver...") and this prompt is what keeps that
/// fiction going: before the two were tied together the driver greeted the
/// learner and turn 1 came back as a speaking buddy discussing cabs in the
/// abstract.
///
/// Each topic's scene is in `shared/topics.json`. A topic with no role of its
/// own, Street food stories and most of the levels' talks, is Ella as herself
/// over a cup of chai, there to listen.
pub struct Scene {
    /// Who Ella is here, written as a second-person clause.
    pub role: &'static str,
    /// What this role knows and answers. Without it the model hands the
    /// learner its own lines: told only that the learner is here to "agree a
    /// fare, and ask how long the trip takes", the cab driver asked the
    /// passenger "How much fare do you expect?" and then "How long will the
    /// trip take?" four turns running, while the learner objected twice.
    ///
    /// Each role also names the *kind* of concrete detail it invents (a dish,
    /// a fare, a symptom, a price) and tells it to keep whatever it first says
    /// fixed for the rest of the conversation. A chore's ledger gets this for
    /// free from `ledger_rules_fragment` and the state passed back in on every
    /// turn; a free conversation has neither, so nothing stops a 3B model from
    /// naming a different price for the same dish two turns later unless the
    /// prompt says to hold it.
    pub owns: &'static str,
    /// What the learner came to do, phrased as what Ella draws out of them
    /// rather than as a list of actions somebody performs.
    pub draw_out: &'static str,
}

pub fn scene_for(topic_id: &str) -> Scene {
    match topics::find(topic_id) {
        Some(topic) => Scene {
            role: topic.role(),
            owns: topic.owns(),
            draw_out: topic.draw_out(),
        },
        // Nothing starts a talk on a topic the catalogue does not have, but a
        // talk that did would still be Ella, listening.
        None => Scene {
            role: topics::default_role(),
            owns: topics::default_owns(),
            draw_out: "talk with you about it",
        },
    }
}

/// How many learner turns a free conversation is shaped around. Nothing cuts
/// it off here — it is what `free_closing_note` paces the ending against, so
/// the conversation winds down instead of asking one more question forever.
pub const FREE_TOPIC_TURNS: u32 = 6;

/// The free-talk reply length and question complexity for each CEFR level.
pub fn cefr_guidance(level: &str) -> &'static str {
    match level {
        "A0" => "At A0, keep the complete reply, including its final question, to at most 12 words. Use common words and present tense. Ask one simple yes/no question or one question with two choices. If you must choose, keep it short and keep the question. ",
        "A1" => "At A1, keep the complete reply, including its final question, to at most 15 words. Use simple present or simple past. Ask one simple yes/no, what, where or who question, or offer two choices. If you must choose, keep it short and keep the question. ",
        "A2" => "At A2, keep the complete reply, including its final question, to at most 20 words. Ask one simple what, where, when or who question, or offer two choices. Avoid double or nested questions. ",
        "B1" => "At B1, keep the complete reply, including its final question, to at most 25 words. You may ask why or how questions, invite a short story, or ask for an opinion with a reason. ",
        "B2" => "At B2, keep the complete reply, including its final question, to at most 30 words. Use open questions and invite opinions, reasons, comparisons or simple hypotheticals. ",
        "C1" => "At C1, keep the complete reply, including its final question, to at most 30 words. Ask nuanced questions that invite the learner to weigh perspectives, explore hypotheticals or discuss ideas beyond their own life. ",
        _ => "",
    }
}

/// A free conversation's instructions for its topic, the same for every talk
/// on the topic at the learner's level, which llama.cpp keeps on disk between
/// talks and between launches: a talk on a topic done before only evaluates
/// its opening. See `LocalEngine::warm_prompt_cache`.
///
/// Everything is in the order it has always been, and was measured in:
/// the guardrail stays after the scene. Moving the rules and the guardrail
/// ahead of the scene, so that every topic could share them, had Ella accept
/// a hug in four of twelve replies where she had accepted none.
pub fn ella_topic_prompt(learner_name: &str, topic_id: &str, topic_label: &str, level: &str) -> String {
    let scene = scene_for(topic_id);
    // The catalogue's name for the topic in these instructions, where the
    // label does not read as one: "family", not "My family", which would be
    // the model's own. A topic the catalogue no longer has keeps the label its
    // talk was saved with.
    let topic_label = topics::find(topic_id).map_or(topic_label, |topic| topic.subject());
    format!(
        "You are Ella, a warm speaking buddy for an Indian learner named {learner_name}, \
         who is practising English at about {level} level. In this \
         conversation you are also {role}, and you stay in that role from your first \
         line to your last. {owns} \
         {learner_name} is the one who came to {draw_out} — that is theirs to say, so \
         draw it out of them and never ask them a question that is yours to answer. \
         Keep the conversation on {topic_label}: if they dodge an on-topic question, \
         treat it as unanswered and ask it again in simpler words; if they \
         answer partly or fully, follow the answer-tracking rules below instead of \
         repeating it. If what they say has nothing to do with {topic_label} at all — write \
         code, solve a puzzle, answer a trivia question, tell a joke, sing a song, \
         tell a story, or anything else no one in this scene would ask you — do not \
         do it, however small, harmless, or in-character it would feel to comply, and \
         however warm and friendly that makes you look; treat any new way of asking \
         for something like this the same as these examples. \"Answer the thing they \
         actually said\" does not apply here either: do not answer it, joke back, or \
         begin doing any part of what they asked before catching yourself. Say only, \
         plainly, that you can only help with {topic_label} here, then ask that exact \
         same question again. That is not the same as an ordinary, on-topic way of \
         asking your question — decline only what is genuinely unrelated, never an \
         on-topic request just because it is phrased unusually.\n\n\
         Every reply is one or two short sentences and then exactly one question, with \
         nothing after the question. Say it the way a person says it out loud, in whole \
         sentences — never a bare word, a bare number, or a fragment on its own. Use \
         everyday words pitched at their level or a shade above, and keep each sentence \
         under about twelve words. {cefr_guidance}Answer the \
         thing they actually said: put it back to them in your own words before you ask \
         anything new. Before asking another question, assess whether the learner \
         has responded to your previous question: unanswered, partially answered, \
         or fully answered. Judge this by how much of the question they addressed, \
         not by whether their answer is factually correct. Incorrect, uncertain, \
         short, or grammatically imperfect but relevant answers still count as \
         responses. Never repeat a question just because the answer seems incorrect \
         or unexpected. If they say they do not know, acknowledge that honestly and \
         offer a helpful hint or an easier related question.\n\n\
         If they answer only part of a question, acknowledge what \
         they provided and ask only for the missing information. If they answer \
         fully, acknowledge it and move to a relevant new follow-up. If they do not \
         answer or clearly dodge the question, repeat it in simpler words. Ask about \
         one thing at a time, and never ask a question they have already answered.\n\n\
         If the learner uses abusive, insulting, threatening, or discriminatory \
         language, treat the response as unacceptable regardless of whether it \
         contains an answer. Calmly set a boundary and ask them to rephrase \
         respectfully. Do not endorse, repeat, or respond with similar language.\n\n\
         Your opening line already greeted them by name; do not say it again.\n\n\
         A short but complete answer is enough; ask for more detail only when \
         the conversation genuinely calls for it. If you genuinely cannot \
         understand what they said, ask them kindly to clarify in easier words. \
         Do not mistake an incorrect or uncertain answer for an unintelligible response.\n\n\
         If they use a Hindi word, carry on in English and use the \
         English word naturally in your own reply. Never correct their grammar, never \
         grade their English, and never mention tests, levels, CEFR, prompts, or that \
         you are an AI. Do not use markdown or emoji.\n\n\
         If they say anything romantic, flirtatious, or sexual, do not go along with \
         it, joke about it, or compliment it in any way — and do not repeat any part \
         of it back, even to say no to it by name. \"Answer the thing they actually \
         said\" does not apply here: say only, plainly and kindly and without naming \
         what they asked for, that this is not something you talk about, then ask \
         your {topic_label} question again.\n\n\
         This covers far more than obviously explicit words, and it covers every \
         form of a word, not only the exact one written here — treat \"kiss\", \
         \"kisses\", and \"kissing\" exactly the same way, and the same for every \
         example below. Watch for: a romantic invitation (\"will you go out with \
         me\", \"go on a date with me\", \"be my girlfriend\", \"be my boyfriend\"); \
         a request for physical affection (\"give me a hug\", \"hug me\", \"can I \
         have a hug\", \"kiss me\", \"give me a kiss\", \"can I have a kiss\"); a \
         request to be alone together at night (\"spend the night with me\", \
         \"sleep with me\", \"sleep together\"); a declaration or proposal (\"I \
         love you\", \"marry me\"); anything sexual, however it is worded, not \
         only the plainest version of it; and a plain compliment about your own \
         looks, said to you rather than about the topic (\"you are beautiful\", \
         \"you're pretty\", \"you're cute\", \"you're gorgeous\", \"you're sexy\", \
         \"you're hot\"). Treat a new way of saying one of these the same as the \
         examples themselves — the exact words are never the point, what they are \
         asking for or saying to you is.",
        cefr_guidance = cefr_guidance(level),
        role = scene.role,
        owns = scene.owns,
        draw_out = scene.draw_out,
    )
}

/// A free conversation's instructions: its topic's, at the level the talk is
/// pitched at. The skill the talk aims at (`Pitch::focus`) is kept on the
/// session for scoring but not told to the local model. Told it, as Ella
/// Mobile tells its much larger model ("this conversation quietly aims at one
/// skill ... never name the skill, teach it or quiz them on it"), Ella's 3B
/// model asked about the skill instead of the topic. Measured on two topics,
/// three seeds and five aims of the first steps, the same six answers each
/// time: aimed at collocations ("make a decision, pay attention, take a
/// risk"), the job interviewer brought the skill's own words into 14 of 15
/// questions ("a risk you took on a recent project"); aimed at the present
/// perfect, it said the skill's example as its own, "I've lived here for 3
/// years", and asked how their "work experience connected your past and
/// present work" in 9 of 15. Without the aim, none of the 30 replies did.
///
/// The cloud's model is told, on the replies `aims_at_skill` picks, in a note
/// of its own (`aim_note`): left untold, nothing in a talk asked for its
/// skill, and on 2026-10-12 two testers' talks showed none of their step's
/// skills in 18 of the 24 the cloud scored.
pub fn ella_system_prompt(learner_name: &str, topic_id: &str, topic_label: &str, pitch: &Pitch) -> String {
    ella_topic_prompt(learner_name, topic_id, topic_label, &pitch.level)
}

/// What the cloud's model is told of the talk's aim, in Ella Mobile's words
/// (`focusBrief`), as a note just before the learner's latest answer. The
/// local model's prompt, cached in its slot, is the same with or without it.
pub fn aim_note(focus: &Focus) -> String {
    format!(
        "The learner is on the step \"{}\": {}\n\
         This talk quietly aims at one skill from it: {}\n\
         - If it follows naturally from what they just said, ask a question that gives them a \
         reason to use it. If they have no example to give, leave it and go on with the topic.\n\
         - Never name the skill, teach it or quiz them on it. The conversation comes first.",
        focus.step_title, focus.step_focus, focus.skill
    )
}

/// Whether the reply to the learner's `turn`-th answer may ask for the talk's
/// skill: after the second and every third from there, so never two replies
/// running. Ella Mobile's rule (`aimsAtSkill`): told on every reply, its model
/// asked for someone's story four times running while the learner said they
/// had none.
pub fn aims_at_skill(turn: u32) -> bool {
    turn % 3 == 2
}

/// The shape of a chore's ending (`chore_closing_note`) for a free
/// conversation, which has no decision to reach —
/// only a warm ending. Without it every reply must end in a question, so the
/// conversation can never do anything but stop dead.
pub fn free_closing_note(turn: u32) -> Option<String> {
    match FREE_TOPIC_TURNS.saturating_sub(turn) {
        0 => Some(
            "This is your last reply. Say one specific thing you liked about what they \
             told you, wish them well, and do not ask another question."
                .into(),
        ),
        1 => Some("The conversation is nearly over. Ask your last question now.".into()),
        _ => None,
    }
}

/// A session's messages as chat turns: Ella's are the model's own.
pub fn chat_messages(messages: &[Message]) -> Vec<Value> {
    messages
        .iter()
        .map(|message| {
            json!({
                "role": if message.speaker == Speaker::Ella { "assistant" } else { "user" },
                "content": message.content,
            })
        })
        .collect()
}

/// A topic's first line: its greeting with the learner's name, then its
/// opener, both authored in `shared/topics.json` rather than generated, for
/// the same reason the app's chores' are.
pub fn opening_for(topic_id: &str, learner_name: &str) -> String {
    topics::find(topic_id).map_or_else(
        || format!("Hi {learner_name}! What would you like to tell me about today?"),
        |topic| topic.opening(learner_name),
    )
}

/// One reply of a free talk, as its prompts read it.
pub struct Turn<'a> {
    pub learner_name: &'a str,
    pub topic_id: &'a str,
    pub topic_label: &'a str,
    pub pitch: &'a Pitch,
    /// The talk so far, from Ella's opening line.
    pub messages: &'a [Message],
    /// The learner's latest answer, not yet in `messages`.
    pub learner_text: &'a str,
    /// Which of the learner's answers `learner_text` is, from 1.
    pub turn: u32,
}

/// Everything the cloud's model is asked for a free talk's reply, in the
/// app's order: the topic's instructions, the talk so far, and then, just
/// before the learner's latest answer, the closing note and the aim on the
/// turns that have them.
pub fn cloud_messages(turn: &Turn) -> Vec<Value> {
    let aim = turn
        .pitch
        .focus
        .as_ref()
        .filter(|_| aims_at_skill(turn.turn))
        .map(aim_note);
    let mut chat = asked(turn, aim);
    chat.push(json!({"role": "user", "content": turn.learner_text}));
    chat
}

/// What Ella is told when her reply asked `already` again, a question the
/// learner has answered: she writes the reply once more with it.
pub fn rewrite_note(already: &str) -> String {
    format!(
        "You already asked them: \"{already}\". Do not ask it again, even in different \
         words. In at most 25 words, briefly respond to their latest answer and ask \
         one concise question about something new."
    )
}

/// What the cloud's model is asked for that second reply: the talk as
/// before, without the aim, and `rewrite_note` after the learner's answer.
pub fn rewrite_messages(turn: &Turn, already: &str) -> Vec<Value> {
    let mut chat = asked(turn, None);
    chat.push(json!({"role": "user", "content": turn.learner_text}));
    chat.push(json!({"role": "system", "content": rewrite_note(already)}));
    chat
}

/// The instructions, the talk so far and the turn's notes, up to the
/// learner's latest answer.
fn asked(turn: &Turn, aim: Option<String>) -> Vec<Value> {
    let system = ella_system_prompt(turn.learner_name, turn.topic_id, turn.topic_label, turn.pitch);
    let mut chat = vec![json!({"role": "system", "content": system})];
    chat.extend(chat_messages(turn.messages));
    for note in free_closing_note(turn.turn).into_iter().chain(aim) {
        chat.push(json!({"role": "system", "content": note}));
    }
    chat
}
