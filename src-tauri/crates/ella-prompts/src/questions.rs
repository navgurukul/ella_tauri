//! What Ella has asked in a talk, and whether a reply asks it again: a
//! reply is checked with these before it is said, and written again once
//! when it repeats a question the learner has answered.

use std::collections::BTreeSet;

use crate::domain::{Message, Speaker};

/// Function words that say nothing about what a question is *about*. The
/// interrogatives stay: "how long is the trip" and "where does the trip go"
/// differ by little else.
pub const QUESTION_FILLER: &[&str] = &[
    "a", "an", "the", "is", "are", "was", "were", "do", "does", "did", "you", "your",
    "yours", "i", "me", "my", "we", "us", "our", "it", "its", "that", "this", "to",
    "for", "of", "in", "on", "at", "and", "or", "but", "so", "then", "please", "would",
    "will", "shall", "can", "could", "should", "have", "has", "had", "be", "been",
    "about", "with", "from", "there", "here", "sir", "madam", "ok", "okay",
];

/// The question a reply ends on, if it ends on one: the one Ella's prompt asks
/// her to end on, and the one the learner answers.
pub fn trailing_question(reply: &str) -> Option<&str> {
    let end = reply.rfind('?')?;
    let start = reply[..end].rfind(['.', '!', '?']).map_or(0, |index| index + 1);
    Some(reply[start..=end].trim())
}

/// Content words of a sentence, deduplicated, for comparing two sentences by
/// what they are about rather than by their wording.
pub fn content_words(sentence: &str) -> BTreeSet<String> {
    sentence
        .to_lowercase()
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty() && !QUESTION_FILLER.contains(word))
        .map(str::to_owned)
        .collect()
}

/// The reply's sentences, each with the mark that ends it. A mark ends a
/// sentence only where a space or the end of the reply follows it, so
/// "Rs 2.5" and "Wait..." stay whole.
pub fn sentences(reply: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut start = 0;
    let mut characters = reply.char_indices().peekable();
    while let Some((index, mark)) = characters.next() {
        if !matches!(mark, '.' | '!' | '?') {
            continue;
        }
        if characters.peek().is_some_and(|(_, next)| !next.is_whitespace()) {
            continue;
        }
        let end = index + mark.len_utf8();
        let sentence = reply[start..end].trim();
        if !sentence.is_empty() {
            found.push(sentence);
        }
        start = end;
    }
    let rest = reply[start..].trim();
    if !rest.is_empty() {
        found.push(rest);
    }
    found
}

/// Every question Ella has asked so far, wherever it fell in her reply. Her
/// prompt asks for one question, at the end, but she often asks two: "Where
/// did you find it? What kind of food does this place serve?" Both were put
/// to the learner, so both are asked.
pub fn asked_questions(messages: &[Message]) -> Vec<String> {
    question_occurrences(messages)
        .iter()
        .map(|(_, _, question)| question.clone())
        .collect()
}

pub fn answered_questions(messages: &[Message], current_response: Option<&str>) -> Vec<String> {
    asked_questions(messages)
        .into_iter()
        .filter(|question| {
            question_was_answered_with_response(question, messages, current_response)
        })
        .collect()
}

pub fn question_occurrences(messages: &[Message]) -> Vec<(usize, usize, String)> {
    messages
        .iter()
        .enumerate()
        .filter(|(_, message)| message.speaker == Speaker::Ella)
        .flat_map(|(message_index, message)| {
            sentences(&message.content)
                .into_iter()
                .filter(|sentence| sentence.ends_with('?'))
                .enumerate()
                .map(move |(question_index, question)| {
                    (message_index, question_index, question.to_owned())
                })
        })
        .collect()
}

/// The earlier question this one asks again, if any. Compared as word sets,
/// not strings, because the repeat comes back reworded — "How long will the
/// trip take?" then "How long will the trip to the airport take?"
pub fn asked_before<'a>(question: &str, earlier: &'a [String]) -> Option<&'a String> {
    let asking = content_words(question);
    // One content word is too little to call: "Really?" is not a repeat.
    if asking.len() < 2 {
        return None;
    }
    earlier.iter().find(|previous| {
        let before = content_words(previous);
        if before.len() < 2 {
            return false;
        }
        let shared = asking.intersection(&before).count();
        // One question's words wholly inside the other's. This is the shape the
        // repeat actually takes: the street-food run asked "What did you think
        // of the chutney?", then "What did you think?", then "What did you
        // think of the home-cooked bhel puri?" — same question, three widths.
        // Jaccard alone put those at 0.67 and let them through.
        if shared == asking.len().min(before.len()) {
            return true;
        }
        let union = asking.len() + before.len() - shared;
        // Or three quarters in common, for a repeat that swaps a word rather
        // than adding one.
        union > 0 && shared * 4 >= union * 3
    })
}

/// Whether a learner response followed the matching question. When Ella asked
/// several questions in one turn, each learner response is matched in order
/// and only counts when it is relevant to that question.
///
/// `messages` must contain history before the current ELLA reply.
pub fn question_was_answered(question: &str, messages: &[Message]) -> bool {
    question_was_answered_with_response(question, messages, None)
}

pub fn question_was_answered_with_response(
    question: &str,
    messages: &[Message],
    current_response: Option<&str>,
) -> bool {
    let Some((message_index, question_index)) = question_occurrences(messages)
        .iter()
        .filter_map(|(message_index, question_index, earlier)| {
            asked_before(question, std::slice::from_ref(earlier))
                .map(|_| (*message_index, *question_index))
        })
        .last()
    else {
        return false;
    };

    let mut responses: Vec<String> = messages
        .iter()
        .skip(message_index + 1)
        .take_while(|message| message.speaker != Speaker::Ella)
        .filter(|message| message.speaker == Speaker::Learner)
        .flat_map(|message| {
            let parts = sentences(&message.content);
            if parts.is_empty() {
                vec![message.content.as_str()]
            } else {
                parts
            }
        })
        .map(str::to_owned)
        .collect();

    current_response
        .filter(|_| {
            messages
                .iter()
                .skip(message_index + 1)
                .all(|message| message.speaker != Speaker::Ella)
        })
        .into_iter()
        .flat_map(sentences)
        .for_each(|response| responses.push(response.to_owned()));

    responses
        .get(question_index)
        .is_some_and(|response| answer_is_relevant(question, response))
}

pub fn answer_is_relevant(question: &str, response: &str) -> bool {
    let question_words = content_words(question);
    let response_words = content_words(response);
    let short_answer = response.split_whitespace().count() <= 4;
    let location_answer = question
        .trim_start()
        .to_lowercase()
        .starts_with("where ")
        && response
            .to_lowercase()
            .split(|character: char| !character.is_alphanumeric())
            .any(|word| ["at", "in", "near", "from", "to", "on"].contains(&word));

    !question_words.is_disjoint(&response_words) || short_answer || location_answer
}

/// `Some(earlier)` when this reply closes on a question Ella has already asked.
///
/// The cab transcript is what this exists for: Ella asked "How long will the
/// trip take?" on four turns running while the learner objected twice, and
/// "never ask a question you have already asked" is already in the prompt and
/// did nothing.
pub fn repeated_question(reply: &str, earlier: &[String]) -> Option<String> {
    asked_before(trailing_question(reply)?, earlier).cloned()
}

/// The reply without the questions in it that Ella has already asked,
/// wherever they fall. `None` when nothing in it repeats, so a reply that is
/// fine comes back exactly as written and the audio synthesized for it still
/// matches; an empty string when every sentence in it was a repeat.
///
/// A repeat is not always last. A street-food talk's rewrite, made because
/// the first try ended on "Where did you find it?", still asked it — just not
/// last — after the learner had named the restaurant, and a Kunafa talk asked
/// "What did it look like?" again ahead of a new question on the next turn.
pub fn without_repeated_questions(reply: &str, earlier: &[String]) -> Option<String> {
    let all = sentences(reply);
    let kept: Vec<&str> = all
        .iter()
        .copied()
        .filter(|sentence| !(sentence.ends_with('?') && asked_before(sentence, earlier).is_some()))
        .collect();
    (kept.len() < all.len()).then(|| kept.join(" "))
}

/// Whether a reply has anything to say for itself: a sentence of more than
/// one content word, which "I see." and "That is a lot." are not.
pub fn says_something(reply: &str) -> bool {
    sentences(reply).iter().any(|sentence| content_words(sentence).len() >= 2)
}
