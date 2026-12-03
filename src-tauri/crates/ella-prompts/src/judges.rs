//! The judges asked once a talk is over: which of the skills in play the
//! learner showed, and their answers with the grammar put right, which the
//! recap's fixes are read from (`notes::fixes_from`). What each is asked, and
//! how its answer is read.

use std::collections::HashMap;

use serde_json::{json, Value};

use crate::{
    domain::{Message, Scorable, Speaker},
    progress::Placed,
};

/// Checks a finished talk against the skills in play. The skills are numbered
/// rather than keyed, because a 3B model copies `2` back far more reliably than
/// `A1:U2-GRA-01`.
///
/// Every skill it claims comes with the learner's own words, which
/// `read_scores` then looks for in what they said. Asked only for scores, as
/// the phone asks its much larger model, Ella's 3B model marked six skills out
/// of eight at 0.9 for a talk of "yes", "samosa" and "good. I like". Asked for
/// quotes, it claimed nothing for that talk, and the right three for a story
/// told with "used to", "was batting when" and "however … although".
pub fn score_prompt(skills: &[Scorable]) -> String {
    let listed = skills
        .iter()
        .enumerate()
        .map(|(index, skill)| format!("- {}: {}", index + 1, skill.text))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "You check a spoken-English practice talk for a learning app in India.\n\n\
         The learner is working on these skills:\n{listed}\n\n\
         Read only the learner's words, never Ella's. A skill counts only when the \
         learner's own words clearly show it. For each skill that does, copy the exact \
         words from one learner line that show it, and say how sure you are, from 0 to 1: \
         about 0.7 for one clear but simple example, 0.9 or more for confident, natural \
         use. Most talks show only one or two of these skills, and a short or simple talk \
         shows none. Leave out every skill you cannot quote. Ignore transcription noise \
         and accent. Indian English is not a mistake: \"I am having two sisters\", \"I am \
         from Kanpur only\".\n\n\
         Reply with JSON:\n\
         {{\"shown\":[{{\"skill\":<number>,\"quote\":\"<the learner's exact words>\",\"sure\":<0 to 1>}}]}}\n\
         Use {{\"shown\":[]}} when the learner showed none of them."
    )
}

/// Corrects the learner's answers for the recap's fixes. The model rewrites
/// every answer with its mistakes fixed, and `notes::fixes_from` compares the
/// two, so the phrase the recap quotes is always the learner's own.
///
/// Measured against Ella's 3B model on nine sample talks. Asked for the one
/// mistake and its correction, it "fixed" "600 is too much" into "600 is too
/// high", and for a talk of "yes", "samosa" and "good. I like" corrected "yes"
/// into "Did you eat anything today?". Asked to rewrite each answer changing
/// as little as it can, it left the fluent and casual talks and a bargaining
/// talk word for word as they were, and found "it have", "we plays", "is best
/// player", "the teacher explain", "I go to market" and "where is bus stop".
/// It misses some ("she is very good batsman"), which is the side to err on:
/// a wrong fix is worse than none. The answer's length is pinned to the number
/// of answers by the schema; without that it sometimes wrote each answer
/// twice, as given and corrected.
pub const CORRECTION_PROMPT: &str = "You correct the grammar of a learner's spoken English for a \
     learning app in India.\n\n\
     For each of the learner's answers, write it again with only its grammar mistakes \
     fixed: wrong verb forms and tenses, missing or wrong small words like \"a\", \"the\", \
     \"is\" and \"to\", and word order. Change as few words as you can. Keep every answer \
     that is already correct exactly as it is, word for word. Do not change the meaning, \
     the style or the choice of words, and do not add anything. Ignore punctuation and \
     capital letters. Hindi words are fine.\n\n\
     Reply with JSON: {\"lines\":[\"<answer 1, corrected>\",\"<answer 2, corrected>\", ...]}, \
     one entry per answer, in order.";

/// The answers as the corrector reads them: numbered, one per line.
/// What the correction is asked, and how long its answer may run: the answer
/// is the answers again, so its budget grows with them.
pub fn correction_request(answers: &[&str]) -> (Vec<Value>, u32) {
    let request = vec![
        json!({"role": "system", "content": CORRECTION_PROMPT}),
        json!({"role": "user", "content": format!("The learner's answers, in order:\n{}", numbered(answers))}),
    ];
    let words: usize = answers.iter().map(|answer| answer.split_whitespace().count()).sum();
    (request, (words * 2 + 12 * answers.len() + 24) as u32)
}

pub fn numbered(answers: &[&str]) -> String {
    answers
        .iter()
        .enumerate()
        .map(|(index, answer)| format!("{}. {}", index + 1, answer.split_whitespace().collect::<Vec<_>>().join(" ")))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The corrected answers out of the corrector's JSON, one per answer asked
/// about; any other count means the answer was not read.
pub fn read_corrections(value: &Value, expected: usize) -> Option<Vec<String>> {
    let lines: Vec<String> = value
        .get("lines")?
        .as_array()?
        .iter()
        .map(|line| line.as_str().map(|line| line.trim().to_owned()))
        .collect::<Option<_>>()?;
    (lines.len() == expected).then_some(lines)
}

/// The corrected answers already whole in the corrector's answer so far,
/// `{"lines":["…","…` read as far as its last closing quote, so the caller
/// can stop the answer once they say enough. A line still being written is
/// left out.
pub fn lines_so_far(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let Some(key) = text.find("\"lines\"") else {
        return lines;
    };
    let after_key = text[key + "\"lines\"".len()..].trim_start();
    let Some(list) = after_key
        .strip_prefix(':')
        .map(str::trim_start)
        .and_then(|value| value.strip_prefix('['))
    else {
        return lines;
    };
    let mut rest = list;
    loop {
        rest = rest.trim_start_matches(|character: char| character.is_whitespace() || character == ',');
        if !rest.starts_with('"') {
            return lines;
        }
        let mut escaped = false;
        let close = rest.char_indices().skip(1).find_map(|(at, character)| {
            let closes = !escaped && character == '"';
            escaped = !escaped && character == '\\';
            closes.then_some(at)
        });
        let Some(close) = close else {
            return lines;
        };
        match serde_json::from_str::<String>(&rest[..=close]) {
            Ok(line) => lines.push(line.trim().to_owned()),
            Err(_) => return lines,
        }
        rest = &rest[close + 1..];
    }
}

/// A talk as the judges read it, one line per turn: a typed turn with a line
/// break in it must not read as a line of Ella's.
pub fn transcript_of(messages: &[Message]) -> String {
    messages
        .iter()
        .map(|message| {
            let who = match message.speaker {
                Speaker::Ella => "Ella",
                Speaker::Learner => "Learner",
            };
            format!("{who}: {}", message.content.split_whitespace().collect::<Vec<_>>().join(" "))
        })
        .collect::<Vec<_>>()
        .join("\n")
}


/// `placed` as the scoring judge is asked about them: the same skills in the
/// same order give the same instructions, the ones got ready ahead.
pub fn scorable(placed: &[Placed]) -> Vec<Scorable> {
    placed
        .iter()
        .map(|placed| Scorable {
            key: placed.key.clone(),
            text: placed.skill.text.clone(),
        })
        .collect()
}

/// What the score judge is asked of a finished talk: `score_prompt`, then the
/// talk as `transcript_of` writes it.
pub fn score_request(skills: &[Scorable], messages: &[Message]) -> Vec<Value> {
    vec![
        json!({"role": "system", "content": score_prompt(skills)}),
        json!({"role": "user", "content": format!("Conversation:\n{}", transcript_of(messages))}),
    ]
}

/// What the learner said in a talk, turn by turn, as `read_scores` looks for
/// a judge's quotes in it.
pub fn learner_lines(messages: &[Message]) -> Vec<&str> {
    messages
        .iter()
        .filter(|message| message.speaker == Speaker::Learner)
        .map(|message| message.content.as_str())
        .collect()
}

/// The JSON object in a model's answer. Constrained generation already asks
/// for bare JSON; a stray code fence or a sentence around it is forgiven.
pub fn json_object_in(text: &str) -> Option<Value> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    (start < end)
        .then(|| serde_json::from_str::<Value>(&text[start..=end]).ok())
        .flatten()
        .filter(Value::is_object)
}

/// The judge's scores, by progress key, for the skills whose quote the learner
/// really said. `learner` is what they said, turn by turn.
///
/// A claim counts only when its quote is the learner's own words, as the
/// transcript and the quote compare, punctuation and case aside (see
/// `find_quote`). Each stretch of what they said counts once: a claim whose
/// quote overlaps one already counted is dropped, because a 3B model will
/// credit one sentence to every skill it half fits, while two skills shown in
/// different parts of one answer both count. A claim naming a skill it was not
/// shown, or without a score from 0 to 1, is dropped on its own. An answer
/// without the `shown` list at all is not read.
pub fn read_scores(value: &Value, skills: &[Scorable], learner: &[&str]) -> Option<HashMap<String, f64>> {
    let claims = value.get("shown")?.as_array()?;
    let said: Vec<String> = learner.iter().map(|line| comparable(line)).collect();
    let said: Vec<Vec<&str>> = said.iter().map(|line| line.split(' ').collect()).collect();
    let mut scores = HashMap::new();
    let mut counted: Vec<Span> = Vec::new();
    for claim in claims {
        let Some(skill) = claim
            .get("skill")
            .and_then(Value::as_u64)
            .and_then(|number| usize::try_from(number).ok()?.checked_sub(1))
            .and_then(|index| skills.get(index))
        else {
            continue;
        };
        let Some(sure) = claim.get("sure").and_then(Value::as_f64).filter(|sure| (0.0..=1.0).contains(sure)) else {
            continue;
        };
        let quote = comparable(claim.get("quote").and_then(Value::as_str).unwrap_or_default());
        let Some(span) = find_quote(&quote, &said) else {
            continue;
        };
        if counted.iter().any(|seen| seen.overlaps(&span)) {
            continue;
        }
        counted.push(span);
        let best = scores.get(&skill.key).copied().unwrap_or(0.0_f64);
        scores.insert(skill.key.clone(), best.max(sure));
    }
    Some(scores)
}

/// Words as a transcript and a quote of it can be compared: lower case, with
/// apostrophes dropped and any other punctuation read as a space.
pub fn comparable(text: &str) -> String {
    text.to_lowercase()
        .replace(['\'', '’', '‘'], "")
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Where a quote sits in what the learner said: which answer, and which of its
/// words, as a half-open range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub line: usize,
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn overlaps(&self, other: &Span) -> bool {
        self.line == other.line && self.start < other.end && other.start < self.end
    }
}

/// Where `quote` — already `comparable` — is in the learner's `said` answers,
/// as a run of their words; `None` when they never said it. A quote needs two
/// words at least. A model copying one often changes a pronoun at its edge ("he
/// has been selling" for "who has been selling"), so for a quote of four words
/// or more one word may go from either end, leaving three at least to match.
pub fn find_quote(quote: &str, said: &[Vec<&str>]) -> Option<Span> {
    let words: Vec<&str> = quote.split(' ').filter(|word| !word.is_empty()).collect();
    let mut runs: Vec<&[&str]> = vec![&words];
    if words.len() > 3 {
        runs.push(&words[1..]);
        runs.push(&words[..words.len() - 1]);
    }
    runs.into_iter().filter(|run| run.len() >= 2).find_map(|run| {
        said.iter().enumerate().find_map(|(line, answer)| {
            answer
                .windows(run.len())
                .position(|window| window == run)
                .map(|start| Span { line, start, end: start + run.len() })
        })
    })
}
