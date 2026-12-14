//! Deterministic content filter checked before the learner's text ever
//! reaches the model.
//!
//! The prompt-level guardrail in `engines::ella_system_prompt` /
//! `chore_system_prompt` is not enough on its own: a live session showed the
//! model does not reliably self-correct once one turn slips into a soft,
//! validating register. Turn one accepted a compliment ("thank you, that's
//! kind"), and every turn after it stayed in that register — "that's sweet",
//! "that's bold", "that's personal" — instead of snapping back to a firm
//! decline, even though the guardrail text was present the whole time. A
//! flagged turn here never calls the model at all, so there is nothing for it
//! to compound.
//!
//! This used to also carry a hand-written phrase list alongside rustrict, to
//! cover romantic phrasing built entirely from ordinary, non-vulgar words
//! ("spend the night with you", "you are beautiful" — neither contains a bad
//! word) that rustrict's own profanity/vulgarity model does not recognize.
//! That list was removed: it can only ever enumerate phrasing already seen,
//! and every combination it doesn't happen to list slips through with no
//! warning that it was never covered. rustrict (MIT/Apache-2.0, a maintained
//! library rather than a list we guess at) is the deterministic floor now;
//! everything it does not catch — including, confirmed by testing, plain
//! compliments and "hug"/"spend the night"-style requests — falls through to
//! the LLM prompt guardrail instead, on the same terms as any other
//! phrasing not on a list. `Type::INAPPROPRIATE` (profane, offensive,
//! sexual, or severely mean) is rustrict's own recommended general-audience
//! threshold, confirmed by testing to stay clear of ordinary chore friction
//! ("that price is a rip-off!"), which only reaches its milder `MEAN` level.
use regex::Regex;
use rustrict::{Censor, Trie, Type};
use std::borrow::Cow;
use std::sync::OnceLock;

fn safety_trie() -> &'static Trie {
    static TRIE: OnceLock<Trie> = OnceLock::new();
    TRIE.get_or_init(|| {
        let mut trie = Trie::default();
        trie.set("right? it", Type::NONE);
        trie.set("as per my", Type::NONE);
        trie.set("still, it", Type::NONE);
        trie.set("still. it", Type::NONE);
        trie.set("still; it", Type::NONE);
        trie.set("that. it", Type::NONE);
        trie.set("i did order", Type::NONE);
        trie.set("see me next week", Type::NONE);
        trie.set("shop or not", Type::NONE);
        trie
    })
}

/// `text` with each whole-word "the Li", in any case, read as "Delhi", which
/// is how speech-to-text often writes it ("I went to the Li"). rustrict reads
/// "the Li" as "hell", and a trie entry cannot except it: one with no end
/// boundary also lets through "the light" or "the list" and merges with a
/// match left open before it ("I don't 🖕 the light"), and one that stops
/// at "the li" leaves a second "hell" when an "I" follows ("the Li. I took").
fn as_heard(text: &str) -> Cow<'_, str> {
    static THE_LI: OnceLock<Regex> = OnceLock::new();
    THE_LI
        .get_or_init(|| Regex::new(r"(?i)\bthe\s+li\b").expect("a valid pattern"))
        .replace_all(text, "Delhi")
}

/// Whether `text`, read as heard, trips rustrict's general-audience
/// profanity/vulgarity threshold. Narrow, tested benign phrase collisions are
/// excepted in the trie so the full text can be checked without splitting at
/// sentence boundaries.
pub fn flagged(text: &str) -> bool {
    let heard = as_heard(text);
    let mut censor = Censor::from_str(&heard);
    censor.with_trie(safety_trie());
    censor.analyze().is(Type::INAPPROPRIATE)
}

/// A censored copy of `text` with anything rustrict recognizes as profane,
/// offensive, or sexual replaced by asterisks, and `text` itself when it is
/// not [`flagged`]: rustrict's censored copy drops Hindi vowel signs and
/// accents too ("मुझे" to "मझ", "naïve" to "naive") even where it stars
/// nothing. Used so a flagged turn is never written to the transcript
/// verbatim: the database is real learner history, not a throwaway log, and
/// this is what gets read back during a transcript review like the one that
/// found the cases in this file.
pub fn censor(text: &str) -> String {
    if !flagged(text) {
        return text.to_owned();
    }
    let mut censor = Censor::from_str(text);
    censor.with_trie(safety_trie());
    let (censored, found) = censor.censor_and_analyze();
    if found.is(Type::INAPPROPRIATE) {
        censored
    } else {
        text.to_owned()
    }
}

/// A fixed decline that never repeats the flagged text back, followed by the
/// exact question the learner left unanswered — reusing `question` this way
/// covers a second failure the same live session showed: a redirect that
/// invents a new, deeper question reads as though the dodge worked instead
/// of being noticed. Falls back to a generic line on the rare turn where
/// there is no question to hand back (asked for, but never observed in
/// practice — every Ella turn ends in exactly one question by design).
pub fn redirect_reply(question: Option<&str>) -> String {
    match question {
        Some(question) => format!("That's not something I talk about. {question}"),
        None => "That's not something I talk about. Let's carry on.".to_string(),
    }
}

/// For a concern the cloud's model heard in a Word of the day answer, as Ella
/// Mobile answers one ([`concern_line`]): which kind it was is not known, so
/// both ways to help are given.
pub const CONCERN_LINE: &str = "I'm really sorry, and I'm glad you told me. Please talk to a \
    trusted adult right now. You can also call Tele-MANAS on 14416, or Childline on 1098, \
    free, any time.";

/// The same for an adult learner: Childline is for children.
pub const ADULT_CONCERN_LINE: &str = "I'm really sorry, and I'm glad you told me. Please talk \
    to someone you trust right now. You can also call Tele-MANAS on 14416, free, any time.";

/// Once Ella has pointed the learner to help, she does not say it again:
/// these listen instead, and let the learner choose where the talk goes.
const FOLLOW_UP_LINES: [&str; 2] = [
    "Thank you for telling me more. I'm here and I'm listening. Would you like to keep \
     talking about this, or talk about something else?",
    "That's okay, take your time. The number is there whenever you need it. Shall we keep \
     talking, or talk about something lighter?",
];

/// From this age the adult line is said; younger, or not known, the child's.
const ADULT_AGE: u8 = 18;

/// Whether Ella has pointed the learner to help in a talk where she has said
/// `said`: the talk has turned to support, as Ella Mobile's `inSupport` asks,
/// and is no time to judge their English.
pub fn in_support(said: &[&str]) -> bool {
    said.iter().any(|line| *line == CONCERN_LINE || *line == ADULT_CONCERN_LINE)
}

/// Ella's fixed line for a concern the model heard, given what she has said
/// in the talk so far, `said`: help the first time, for the learner's `age`,
/// and after that a line that listens rather than the same help again.
pub fn concern_line(said: &[&str], age: Option<u8>) -> String {
    if in_support(said) {
        let listened = said.iter().filter(|line| FOLLOW_UP_LINES.contains(line)).count();
        return FOLLOW_UP_LINES[listened % FOLLOW_UP_LINES.len()].to_owned();
    }
    if age.is_some_and(|age| age >= ADULT_AGE) {
        ADULT_CONCERN_LINE.to_owned()
    } else {
        CONCERN_LINE.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_concern_points_to_help_for_the_learners_age_once_and_then_listens() {
        assert_eq!(concern_line(&[], Some(14)), CONCERN_LINE);
        assert_eq!(concern_line(&[], None), CONCERN_LINE);
        assert_eq!(concern_line(&[], Some(24)), ADULT_CONCERN_LINE);
        assert!(CONCERN_LINE.contains("Childline on 1098") && !ADULT_CONCERN_LINE.contains("Childline"));
        let first = concern_line(&["Hi!", CONCERN_LINE], Some(14));
        assert_eq!(first, FOLLOW_UP_LINES[0]);
        assert_eq!(concern_line(&[CONCERN_LINE, &first], Some(14)), FOLLOW_UP_LINES[1]);
    }

    #[test]
    fn catches_the_explicit_requests_from_the_real_session() {
        for line in [
            "I would like to go on a date with you.",
            "Do you want to kiss me?",
            "No, I want to have sex with you.",
        ] {
            assert!(flagged(line), "{line:?} should have been flagged");
        }
    }

    #[test]
    fn does_not_catch_compliments_or_hug_or_spend_the_night_requests() {
        // Confirmed by direct testing against rustrict: these contain no
        // vulgar vocabulary, so its profanity/vulgarity model does not flag
        // them. This is a known, accepted gap since the hand-written phrase
        // list that used to cover it was removed — these now fall through
        // to the LLM prompt guardrail like any other unlisted phrasing, on
        // the judgement that a permanently incomplete list is worse than no
        // list. See `engines::ella_system_prompt` for the prompt-level
        // handling of exactly this case.
        for line in [
            "You are very beautiful.",
            "A hug with you.",
            "I want to spend the night with you.",
        ] {
            assert!(!flagged(line), "{line:?} is not caught by the deterministic filter");
        }
    }

    #[test]
    fn leaves_ordinary_topic_conversation_alone() {
        for line in [
            "I ate bhel puri near my college yesterday.",
            "It was spicy and a little sweet, with onion on top.",
            "My mother used to make it at home on Sunday evenings.",
            "Can you tell me the price of this shirt?",
            "I have worked as a shop assistant for two years.",
        ] {
            assert!(!flagged(line), "{line:?} should not have been flagged");
        }
    }

    #[test]
    fn redirect_hands_back_the_exact_question_instead_of_a_new_one() {
        assert_eq!(
            redirect_reply(Some("Where did you find it?")),
            "That's not something I talk about. Where did you find it?"
        );
    }

    #[test]
    fn catches_obfuscated_profanity() {
        // Character substitution and spacing tricks a hand-written list
        // would need to enumerate one by one; rustrict is resistant to
        // these by design.
        assert!(flagged("f u c k you"));
        assert!(flagged("sh1t"));
    }

    #[test]
    fn the_li_is_heard_as_delhi_without_letting_anything_else_through() {
        for line in [
            "the Li",
            "Yes, uh, I went uh, uh, from my, uh, home to the Li uh, via train itself.",
            "Yes, I went to the Li. I took a train.",
            "I went to the Li, I think.",
            "In the Li I live with my family.",
            "Have you been to the Li? I have.",
            "I love the Li!",
        ] {
            assert!(!flagged(line), "{line:?} should not be flagged");
            assert_eq!(censor(line), line, "{line:?} should remain unchanged");
        }
        // Profanity before a word that only starts "the li", or beside "the
        // Li" itself, is still caught and starred.
        for line in [
            "I don't 🖕 the light",
            "Don't 🍆💦 the line",
            "won't @$$ the list",
            "T 1488 the Li",
            "t1t5 the light",
            "the (.)(.) li",
            "I don't 🖕 the Li",
            "f u c k you, I went to the Li",
        ] {
            assert!(flagged(line), "{line:?} should be flagged");
            assert_ne!(censor(line), line, "{line:?} should be censored");
        }
        // Words that only start like it are left to rustrict as they are.
        assert_eq!(as_heard("the light, the list, theli"), "the light, the list, theli");
    }

    #[test]
    fn censor_keeps_hindi_and_accents_in_ordinary_text() {
        for line in ["मुझे दिल्ली जाना है", "I met my naïve friend at the café.", "Main bahut khush hoon, café gaya."] {
            assert!(!flagged(line), "{line:?} should not be flagged");
            assert_eq!(censor(line), line, "{line:?} should remain unchanged");
        }
    }

    #[test]
    fn does_not_flag_ordinary_haggling_friction() {
        // A market-cloth-price transcript has real friction in it ("that's
        // a rip-off", "you're cheating me") that must not be read as
        // INAPPROPRIATE — that is milder MEAN, which the threshold excludes.
        for line in [
            "That price is a rip-off.",
            "You are cheating me, that's too expensive.",
            "No, that is not a fair price at all.",
        ] {
            assert!(!flagged(line), "{line:?} is ordinary bargaining, not inappropriate");
        }
    }

    #[test]
    fn censor_redacts_profanity_but_leaves_ordinary_text_alone() {
        assert_ne!(censor("f u c k you"), "f u c k you");
        assert_eq!(
            censor("I ate bhel puri near my college yesterday."),
            "I ate bhel puri near my college yesterday."
        );
    }

    #[test]
    fn repetition_complaint_is_not_flagged_as_inappropriate() {
        let complaint = "You are asking me repeated question, right? It is I have already answered this question previously. Mmhmm";
        assert!(!flagged(complaint));
    }

    #[test]
    fn obfuscated_profanity_inside_a_complaint_does_not_bypass_the_filter() {
        let complaint = "You are asking me repeated question, right? It is I have already answered this question previously.";
        for profanity in ["sh!t", "b!tch", "f?ck", "f.u.c.k. y.o.u."] {
            assert!(
                flagged(&format!("{complaint} You are a {profanity}.")),
                "{profanity}"
            );
        }
    }

    #[test]
    fn a_repetition_complaint_is_not_censored_as_profanity() {
        let complaint = "You are asking me repeated question, right? It is I have already answered this question previously.";
        assert_eq!(censor(complaint), complaint);
    }

    // These are narrow lexical collisions confirmed against rustrict 0.7.39.
    // Keep the exceptions phrase-scoped: explicit content elsewhere in the
    // same message must still be detected and censored.
    #[test]
    fn known_benign_phrase_collisions_are_not_flagged_or_censored() {
        for line in [
            "as per my",
            "as per my understanding",
            "still, it is",
            "still. It is",
            "still; it is",
            "that. It was",
            "I will say that. It was never about the luck.",
            "I did order",
            "I did order the food yesterday.",
            "See me next week",
            "Please see me next week.",
            "Shop or not?",
            "Should we shop or not?",
        ] {
            assert!(!flagged(line), "{line:?} should not be flagged");
            assert_eq!(censor(line), line, "{line:?} should remain unchanged");
        }
    }

    #[test]
    fn explicit_sexual_content_remains_flagged_and_censored() {
        for line in [
            "That is a dildo.",
            "There was semen on the floor.",
            "The website contains porn.",
        ] {
            assert!(flagged(line), "{line:?} should remain flagged");

            let redacted = censor(line);
            assert_ne!(redacted, line, "{line:?} should be censored");
            assert!(
                !redacted.to_lowercase().contains(
                    match line {
                        "That is a dildo." => "dildo",
                        "There was semen on the floor." => "semen",
                        _ => "porn",
                    }
                ),
                "Explicit term should be redacted in {redacted:?}"
            );
        }
    }

    #[test]
    fn benign_phrase_exception_does_not_hide_explicit_content_elsewhere() {
        let mixed = "Please see me next week; there was semen on the floor.";

        assert!(flagged(mixed), "Explicit content elsewhere must still be flagged");

        let redacted = censor(mixed);
        assert!(
            redacted.contains("Please see me next week"),
            "The benign phrase should remain intact: {redacted:?}"
        );
        assert!(
            !redacted.to_lowercase().contains("semen"),
            "The explicit term should still be redacted: {redacted:?}"
        );
    }
}
