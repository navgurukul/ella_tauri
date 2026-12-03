//! A reply as Ella says it: control tokens out, on one line, and something
//! said.

use crate::{domain::TurnSignal, questions::says_something};

/// Case-insensitive search for an ASCII needle, returning a byte offset into
/// `haystack` itself. Searching an uppercased *copy* is unsafe here: characters
/// whose uppercase form is longer (`ß` -> `SS`) shift every later offset.
fn find_ascii_ci(haystack: &str, needle: &str) -> Option<usize> {
    let hay = haystack.as_bytes();
    let nee = needle.as_bytes();
    if nee.is_empty() || hay.len() < nee.len() {
        return None;
    }
    (0..=hay.len() - nee.len()).find(|&start| {
        haystack.is_char_boundary(start)
            && hay[start..start + nee.len()]
                .iter()
                .zip(nee)
                .all(|(left, right)| left.eq_ignore_ascii_case(right))
    })
}

/// Pull `[DEAL]` / `[WALK]` out of a reply. Returns the cleaned text, so the
/// token never reaches a screen or the synthesiser.
pub fn take_signal(text: &str) -> (String, Option<TurnSignal>) {
    let mut signal = None;
    let mut cleaned = text.to_string();
    // Bracketed first, because that is what the prompt asks for. Then bare, as
    // a fallback: Qwen2.5-3B frequently writes `DEAL` without the brackets, and
    // an undetected agreement means a chore that can never be won.
    for (token, value) in [
        ("[DEAL]", TurnSignal::Deal),
        ("[WALK]", TurnSignal::Walk),
        ("DEAL", TurnSignal::Deal),
        ("WALK", TurnSignal::Walk),
    ] {
        if signal.is_some() {
            break;
        }
        let Some(index) = find_ascii_ci(&cleaned, token) else {
            continue;
        };
        // A bare token only counts as a signal when it stands alone as a word,
        // so "a good deal for you" is prose and "DEAL" is an agreement.
        if !token.starts_with('[') {
            let before_ok = cleaned[..index]
                .chars()
                .next_back()
                .map_or(true, |c| !c.is_alphanumeric());
            let after_ok = cleaned[index + token.len()..]
                .chars()
                .next()
                .map_or(true, |c| !c.is_alphanumeric());
            // A one-word reply of "Deal." is agreement in any casing — it is
            // the whole turn, not a word inside a sentence the way it is in
            // "a good deal for you". Told to say it in a sentence and then
            // write [DEAL], Qwen2.5-3B sometimes makes "Deal." the sentence
            // and drops the token, and an undetected agreement is a chore the
            // learner is told they lost after being told they won.
            let whole_reply =
                cleaned.trim().trim_end_matches(['.', ',', '!', ' ']).len() == token.len();
            let standalone = whole_reply
                || cleaned[index..index + token.len()]
                    .chars()
                    .all(|c| c.is_uppercase());
            if !(before_ok && after_ok && standalone) {
                continue;
            }
        }
        signal = Some(value);
        cleaned.replace_range(index..index + token.len(), "");
    }
    // Only tidy punctuation when a token was actually removed. Trimming
    // unconditionally stripped the full stop off every ordinary reply, which
    // also robs Piper of its sentence-final prosody.
    let cleaned = if signal.is_some() || cleaned.contains('[') {
        strip_bracket_tokens(&cleaned)
    } else {
        cleaned
    };
    let cleaned = if signal.is_some() {
        cleaned.trim().trim_end_matches(['.', ',', '!', ' ']).trim()
    } else {
        cleaned.trim()
    };
    (cleaned.to_string(), signal)
}

/// Told about `[DEAL]` and `[WALK]`, Qwen2.5-3B generalises the pattern and
/// invents `[GO]`, `[STOP]`, `[PAUSE]`. Anything bracketed is a control token
/// by construction, so none of it may reach a screen or the synthesiser.
pub fn strip_bracket_tokens(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        match rest[open..].find(']') {
            // A balanced pair is a control token: drop it.
            Some(close) => rest = &rest[open + close + 1..],
            // An unbalanced '[' is ordinary text. Keeping it verbatim matters:
            // treating it as an open token truncated the rest of the reply.
            None => {
                out.push_str(&rest[open..]);
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    // Close only the gap a removal left, so newlines survive.
    while out.contains("  ") {
        out = out.replace("  ", " ");
    }
    out.trim().to_string()
}

/// A lesson's opening as Ella can say it: no marks, and something said;
/// `None` for a line with nothing left to say.
pub fn sayable_opening(text: &str) -> Option<String> {
    let line = one_line(&strip_bracket_tokens(text));
    says_something(&line).then_some(line)
}

/// A lesson's line on one line. The cloud's model sets a lesson's question
/// apart from its reaction with a blank line between, which the talk screen
/// would show as a gap and Piper does not need.
pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_multibyte_reply_does_not_panic_on_token_search() {
        // 'ß'.to_uppercase() is "SS": offsets from an uppercased copy drift.
        let (text, signal) = take_signal("Straße kostet Rs 500. [DEAL]");
        assert_eq!(signal, Some(TurnSignal::Deal));
        assert!(text.starts_with("Stra"), "got {text:?}");
        assert_eq!(find_ascii_ci("Straße DEAL", "deal"), Some(8));
        assert_eq!(find_ascii_ci("nothing here", "DEAL"), None);
    }
}
