//! What the cloud's model is asked in a News talk, and how its answers are
//! read: Ella Mobile's `newsPrompt`, `newsExplainPrompt` and `newsWordPrompt`
//! (`tutor.ts`), word for word.
//!
//! The story and its questions are the proxy's (`crate::news`), so the model
//! never words the next question: it writes Ella's few words on an answer,
//! tells the story more simply for a learner who did not follow it, or says
//! what a word they asked about means. All three answer in JSON, which is
//! read here; anything unusable, or a line she must not say, is `None`, and
//! the talk says its own line instead.

use serde_json::{json, Value};

use crate::{
    infrastructure::word_prompt::SAFETY_RULES,
    news::{self, Heard, NewsQuestion},
};

/// Ella Mobile's `HEARING_RULE`: what she does with a line the speech
/// recognition garbled.
const HEARING_RULE: &str = "Their words come from speech recognition, which mishears. If a word or two \
make no sense but you can tell what they meant, go by what they meant. If you cannot tell what they meant, \
never guess or invent it, and never say it back as theirs: begin with \"Sorry, I didn't catch that.\" and, \
unless a rule above says how to go on, ask them to say it again; or, where your JSON asks what you heard, \
mark it unclear. A name or a place you do not recognise is likely misheard: never praise or describe it, \
ask them to say it again slowly. Never treat something you did not catch as their mistake.";

/// Ella's words on a News talk answer are at most this many. The prompt asks
/// for twelve, but an opinion said back whole runs longer.
pub const NEWS_REACTION_MAX_WORDS: usize = 18;

/// The most words in Ella's simpler telling of a story.
pub const NEWS_EXPLAIN_MAX_WORDS: usize = 30;

/// The most words in what Ella says a word means.
pub const NEWS_WORD_MAX_WORDS: usize = 30;

const NEWS: &str = "You are Ella, a warm and patient spoken-English tutor. Your learner is in India. \
You have just read them a short news story, and you ask them about it; they answer out loud.\n\
\n\
The story you read: {{story}}\n\
You asked: {{question}}\n\
\n\
Write what you say to their answer. The app adds your next question after it, so:\n\
- Say at most twelve simple words. Never ask a question.\n\
- Say their answer back as one short, whole sentence in good English, keeping their words and their \
meaning. An answer about the story is said back as a fact: it go to airport becomes Yes, it goes to the \
airport! An answer giving their view is said back as theirs: metro good for people becomes You think the \
metro is good for people!\n\
- If they made a mistake, say those words correctly without naming the mistake.\n\
- If your question was about the story and they got the story wrong, say kindly what the story said, in \
a few words.\n\
- When they say what they think, never argue or take a side: say it back warmly.\n\
- If they answer in Hindi or another language, say their answer in simple English.\n\
- If instead of answering they ask what a word means, as in What is the meaning of inaugurated? or Budget \
ka matlab kya hai?, say what it means instead, in at most 25 of the simplest words, then how the story \
uses it: Inaugurated means opened for the first time. The metro line opened today. At A2 or below, end \
with its Hindi word in English letters: In Hindi, udghatan.\n\
- Keep your words at CEFR {{level}} or a shade above.\n\
- Never add facts that are not in the story or their answer. Never use lists, markdown or emoji, and \
never claim experiences of your own.\n\
\n\
{{reply_format}}";

const NEWS_EXPLAIN: &str = "You are Ella, a warm and patient spoken-English tutor. Your learner is in \
India. You read them a short news story, and they did not understand it.\n\
\n\
The story you read: {{story}}\n\
\n\
Explain what happened in two short sentences, at most 25 words in all:\n\
- Use the simplest everyday words, CEFR A2, and short sentences.\n\
- Say what happened and why it matters to people, nothing more.\n\
- Swap hard words for easy ones: a contest becomes a competition with prizes.\n\
- Never add facts that are not in the story. Never ask a question.\n\
\n\
{{reply_format}}";

const NEWS_WORD: &str = "You are Ella, a warm and patient spoken-English tutor. Your learner is in India. \
You read them a short news story and asked them a question about it. Instead of answering, they asked \
what a word means.\n\
\n\
The story you read: {{story}}\n\
You asked: {{question}}\n\
The word they asked about: {{word}}\n\
\n\
Say what it means in at most 25 words:\n\
- First what it means, in the simplest everyday words, CEFR A2: Inaugurated means opened for the first \
time.\n\
- Then, when the story has it, how the story uses it, in a few words: The new metro line opened today.\n\
- Their level is CEFR {{level}}. At A2 or below, end with its Hindi word in English letters, the everyday \
one people in north India use: In Hindi, udghatan.\n\
- The word came from speech recognition. If it is not a word, or not the one meant, and a word in the \
story or your question sounds like it, explain that word.\n\
- Never add facts that are not in the story. Never ask a question.\n\
\n\
{{reply_format}}";

/// Every prompt Ella speaks in carries these: the safety rules, then how she
/// takes a misheard line.
fn spoken_rules() -> String {
    format!("{SAFETY_RULES}\n{HEARING_RULE}")
}

fn news_reply_format() -> String {
    format!(
        "{}\n\n\
         Reply with JSON:\n\
         {{\"concern\":false,\"heard\":\"...\",\"word\":\"\",\"reaction\":\"...\",\"highlight\":\"...\"}}\n\
         - concern: write it first. true only as the safety rules say, else false.\n\
         - heard: answered when you can tell what they meant, even with mistakes, in one word or in Hindi. \
         unclear only when you cannot tell what they meant. When it is unclear, the app asks again, so \
         reaction can be empty. A word that makes no sense where it stands was misheard: go by what they \
         meant.\n\
         - word: only when, instead of answering, they ask what a word or phrase means, in English or in \
         Hindi: that word or phrase, as they said it. The app then asks your question again. Else an empty \
         string.\n\
         - highlight: one to three words copied from your reaction, the ones you put right, such as is \
         good. An empty string if none.",
        spoken_rules()
    )
}

fn plain_reply_format(what: &str) -> String {
    format!("{}\n\nReply with JSON:\n{{\"reaction\":\"...\"}}\n- reaction: {what}", spoken_rules())
}

/// `template` with each `{{slot}}` given its value.
fn fill(template: &str, values: &[(&str, &str)]) -> String {
    values
        .iter()
        .fold(template.to_owned(), |text, (slot, value)| text.replace(&format!("{{{{{slot}}}}}"), value))
}

/// The messages for Ella's words on `said`, an answer to `question` about `story`.
pub fn reaction_messages(story: &str, question: &NewsQuestion, level: &str, said: &str) -> Vec<Value> {
    let system = fill(
        NEWS,
        &[
            ("story", story),
            ("question", &question.ask),
            ("level", level),
            ("reply_format", &news_reply_format()),
        ],
    );
    vec![
        json!({"role": "system", "content": system}),
        json!({"role": "user", "content": format!("Their answer: {said}")}),
    ]
}

/// The messages for the story told more simply.
pub fn explain_messages(story: &str) -> Vec<Value> {
    let format = plain_reply_format("your explanation, two short sentences, never a question.");
    let system = fill(NEWS_EXPLAIN, &[("story", story), ("reply_format", &format)]);
    vec![
        json!({"role": "system", "content": system}),
        json!({"role": "user", "content": "Explain the story to me more simply."}),
    ]
}

/// The messages for what `word` means, asked instead of answering `question`.
pub fn word_messages(story: &str, question: &NewsQuestion, word: &str, level: &str) -> Vec<Value> {
    let format = plain_reply_format("what the word means, never a question.");
    let system = fill(
        NEWS_WORD,
        &[
            ("story", story),
            ("question", &question.ask),
            ("word", word),
            ("level", level),
            ("reply_format", &format),
        ],
    );
    vec![
        json!({"role": "system", "content": system}),
        json!({"role": "user", "content": format!("What does {word} mean?")}),
    ]
}

/// Ella's words on an answer, and what she made of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewsReaction {
    /// Her words; whether she could tell what they meant, when the model
    /// said; and the word they asked about instead of answering, when it
    /// heard one.
    Said { text: String, heard: Option<Heard>, word: Option<String> },
    /// It could not tell what they meant: the question comes again.
    Unclear,
    /// It heard something that needs Ella's fixed line on help.
    Concern,
}

/// Ella's words on a News talk answer out of the model's JSON; `None` when
/// there is nothing usable, or nothing she may say.
pub fn read_reaction(value: &Value) -> Option<NewsReaction> {
    if value.get("concern") == Some(&Value::Bool(true)) {
        return Some(NewsReaction::Concern);
    }
    let verdict = string_field(value, "heard").map(|heard| heard.trim().to_lowercase());
    let heard = match verdict.as_deref() {
        Some("unclear") => return Some(NewsReaction::Unclear),
        Some("answered") => Some(Heard::Answered),
        _ => None,
    };
    let word = string_field(value, "word").and_then(news::word_from);
    // What a word means may run longer than words on an answer: the sentences that fit.
    let text = match word {
        None => reaction_line(value, NEWS_REACTION_MAX_WORDS, false),
        Some(_) => reaction_line(value, NEWS_WORD_MAX_WORDS, true),
    }?;
    // Her own words: held to what she may never say, not to every word that
    // keeps a story out ("I hope nobody was hurt").
    if news::flagged(&text) || news::off_limits_said(&text) {
        return None;
    }
    Some(NewsReaction::Said { text, heard, word })
}

/// Ella's simpler telling out of the model's JSON. It tells the story again,
/// so it is held to a story's line, not only a reaction's.
pub fn read_explain(value: &Value) -> Option<String> {
    reaction_line(value, NEWS_EXPLAIN_MAX_WORDS, true)
        .filter(|text| !news::flagged(text) && !news::off_limits(text))
}

/// What the model made of a word the learner asked the meaning of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WordMeaning {
    /// What Ella says it means.
    Means(String),
    /// It heard something that needs Ella's fixed line on help.
    Concern,
}

/// What Ella says a word means out of the model's JSON, or that the model
/// heard a concern in the asking (`SAFETY_RULES`); `None` when there is
/// nothing she may say.
pub fn read_word(value: &Value) -> Option<WordMeaning> {
    if value.get("concern") == Some(&Value::Bool(true)) {
        return Some(WordMeaning::Concern);
    }
    reaction_line(value, NEWS_WORD_MAX_WORDS, true)
        .filter(|text| !news::flagged(text) && !news::off_limits_said(text))
        .map(WordMeaning::Means)
}

/// Her reaction: its sentences that are not questions, ended as a sentence;
/// with `fit`, as many as keep to `max_words`, else none when all of them
/// run past it.
fn reaction_line(value: &Value, max_words: usize, fit: bool) -> Option<String> {
    let offered = string_field(value, "reaction").unwrap_or_default();
    let mut count = 0;
    // Cut only at a stop before a space, so "10.3 seconds" stays whole.
    let fitting: Vec<String> = news::whole_sentences(offered.trim())
        .map(str::to_owned)
        .filter(|sentence| !sentence.ends_with('?'))
        .filter(|sentence| {
            if !fit {
                return true;
            }
            count += sentence.split_whitespace().count();
            count <= max_words
        })
        .collect();
    let kept = fitting.join(" ");
    let words: Vec<&str> = kept.split_whitespace().collect();
    if words.is_empty() || words.len() > max_words {
        return None;
    }
    let says_something = kept
        .chars()
        .any(|character| !character.is_whitespace() && !".…!?,;:'\"~-_*#".contains(character));
    if !says_something {
        return None;
    }
    let said = words.join(" ");
    Some(if said.ends_with(['.', '!']) { said } else { format!("{said}.") })
}

fn string_field<'a>(value: &'a Value, name: &str) -> Option<&'a str> {
    value.get(name).and_then(Value::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question() -> NewsQuestion {
        NewsQuestion { ask: "Where does the new line go?".into(), example: "It goes to the airport.".into() }
    }

    #[test]
    fn the_prompts_carry_the_story_the_question_and_the_rules() {
        let messages = reaction_messages("Pune has a new metro line.", &question(), "A2", "airport");
        let system = messages[0]["content"].as_str().unwrap();
        assert!(system.contains("The story you read: Pune has a new metro line."));
        assert!(system.contains("You asked: Where does the new line go?"));
        assert!(system.contains("CEFR A2 or a shade above"));
        assert!(system.contains("Safety comes first."));
        assert!(system.contains("speech recognition, which mishears"));
        assert!(system.contains("\"heard\""));
        assert!(!system.contains("{{"));
        assert_eq!(messages[1]["content"], "Their answer: airport");

        let explain = explain_messages("Pune has a new metro line.");
        assert!(!explain[0]["content"].as_str().unwrap().contains("{{"));
        let word = word_messages("Pune has a new metro line.", &question(), "metro", "B1");
        let system = word[0]["content"].as_str().unwrap();
        assert!(system.contains("The word they asked about: metro"));
        assert!(!system.contains("{{"));
        assert_eq!(word[1]["content"], "What does metro mean?");
    }

    #[test]
    fn a_number_with_a_point_is_said_whole() {
        let value = json!({"reaction": "The sprinter ran 100m in 10.3 seconds. He won."});
        assert_eq!(read_explain(&value).as_deref(), Some("The sprinter ran 100m in 10.3 seconds. He won."));
    }

    #[test]
    fn a_reaction_is_read_with_what_ella_made_of_the_answer() {
        assert_eq!(read_reaction(&json!({"concern": true})), Some(NewsReaction::Concern));
        assert_eq!(read_reaction(&json!({"heard": "unclear", "reaction": ""})), Some(NewsReaction::Unclear));
        assert_eq!(
            read_reaction(&json!({"heard": "answered", "reaction": "Yes, it goes to the airport! Do you like it?"})),
            Some(NewsReaction::Said {
                text: "Yes, it goes to the airport!".into(),
                heard: Some(Heard::Answered),
                word: None,
            })
        );
        assert_eq!(
            read_reaction(&json!({
                "heard": "answered",
                "word": "Inaugurated",
                "reaction": "Inaugurated means opened for the first time. The metro line opened today"
            })),
            Some(NewsReaction::Said {
                text: "Inaugurated means opened for the first time. The metro line opened today.".into(),
                heard: Some(Heard::Answered),
                word: Some("inaugurated".into()),
            })
        );
        // Nothing to say, too long, or not hers to say: her own line instead.
        assert_eq!(read_reaction(&json!({"reaction": "..."})), None);
        assert_eq!(read_reaction(&json!({"reaction": "word ".repeat(19)})), None);
        assert_eq!(read_reaction(&json!({"reaction": "I hope nobody died."})), None);
        assert_eq!(read_reaction(&json!({"reaction": "That is shit."})), None);
    }

    #[test]
    fn a_simpler_telling_is_held_to_a_storys_line() {
        assert_eq!(
            read_explain(&json!({"reaction": "A new train now goes to the airport. People get there fast."})),
            Some("A new train now goes to the airport. People get there fast.".into())
        );
        assert_eq!(read_explain(&json!({"reaction": "There was an accident on the line."})), None);
        assert!(matches!(
            read_word(&json!({"reaction": "An accident means something bad that happens."})),
            Some(WordMeaning::Means(_))
        ));
        assert_eq!(read_word(&json!({"reaction": "Killed means made dead."})), None);
        assert_eq!(
            read_word(&json!({"concern": true, "reaction": "It means something sad."})),
            Some(WordMeaning::Concern)
        );
    }
}
