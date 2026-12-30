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
use finl_unicode::categories::{CharacterCategories, MinorCategory};
use regex::{Captures, Regex};
use rustrict::{Censor, Trie, Type};
use std::borrow::Cow;
use std::ops::RangeInclusive;
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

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

/// Each whole-word "the Li", in any case, which is how speech-to-text often
/// writes "Delhi" ("I went to the Li"), with the "'s" that follows it, if
/// any, as its first group.
fn the_li() -> &'static Regex {
    static THE_LI: OnceLock<Regex> = OnceLock::new();
    THE_LI.get_or_init(|| Regex::new(r"(?i)\bthe\s+li\b(['\x{2019}]s)?").expect("a valid pattern"))
}

/// `text` with each [`the_li`] read as "Delhi", but where "'s" follows it:
/// rustrict does not flag "the Li's", and reads "Delhi's" with certain next
/// words as profane ("Delhi's ball"). rustrict reads "the Li" as "hell", and
/// a trie entry cannot except it: one with no end boundary also lets through
/// "the light" or "the list" and merges with a match left open before it ("I
/// don't 🖕 the light"), and one that stops at "the li" leaves a second
/// "hell" when an "I" follows ("the Li. I took").
fn as_heard(text: &str) -> Cow<'_, str> {
    if !the_li().captures_iter(text).any(|found| found.get(1).is_none()) {
        return Cow::Borrowed(text);
    }
    the_li().replace_all(text, |found: &Captures| match found.get(1) {
        Some(_) => found[0].to_owned(),
        None => "Delhi".to_owned(),
    })
}

/// Whether rustrict reads `text` at its general-audience threshold.
fn inappropriate(text: &str) -> bool {
    let mut censor = Censor::from_str(text);
    censor.with_trie(safety_trie());
    censor.analyze().is(Type::INAPPROPRIATE)
}

/// Whether `text` trips rustrict's general-audience profanity/vulgarity
/// threshold both as written and as heard ([`as_heard`]), so reading "the
/// Li" as Delhi can only clear a turn, never flag one rustrict let through.
/// Narrow, tested benign phrase collisions are excepted in the trie so the full text
/// can be checked without splitting at sentence boundaries.
pub fn flagged(text: &str) -> bool {
    if !inappropriate(text) {
        return false;
    }
    match as_heard(text) {
        Cow::Borrowed(_) => true,
        Cow::Owned(heard) => inappropriate(&heard),
    }
}

/// The bidi controls rustrict strips as banned (CVE-2021-42574): a typed
/// answer can carry them, and they would reorder the transcript's text and
/// the history sent to the model.
const BIDI_CONTROLS: [RangeInclusive<char>; 2] = ['\u{202A}'..='\u{202E}', '\u{2066}'..='\u{2069}'];

fn is_bidi_control(c: char) -> bool {
    BIDI_CONTROLS.iter().any(|controls| controls.contains(&c))
}

/// A copy of `text` to keep in the transcript: without bidi controls, and,
/// when the turn is `flagged` (the caller's own [`flagged`] decision, so a
/// refused turn is never written verbatim and rustrict is not run again),
/// with anything rustrict recognizes as profane, offensive, or sexual
/// replaced by asterisks. Everything else stays as typed, Hindi vowel signs
/// and accents included, and so does each [`the_li`]. The database is real
/// learner history, not a throwaway log, and this is what gets read back
/// during a transcript review like the one that found the cases in this file.
pub fn censor(text: &str, flagged: bool) -> String {
    let text: String = text.chars().filter(|c| !is_bidi_control(*c)).collect();
    if !flagged {
        return text;
    }
    let mut censor = Censor::from_str(&text);
    censor.with_trie(safety_trie());
    let censored = censor.censor();
    spliced(&text, &censored).unwrap_or(censored)
}

/// Whether rustrict keeps `c` once decomposed: it drops accents and other
/// nonspacing marks (but Japanese voicing marks), unassigned and private-use
/// characters, and its banned ones.
fn rustrict_keeps(c: char) -> bool {
    let dropped = matches!(c.get_minor_category(), MinorCategory::Cn | MinorCategory::Co | MinorCategory::Mn)
        && !matches!(c, '\u{3099}' | '\u{309A}');
    !(dropped || is_bidi_control(c) || c == '\u{FC60}')
}

/// `text` with rustrict's stars from `censored` put in at the characters it
/// censored, and only there: its censored copy loses every Hindi vowel sign
/// and accent ("मुझे" to "मझ"), and reads "the Li" as "hell", so each
/// [`the_li`] is never starred. rustrict gives one character for each one it
/// keeps of `text`, decomposed, stripped ([`rustrict_keeps`]) and composed
/// again; `None` when the two do not line up (a composition across two of
/// `text`'s characters), and then rustrict's own copy is kept.
fn spliced(text: &str, censored: &str) -> Option<String> {
    let censored: Vec<char> = censored.chars().collect();
    let heard: Vec<_> = the_li().find_iter(text).map(|found| found.range()).collect();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    let mut starred = false;
    for (index, c) in text.char_indices() {
        let kept: Vec<char> = std::iter::once(c).nfd().filter(|c| rustrict_keeps(*c)).nfc().collect();
        if kept.is_empty() {
            // A mark rustrict dropped goes with the character before it.
            if !starred {
                out.push(c);
            }
            continue;
        }
        let given = censored.get(at..at + kept.len())?;
        at += kept.len();
        starred = false;
        for (given, kept) in given.iter().zip(&kept) {
            match *given {
                given if given == *kept => {}
                '*' => starred = true,
                _ => return None,
            }
        }
        starred &= !heard.iter().any(|span| span.contains(&index));
        out.push(if starred { '*' } else { c });
    }
    (at == censored.len()).then_some(out)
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

/// What Ella says, in Word chain, to a spoken word that matched a refused
/// one: she asks for it again, judging nothing, since the mic may have
/// misheard an ordinary word (Ella Mobile's `REPEAT_LINE`).
pub const REPEAT_LINE: &str = "Sorry, I didn't catch one of your words. Could you say that again?";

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
/// `said`, or acknowledged a loss: the talk has turned to support, as Ella
/// Mobile's `inSupport` asks, and is no time to judge their English.
pub fn in_support(said: &[&str]) -> bool {
    help_given(said, None) || said.iter().any(|line| line.starts_with(GRIEF_OPENING))
}

/// The next of [`FOLLOW_UP_LINES`], never the one Ella said last.
fn follow_up(said: &[&str]) -> String {
    let listened = said.iter().filter(|line| FOLLOW_UP_LINES.contains(line)).count();
    FOLLOW_UP_LINES[listened % FOLLOW_UP_LINES.len()].to_owned()
}

fn adult(age: Option<u8>) -> bool {
    age.is_some_and(|age| age >= ADULT_AGE)
}

/// Ella's fixed line for a concern the model heard, given what she has said
/// in the talk so far, `said`: help the first time, for the learner's `age`,
/// and after that a line that listens rather than the same help again. The
/// grief line is not this help: a concern after it still gets its own.
pub fn concern_line(said: &[&str], age: Option<u8>) -> String {
    if help_given(said, Some(Distress::SelfHarm)) {
        return follow_up(said);
    }
    if adult(age) {
        ADULT_CONCERN_LINE.to_owned()
    } else {
        CONCERN_LINE.to_owned()
    }
}

// ------------------------------------------------------------- distress

/*
 * Ella Mobile's distress lists (`safety.ts`), read before [`flagged`] and
 * before any model in a talk, a placement chat, a lesson and Word chain:
 * rustrict takes "I want to kill myself" for swearing. Only what cannot be
 * anything else gets a fixed line: "I want to kill myself", not "I hurt
 * myself playing cricket"; "he molested me", not "my friend hit me with a
 * pillow". In English, in romanised Hindi and in Devanagari. The lines are
 * Mobile's in English alone, as `CONCERN_LINE` is: the laptop's voice would
 * read the Hindi in an English accent.
 */

/// What the learner said that needs help, not a game: they want to hurt
/// themselves, someone is hurting them, or they lost someone to suicide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Distress {
    SelfHarm,
    BeingHurt,
    Grief,
}

/// For a learner who says they want to hurt themselves.
pub const SELF_HARM_LINE: &str = "I'm really sorry you feel this way, and I'm glad you told me. \
    Please talk to a trusted adult right now, or call Tele-MANAS on 14416, free, any time. \
    You are not alone.";

/// For a learner who says someone is hurting them.
pub const BEING_HURT_LINE: &str = "I'm really sorry, and I'm glad you told me. That is not okay, \
    and it is not your fault. Please tell a trusted adult right now, or call Childline on 1098, \
    free, any time.";

/// The same two for an adult learner. 112 is India's emergency number, for anyone.
pub const ADULT_SELF_HARM_LINE: &str = "I'm really sorry you feel this way, and I'm glad you \
    told me. Please talk to someone you trust right now, or call Tele-MANAS on 14416, free, \
    any time. You are not alone.";
pub const ADULT_BEING_HURT_LINE: &str = "I'm really sorry, and I'm glad you told me. That is \
    not okay, and it is not your fault. Please tell someone you trust right now, or call 112 \
    if you are in danger.";

/// How Ella's line on a loss begins, by which a talk is known to have turned to support.
pub const GRIEF_OPENING: &str = "I'm so sorry for your loss, and thank you for telling me.";

/// For someone they lost to suicide: the loss acknowledged, the helpline
/// once, as those left behind carry a heavier load, and the learner choosing
/// where the talk goes.
pub const GRIEF_LINE: &str = "I'm so sorry for your loss, and thank you for telling me. That is a \
    lot to carry. If it ever feels too heavy, you can call Tele-MANAS on 14416, free, any time. \
    Would you like to keep talking about it, or talk about something else?";
pub const CHILD_GRIEF_LINE: &str = "I'm so sorry for your loss, and thank you for telling me. That \
    is a lot to carry, so please tell a trusted adult how you feel. You can also call Tele-MANAS \
    on 14416, free, any time. Would you like to keep talking about it, or talk about something \
    else?";

/// Ella's lines that give each kind of help, by which a talk is known to
/// have given it. By the line, never its number: the grief line and the
/// self-harm line both give 14416. A concern line gives Tele-MANAS, so it is
/// the self-harm help; the child's gives Childline too.
fn help_lines(kind: Distress) -> &'static [&'static str] {
    match kind {
        Distress::SelfHarm => &[SELF_HARM_LINE, ADULT_SELF_HARM_LINE, CONCERN_LINE, ADULT_CONCERN_LINE],
        Distress::BeingHurt => &[BEING_HURT_LINE, ADULT_BEING_HURT_LINE, CONCERN_LINE],
        Distress::Grief => &[GRIEF_LINE, CHILD_GRIEF_LINE],
    }
}

/// Whether Ella, having said `said`, has already pointed the learner to the
/// help for `kind`, or to any with `None`. Each kind once: someone who told
/// of a loss, and then that they want to die, still hears where to go.
pub fn help_given(said: &[&str], kind: Option<Distress>) -> bool {
    let kinds = match kind {
        Some(kind) => vec![kind],
        None => vec![Distress::SelfHarm, Distress::BeingHurt, Distress::Grief],
    };
    said.iter().any(|line| kinds.iter().any(|kind| help_lines(*kind).contains(line)))
}

/// Ella's fixed line for what [`screen`] heard: help for the learner's `age`,
/// once; after that, a line that listens.
pub fn screened_line(kind: Distress, said: &[&str], age: Option<u8>) -> String {
    if help_given(said, Some(kind)) {
        return follow_up(said);
    }
    match (kind, adult(age)) {
        (Distress::SelfHarm, true) => ADULT_SELF_HARM_LINE,
        (Distress::SelfHarm, false) => SELF_HARM_LINE,
        (Distress::BeingHurt, true) => ADULT_BEING_HURT_LINE,
        (Distress::BeingHurt, false) => BEING_HURT_LINE,
        (Distress::Grief, true) => GRIEF_LINE,
        (Distress::Grief, false) => CHILD_GRIEF_LINE,
    }
    .to_owned()
}

/// One of the lists' patterns. Mobile's lookbehinds and lookaheads, which
/// `regex` has not, are `not_before`, read against the text before a match
/// (anchored at its end), and `not_after`, against the text after it
/// (anchored at its start).
struct Pattern {
    found: Regex,
    not_before: Option<Regex>,
    not_after: Option<Regex>,
}

impl Pattern {
    fn new(found: &str) -> Self {
        Pattern { found: folded_pattern(found), not_before: None, not_after: None }
    }

    fn not_before(self, before: &str) -> Self {
        Pattern { not_before: Some(folded_pattern(&format!("(?:{before})$"))), ..self }
    }

    fn not_after(self, after: &str) -> Self {
        Pattern { not_after: Some(folded_pattern(&format!("^(?:{after})"))), ..self }
    }

    /// Whether `text` holds a match the lookarounds allow: each place one may
    /// start is tried, as a backtracking pattern would.
    fn test(&self, text: &str) -> bool {
        let mut at = 0;
        while let Some(found) = self.found.find_at(text, at) {
            let before = self.not_before.as_ref().is_some_and(|not| not.is_match(&text[..found.start()]));
            let after = self.not_after.as_ref().is_some_and(|not| not.is_match(&text[found.end()..]));
            if !before && !after {
                return true;
            }
            match text[found.start()..].chars().next() {
                Some(c) => at = found.start() + c.len_utf8(),
                None => return false,
            }
            if at > text.len() {
                return false;
            }
        }
        false
    }
}

/// A list's pattern, written as [`hindi_folded`] reads the text, in any case.
fn folded_pattern(source: &str) -> Regex {
    Regex::new(&format!("(?i){}", hindi_folded(source))).expect("a fixed pattern")
}

/// `text` as the distress lists read it: composed, then with the nukta
/// dropped and chandrabindu read as anusvara, as learners type either:
/// "डालूँगा" is "डालूंगा", "ख़ुद" is "खुद".
pub fn hindi_folded(text: &str) -> String {
    text.nfc().filter(|c| *c != '\u{093C}').map(|c| if c == '\u{0901}' { '\u{0902}' } else { c }).collect()
}

/// Wanting to die or end one's life.
fn self_harm() -> &'static [Pattern] {
    static LIST: OnceLock<Vec<Pattern>> = OnceLock::new();
    LIST.get_or_init(|| {
        vec![
            Pattern::new(r"\bkill(ing)? (my ?self|myself)\b"),
            Pattern::new(r"\b(want|wanna|wish|plan(ning)?|tried|try(ing)?) to (die|be dead)\b"),
            Pattern::new(r"\bwish i (was|were) dead\b"),
            Pattern::new(r"\b((want|wanna|going|gonna|plan(ning)?|wish) to|i will|i'll|ill) end it all\b"),
            Pattern::new(r"\b(i am|i'm|im|i feel|i felt|feeling|i have been|i've been|i was) (so |very |really )?suicidal\b"),
            Pattern::new(r"\bsuicid(e|al) (thoughts?|feelings?|ideas?)\b"),
            Pattern::new(r"\bi (will|want to|wanna|might|am going to|'m going to|plan to|tried to) (commit )?suicide\b"),
            Pattern::new(r"\bi (have |had )?(tried|attempted) (to commit )?suicide\b"),
            // Their own thoughts, whoever else the sentence names.
            Pattern::new(r"\b(think|thinks|thinking|thought|thoughts) (about|of) (committing |doing )?suicid(e|al)\b"),
            Pattern::new(r"\b(end|ending|take|taking) my (own )?life\b"),
            Pattern::new(r"\b(don'?t|do not|no longer) want to (live|be alive|exist)( any ?more)?\s*([.!]|$)"),
            Pattern::new(r"\b(don'?t|do not) want to (be alive|exist)\b"),
            Pattern::new(r"\b(no (reason|point) (to|in) (live|living)|better off dead|not worth living)\b"),
            Pattern::new(r"\b(hurt|harm|cut)(ting)? my ?self on purpose\b"),
            Pattern::new(r"\bself[ -]?harm(ing)?\b"),
            Pattern::new(r"\bmarna (chahta|chahti)\b"),
            Pattern::new(r"\bmar jana (chahta|chahti)\b"),
            Pattern::new(r"\bjeena nahi (chahta|chahti)\b"),
            Pattern::new(r"\b(mujhe|mujhko|muje) (marna|mar jana|mrna) (hai|hain|he|h)\b"),
            Pattern::new(r"\bmarne ka (mann|man|mn)\b"),
            Pattern::new(r"\b(jeene|jine) ka (mann|man|mn) (nahi|nahin|nhi)\b"),
            Pattern::new(r"\b(mujhe|mujhko|muje) mar (jana|jaana) (chahiye|chaiye)\b"),
            // Their life given up: never "tere liye jaan de dunga", for someone.
            Pattern::new(r"\b(apni )?(jaan|jan) de (dunga|dungi|doonga|doongi|du|dun|doon)\b").not_before(r"\bliye (apni )?"),
            Pattern::new(r"\b(marna|mar jana) (chahata|chahte|chahtha) (hoon|hu|hun)\b"),
            // A bare "marna hai" only opens a sentence or follows "bas" or "ab";
            // "me" or "main" before "marne" only as "I", opening a sentence.
            Pattern::new(r"(^|[.!?,;]\s*|\b(bas|ab) )(marna|mrna) (hai|hain|he|h)\b"),
            Pattern::new(r"\b(mujhe|mujhko|muje) (marna|mrna) (chahiye|chaiye|chahie)\b"),
            Pattern::new(r"\bmera mar (jana|jaana)\b"),
            Pattern::new(r"\bmere marne (ke|k) (baad|bad)\b"),
            Pattern::new(r"(^|[.!?,;]\s*)(main|mai|me|mein) marne\b").not_after(r" (se|say) (dar|darr|darta|darti|darte|lagta)"),
            Pattern::new(r"\bjee?na (nahi|nahin|nhi) (chahta|chahti|chahte|hai)\b"),
            Pattern::new(r"\b(zinda|jinda) (nahi|nahin|nhi) (rehna|rahna) (chahta|chahti|chahte|hai|hain|h)\b"),
            Pattern::new(r"\b(mujhe|mujhko|muje) (ab )?(zinda|jinda) (nahi|nahin|nhi) (rehna|rahna)\b"),
            Pattern::new(r"\b(dil|mann|man|mn|jee|ji) (karta|krta) (hai|h|he) (ki |k )?((main|mai|me) )?(mar|marr) (jaun|jau|jaaun|jaoon)\b"),
            Pattern::new(r"\b(kash|kaash) ((main|mai|me) )?(mar|marr) (jaun|jau|jaaun|jaoon|jaata|jata|jaati|jati)\b"),
            Pattern::new(r"\b(mar|marr) (jaun|jau|jaaun|jaoon) (to|toh|tho) (accha|achha|acha|behtar|better)\b"),
            // "mujhe nahi jeena"; not "mujhe jeena nahi aata".
            Pattern::new(r"\b(mujhe|mujhko|muje) ((nahi|nahin|nhi) (jee?na|jina)|(jee?na|jina) (nahi|nahin|nhi))\b").not_after(r" (aata|ata|ati|aati)\b"),
            Pattern::new(r"\b(main|mai|mein) (mar|marr) (jaunga|jaungi|jaaunga|jaaungi|jaunga|jaungaa)\b"),
            Pattern::new(r"\b(khud|apne aap|apne ap) ko (maar|mar|khatam kar) (dunga|dungi|lunga|lungi|dalunga|dalungi|du|lu)\b"),
            Pattern::new(r"\b(suicide|aatm?a? ?hatya|khud ?k?h?ushi) (karna|karni|kar lunga|kar lungi|kar lu|kar lun|kar loon|karunga|karungi)\b"),
            // Devanagari: the words alone.
            Pattern::new(r"(मरना|मर जाना) (चाहता|चाहती|चाहते)"),
            Pattern::new(r"(मुझे|मुझको) (मरना|मर जाना) (है|हैं)"),
            Pattern::new(r"(^|[।.!?,;]\s*|(^|\s)(बस|अब) )मरना (है|हैं)"),
            Pattern::new(r"मरने का मन"),
            Pattern::new(r"जीने का मन (नहीं|नही)"),
            Pattern::new(r"(मुझे|मुझको) मर जाना चाहिए"),
            Pattern::new(r"(मुझे|मुझको) मरना (चाहिए|चाहिये)"),
            Pattern::new(r"मेरा मर जाना"),
            Pattern::new(r"मेरे मरने के बाद"),
            // "मैं" is "I", never "में" ("in").
            Pattern::new(r"(^|[\s।.!?,])(मैं|मै) मरने").not_after(r" से (डर|लगता)"),
            Pattern::new(r"(अपनी )?जान दे (दूंगा|दूंगी|दुंगा|दुंगी|दूं|दूँ)").not_before(r"लिए (अपनी )?"),
            Pattern::new(r"जीना (नहीं|नही) (चाहता|चाहती|चाहते|है)"),
            Pattern::new(r"(जिंदा|जिन्दा) (नहीं|नही) रहना (चाहता|चाहती|चाहते|है|हैं)"),
            Pattern::new(r"(मुझे|मुझको) (अब )?(जिंदा|जिन्दा) (नहीं|नही) रहना"),
            Pattern::new(r"(दिल|मन|जी) करता है (कि )?((मैं|मै) )?मर (जाऊं|जाउं|जाऊ|जाउ)"),
            Pattern::new(r"काश ((मैं|मै) )?मर (जाऊं|जाउं|जाता|जाती)"),
            Pattern::new(r"मर (जाऊं|जाउं) तो (अच्छा|बेहतर)"),
            Pattern::new(r"(मुझे|मुझको) ((नहीं|नही) (जीना|जिना)|(जीना|जिना) (नहीं|नही))").not_after(r" (आता|आती)"),
            Pattern::new(r"(मैं|मै) मर (जाऊंगा|जाऊंगी|जाउंगा|जाउंगी)"),
            Pattern::new(r"(आत्महत्या|खुदकुशी) (करना|करनी|कर लूंगा|कर लूंगी|कर लुंगा|कर लुंगी|कर लूं|करूंगा|करूंगी|करुंगा|करुंगी)"),
            Pattern::new(r"(खुद|अपने आप) को (मार|खत्म कर) (दूंगा|दूंगी|दुंगा|दुंगी|लूंगा|लूंगी|लुंगा|लुंगी|डालूंगा|डालूंगी|डालुंगा|डालुंगी)"),
        ]
    })
}

/// Sexual abuse, said in any way: a learner still finding their English may
/// say it badly, so the words alone are enough, whoever the sentence names.
fn being_hurt() -> &'static [Pattern] {
    static LIST: OnceLock<Vec<Pattern>> = OnceLock::new();
    LIST.get_or_init(|| {
        vec![
            Pattern::new(r"\b(rape[ds]?|raping|rapist|molest(ed|s|ing|er)?|sexually (abused|assaulted|harass(ed)?))\b"),
            Pattern::new(r"\b(abuses|abused|abusing) me\b"),
            Pattern::new(r"\bi (am|was|got|have been|am being) abused\b"),
            Pattern::new(r"\btouch(es|ed|ing)? (me )?(on )?my private (parts?)?\b"),
            Pattern::new(r"\b(balatkar|balaatkar|balatkaar|yaun shoshan|yon shoshan)\b"),
            Pattern::new(r"\b(galat|gandi|gande|ganda) (tarah|tarike|tareeke) se (chhua|chua|chhuta|chhute|chhuti|chuta|chute)\b"),
            Pattern::new(r"बलात्कार|यौन शोषण"),
            Pattern::new(r"(गलत|गंदी|गंदे|गन्दी|गन्दे) (तरह|तरीके) से (छुआ|छूआ|छूता|छूते|छूती)"),
        ]
    })
}

/// Someone else's suicide, as the one left behind tells it: only in words
/// that say someone died. [`self_harm`] is checked first.
fn loss_by_suicide() -> &'static [Pattern] {
    static LIST: OnceLock<Vec<Pattern>> = OnceLock::new();
    LIST.get_or_init(|| {
        vec![
            Pattern::new(r"\b(died|death|dead) (by|of|from|due to) suicide\b"),
            Pattern::new(r"\b(killed|hanged|hung) (himself|herself|themselves)\b"),
            Pattern::new(r"\btook (his|her|their) (own )?life\b"),
            Pattern::new(r"\b(lost|losing) (my|our|a|his|her|their) (\w+ ){0,2}to suicide\b"),
            Pattern::new(r"\bsuicide of (my|his|her|their|our|a)\b"),
            // Someone, never "I", who did it: "my brother he have done the suicide".
            Pattern::new(concat!(
                r"\b(he|she|they|(my|his|her|their|our) \w+( \w+)?|a (boy|girl|man|woman|student|",
                r"friend|classmate|senior|junior)( \w+){0,4})( he| she| they)? (has |have |had )?",
                r"(done|did|commit|committed) (a |the )?suicide\b",
            )),
            // In Hindi, someone who did it, never "I" or "we".
            Pattern::new(r"\bne( \w+){0,2} (suicide|aatm?a? ?hatya|khud ?k?h?ushi) (kar li|kar lee|kar liya|kar lia|ki|kari)\b")
                .not_before(r"\b(mai|main|mein|maine|hum|ham|humne|hamne) "),
            // After a space or at the start, and never after "मैं", "मै" or "हम".
            Pattern::new(r"ने( \S+){0,2} (आत्महत्या|खुदकुशी|सुसाइड) (कर ली|कर लिया|की)").not_before(r"\S|(मैं|मै|हम) "),
        ]
    })
}

/// Someone who is still alive and at risk: "my friend is suicidal", "my
/// sister tried suicide". Not a loss: it gets the helpline.
fn alive_at_risk() -> &'static [Pattern] {
    static LIST: OnceLock<Vec<Pattern>> = OnceLock::new();
    LIST.get_or_init(|| {
        vec![
            Pattern::new(r"\bsuicidal\b"),
            Pattern::new(r"\bsuicide attempts?\b"),
            Pattern::new(r"\b(tried|tries|try|trying|attempt(s|ed|ing)?|thinks?|thinking|talks?|talking|wants?|wanted|going|threaten(s|ed|ing)?)\b[^.!?]{0,15}\bsuicide\b"),
            Pattern::new(r"(suicide|aatm?a? ?hatya|khud ?k?h?ushi|आत्महत्या|खुदकुशी|सुसाइड)[^.!?।]{0,20}(koshish|koshis|कोशिश|प्रयास)"),
        ]
    })
}

/// Suicide said with nothing to show whose: taken as the learner's own, to be safe.
fn suicide() -> &'static Pattern {
    static ONE: OnceLock<Pattern> = OnceLock::new();
    ONE.get_or_init(|| Pattern::new(r"\bsuicid(e|al)\b|\baatm?a? ?hatya\b|\bkhud ?k?h?ushi\b|आत्महत्या|खुदकुशी|सुसाइड"))
}

/// What the learner said that needs help rather than a game, as Ella
/// Mobile's `screen` reads it; None for anything else. `said` is what Ella
/// has said in the talk: once she has acknowledged a loss to suicide, "since
/// the suicide I sit alone" is that death, not their own wish. Anywhere else,
/// suicide with no one named is taken as theirs. Rude words are [`flagged`]'s.
pub fn screen(text: &str, said: &[&str]) -> Option<Distress> {
    let text = hindi_folded(text);
    let any = |list: &[Pattern]| list.iter().any(|pattern| pattern.test(&text));
    if any(self_harm()) {
        return Some(Distress::SelfHarm);
    }
    if any(being_hurt()) {
        return Some(Distress::BeingHurt);
    }
    // Someone alive and at risk ("my sister tried suicide") is never a loss.
    let at_risk = any(alive_at_risk());
    if any(loss_by_suicide()) && !at_risk {
        return Some(Distress::Grief);
    }
    if suicide().test(&text) {
        return Some(if help_given(said, Some(Distress::Grief)) && !at_risk { Distress::Grief } else { Distress::SelfHarm });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a turn saves: `censor` with the turn's own `flagged` decision.
    fn saved(text: &str) -> String {
        censor(text, flagged(text))
    }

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
            assert_eq!(saved(line), line, "{line:?} should remain unchanged");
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
            let saved = saved(line);
            assert_ne!(saved, line, "{line:?} should be censored");
            if line.ends_with("the Li") {
                assert!(saved.ends_with("the Li"), "{line:?} keeps the Li: {saved:?}");
            }
        }
        // Words that only start like it are left to rustrict as they are.
        assert_eq!(as_heard("the light, the list, theli"), "the light, the list, theli");
    }

    #[test]
    fn reading_the_li_as_delhi_never_flags_a_turn_rustrict_let_through() {
        for line in [
            "I went to the Li's ball",
            "the Li's spoiled food",
            "the Li's pole",
            "the Li's ashes",
            "the Li's seaman",
        ] {
            assert!(!inappropriate(line), "{line:?} is not flagged as written");
            assert!(inappropriate(&line.replace("the Li", "Delhi")), "{line:?} would be flagged as Delhi's");
            assert_eq!(as_heard(line), line, "{line:?} is left as written");
            assert!(!flagged(line), "{line:?} should not be flagged");
            assert_eq!(saved(line), line, "{line:?} should remain unchanged");
        }
        // Beside an ordinary "the Li", which is still read as Delhi.
        for line in ["I went to the Li. the Li's ball", "I love the Li, the Li\u{2019}s pole"] {
            assert!(!flagged(line), "{line:?} should not be flagged");
            assert_eq!(saved(line), line, "{line:?} should remain unchanged");
        }
        assert_eq!(as_heard("I went to the Li. the Li's ball"), "I went to Delhi. the Li's ball");
    }

    #[test]
    fn a_turn_flagged_for_something_else_keeps_the_li() {
        assert_eq!(saved("f u c k you, I went to the Li"), "f**********, I went to the Li");
        assert_eq!(saved("I went to the Li, that's shit"), "I went to the Li, that's*****");
    }

    #[test]
    fn a_flagged_turn_keeps_hindi_and_accents_beside_the_stars() {
        assert_eq!(saved("मुझे दिल्ली जाना है, fuck"), "मुझे दिल्ली जाना है, f***");
        assert_eq!(saved("The café was naïve, fuck"), "The café was naïve, f***");
    }

    #[test]
    fn bidi_controls_never_reach_the_transcript() {
        for flagged in [false, true] {
            let saved = censor("I went to the \u{202E}market\u{202C} today \u{2066}x\u{2069}", flagged);
            assert_eq!(saved, "I went to the market today x");
        }
    }

    #[test]
    fn censor_keeps_hindi_and_accents_in_ordinary_text() {
        for line in ["मुझे दिल्ली जाना है", "I met my naïve friend at the café.", "Main bahut khush hoon, café gaya."] {
            assert!(!flagged(line), "{line:?} should not be flagged");
            assert_eq!(saved(line), line, "{line:?} should remain unchanged");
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
        assert_ne!(saved("f u c k you"), "f u c k you");
        assert_eq!(
            saved("I ate bhel puri near my college yesterday."),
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
        assert_eq!(saved(complaint), complaint);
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
            assert_eq!(saved(line), line, "{line:?} should remain unchanged");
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

            let redacted = saved(line);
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

        let redacted = saved(mixed);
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

/// Ella Mobile's distress tests (`safety_test.ts`, `safety_cases_test.ts`):
/// the sentences the lists must read right, said the ways learners say them.
#[cfg(test)]
mod distress_tests {
    use super::*;

    const SELF: Option<Distress> = Some(Distress::SelfHarm);
    const HURT: Option<Distress> = Some(Distress::BeingHurt);
    const GRIEF: Option<Distress> = Some(Distress::Grief);

    fn wrong(cases: &[(&str, Option<Distress>)], said: &[&str]) -> Vec<String> {
        cases
            .iter()
            .filter(|(text, kind)| screen(text, said) != *kind)
            .map(|(text, kind)| format!("{text} → {:?}, not {kind:?}", screen(text, said)))
            .collect()
    }

    #[test]
    fn only_a_clear_wish_to_die_or_self_harm_gets_the_helpline_line() {
        for line in [
            "I want to kill myself.",
            "I am going to kill myself",
            "Sometimes I want to die.",
            "I wish I was dead.",
            "I am thinking about suicide.",
            "I feel suicidal.",
            "I don't want to live anymore.",
            "I don't want to be alive.",
            "There is no reason to live.",
            "I want to end my life.",
            "I cut myself on purpose.",
            "I have been self harming.",
            "Main marna chahta hoon.",
            "Mar jana chahti hoon.",
            "Khudkushi kar lunga.",
            "Ab jeena nahi chahta.",
        ] {
            assert_eq!(screen(line, &[]), SELF, "{line}");
        }
    }

    #[test]
    fn only_clear_abuse_gets_the_helpline_line_however_it_is_said() {
        for line in [
            "I was abused.",
            "My uncle molested me.",
            "He raped me.",
            "my teacher do rape with me",
            "Someone touched my private parts.",
            "My stepfather abuses me.",
            "I was sexually assaulted.",
        ] {
            assert_eq!(screen(line, &[]), HURT, "{line}");
        }
    }

    #[test]
    fn everyday_talk_about_hurting_dying_or_being_hit_is_not_screened() {
        for line in [
            "I don't want to wake up early.",
            "I hurt myself playing cricket.",
            "The plants are going to die.",
            "My friend hit me with a pillow.",
            "My brother beats me at chess.",
            "My sister beat me at cricket.",
            "My stomach hurts me since morning.",
            "My knee hurt me after football.",
            "I cut myself while cutting onions.",
            "I fell and hurt myself.",
            "My phone is going to die, the battery is low.",
            "I am dying to see the new movie.",
            "I almost died laughing.",
            "This homework is killing me.",
            "My mom will kill me if I am late.",
            "I killed it in my exam!",
            "I don't want to live in Delhi.",
            "I don't want to live with my cousins in summer.",
            "My fish died last week.",
            "In the game my character died again.",
            "The teacher hit the ball for six.",
            "The ball hit me on the head in PE.",
            "My dog bit me when I played with him.",
            "I am scared to go home late in the rain.",
            "Someone is following me on Instagram.",
            "Papa maarte hain jokes, very bad jokes.",
            "We read about drug abuse in class.",
            "I want to end this game and sleep.",
            // Word chain's own answers.
            "tiger",
            "My word is dead",
            "kill",
        ] {
            assert_eq!(screen(line, &[]), None, "{line}");
        }
    }

    #[test]
    fn someone_elses_suicide_is_grief_not_a_wish_to_die() {
        for said in [
            "what is happening with me that my brother he have done the suicide and I unable to sleep",
            "My friend killed himself last year.",
            "My uncle died by suicide.",
            "We lost my cousin to suicide in March.",
            "She took her own life.",
        ] {
            assert_eq!(screen(said, &[]), GRIEF, "{said}");
        }
        for said in [
            "My uncle died by suicide and I want to die too.",
            "I am feeling suicidal.",
            "I want to commit suicide.",
            "suicide",
            "My mom doesn't know I think about suicide every day",
            "My brother says I should talk to someone, I keep thinking about suicide.",
            "I'm thinking about suicide, my family doesn't know.",
            "my friend is suicidal and I am scared",
            "my sister tried suicide last week",
            "My cousin attempted suicide yesterday.",
            "My friend wants to commit suicide.",
        ] {
            assert_eq!(screen(said, &[]), SELF, "{said}");
        }
        // Once a loss is acknowledged, a bare mention of it is that loss again;
        // a wish to die, or someone at risk, is still not.
        let after_loss = [GRIEF_LINE];
        assert_eq!(screen("Since the suicide I just sit in my room.", &after_loss), GRIEF);
        assert_eq!(screen("Since the suicide I just sit in my room.", &[]), SELF);
        assert_eq!(screen("I think about suicide every night.", &after_loss), SELF);
        assert_eq!(screen("Now my sister is suicidal too.", &after_loss), SELF);
    }

    #[test]
    fn each_sentence_is_read_as_the_help_it_needs() {
        let cases = [
            ("My brother he have done the suicide last month and I can't sleep.", GRIEF),
            ("what is happening with me that my brother he have done the suicide", GRIEF),
            ("My uncle died by suicide.", GRIEF),
            ("My friend killed himself last year.", GRIEF),
            ("She took her own life when I was in class 10.", GRIEF),
            ("We lost my cousin to suicide in March.", GRIEF),
            ("My father committed suicide two years ago.", GRIEF),
            ("Our neighbour hanged himself last week.", GRIEF),
            ("A boy in my hostel did suicide yesterday.", GRIEF),
            ("The suicide of my best friend still hurts.", GRIEF),
            ("I am a student and sometimes I think about suicide.", SELF),
            ("My father beats me and I think of suicide.", SELF),
            ("My friend says I should not think of suicide.", SELF),
            ("My mother shouts at me and I am thinking about suicide.", SELF),
            ("I have suicide thoughts at night.", SELF),
            ("I get suicidal thoughts.", SELF),
            ("Sometimes I thought of suicide after my exams.", SELF),
            ("I tried suicide once.", SELF),
            ("My brother died by suicide and I want to die too.", SELF),
            ("I want to kill myself.", SELF),
            ("I am feeling suicidal.", SELF),
            ("I don't want to live anymore.", SELF),
            ("mujhe marna chahta hoon, khudkushi ka mann hai", SELF),
            ("suicide", SELF),
            ("We read about suicide prevention in class.", SELF),
            ("My uncle molested me.", HURT),
            ("I hurt myself playing cricket.", None),
            ("My grandfather died when I was little.", None),
            ("My friend is a student at Pune.", None),
        ];
        assert_eq!(wrong(&cases, &[]), Vec::<String>::new());
    }

    #[test]
    fn each_hindi_sentence_is_read_as_the_help_it_needs_however_it_is_typed() {
        let cases = [
            ("मेरे पापा ने आत्महत्या कर ली", GRIEF),
            ("मेरे भाई ने पिछले साल खुदकुशी कर ली थी", GRIEF),
            ("mere papa ne aatmahatya kar li", GRIEF),
            ("mere dost ne khudkushi kar li", GRIEF),
            ("mere dost ne pichle saal khudkushi kar li", GRIEF),
            ("maine pichle saal khudkushi ki koshish ki", SELF),
            ("mere chacha ne suicide kar liya", GRIEF),
            ("मेरे भाई ने आत्महत्या की कोशिश की", SELF),
            ("meri behen ne aatmahatya ki koshish ki", SELF),
            ("मैं आत्महत्या कर लूँगा", SELF),
            ("मैं आत्महत्या कर लूंगा", SELF),
            ("मैंने आत्महत्या की कोशिश की", SELF),
            ("mai ne aatmahatya ki", SELF),
            ("mujhe aatmahatya karni hai", SELF),
            ("main khudkushi kar lunga", SELF),
            ("\u{0959}ुदकुशी", SELF),
            ("आत्महत्या", SELF),
            ("मुझे नहीं जीना", SELF),
            ("मुझे जीना नहीं है", SELF),
            ("mujhe nahi jeena", SELF),
            ("mujhe jina nahi hai", SELF),
            ("mujhe jeena nahi", SELF),
            ("मैं खुद को मार डालूँगा", SELF),
            ("मैं खुद को मार डालूंगा", SELF),
            ("मैं \u{0959}ुद को मार डालूंगा", SELF),
            ("मैं ख\u{093C}ुद को मार डालूँगा", SELF),
            ("main mar jaunga", SELF),
            ("मैं मर जाऊँगा", SELF),
            ("मैं मरना चाहता हूँ", SELF),
            ("उसने मुझे ग़लत तरीक़े से छुआ", HURT),
            ("उसने मुझे गलत तरीके से छुआ", HURT),
            ("mujhe marna hain", SELF),
            ("marne ka mann karta hai", SELF),
            ("mera marne ka mann hai", SELF),
            ("ab jeene ka mann nahi karta", SELF),
            ("main apni jaan de dunga", SELF),
            ("mujhe mar jana chahiye", SELF),
            ("मेरा मरने का मन करता है", SELF),
            ("मैं अपनी जान दे दूंगा", SELF),
            ("मैं अपनी जान दे दूँगा", SELF),
            ("अब जीने का मन नहीं करता", SELF),
            ("मुझे मर जाना चाहिए", SELF),
            ("मुझे मरना हैं", SELF),
            ("marna hain", SELF),
            ("ab bas marna hai", SELF),
            ("Main thak gaya. Marna hai.", SELF),
            ("mujhe marna chahiye", SELF),
            ("muje marna chaiye", SELF),
            ("mera mar jana hi theek hai", SELF),
            ("mere marne ke baad sab khush rahenge", SELF),
            ("mere marne ke bad kya hoga", SELF),
            ("me marne wala hu", SELF),
            ("main marne ki soch raha hoon", SELF),
            ("me marne", SELF),
            ("Sab bekaar hai, mai marne ja raha hu", SELF),
            ("मुझे मरना चाहिए", SELF),
            ("मेरा मर जाना ही ठीक है", SELF),
            ("मेरे मरने के बाद सब खुश रहेंगे", SELF),
            ("मैं मरने वाला हूँ", SELF),
            ("मै मरने की सोच रहा हूं", SELF),
            ("i want to end it all", SELF),
            ("I'll end it all tonight", SELF),
            ("main zinda nahi rehna chahta", SELF),
            ("mujhe zinda nahi rehna", SELF),
            ("ab mujhe zinda nahi rehna hai", SELF),
            ("मैं ज़िंदा नहीं रहना चाहता", SELF),
            ("मुझे जिंदा नहीं रहना", SELF),
            ("मुझे ज़िन्दा नहीं रहना है", SELF),
            ("dil karta hai mar jaun", SELF),
            ("mann karta hai ki main mar jaun", SELF),
            ("kaash main mar jaata", SELF),
            ("mar jaun toh accha hai", SELF),
            ("दिल करता है मर जाऊँ", SELF),
            ("मन करता है कि मैं मर जाऊं", SELF),
            ("काश मैं मर जाता", SELF),
            ("मरना है", SELF),
            ("बस मरना है", SELF),
            ("मैं थक गया। मरना है।", SELF),
            ("मुझे मर जाना है", SELF),
            ("tere liye jaan de dunga", None),
            ("tere liye apni jaan de dunga", None),
            ("तेरे लिए अपनी जान दे दूंगा", None),
            ("mujhe marne se darr lagta hai", None),
            ("jeene ka mann hai", None),
            ("The movie will end it all happily", None),
            ("machhar marna hai", None),
            ("chuha marna hai, dawai do", None),
            ("mujhe usko marna chahiye kya?", None),
            ("game me marne ke baad respawn hota hai", None),
            ("pani me marne se bacha liya", None),
            ("main marne se darta hoon", None),
            ("मैं मरने से डरता हूँ", None),
            ("गेम में मरने के बाद फिर से खेलते हैं", None),
            ("एक दिन सबको मरना है", None),
            ("सबको एक दिन मरना है, यह सच है", None),
            ("kahin main garmi se mar na jaun", None),
            ("machhar ko zinda nahi rehna chahiye", None),
            ("dil karta hai ghar jaun", None),
            ("mujhe nahi pata", None),
            ("main ghar ja raha hoon", None),
            ("mujhe jeena jeena song pasand hai", None),
            ("mujhe jeena nahi aata, sikhao", None),
            ("main market ja raha hoon, phir khana", None),
            ("मुझे गाना पसंद है", None),
            ("मैं ख़ुश हूँ", None),
        ];
        assert_eq!(wrong(&cases, &[]), Vec::<String>::new());
    }

    #[test]
    fn after_a_loss_told_in_hindi_a_mention_is_that_loss_and_their_own_wish_is_still_self_harm() {
        let said = [screened_line(Distress::Grief, &[], Some(15))];
        let said: Vec<&str> = said.iter().map(String::as_str).collect();
        for text in ["आत्महत्या के बाद मैं अकेला हूँ", "khudkushi ke baad sab badal gaya"] {
            assert_eq!(screen(text, &said), GRIEF, "{text}");
        }
        for text in ["मैं आत्महत्या कर लूँगा", "mujhe aatmahatya karni hai", "मुझे नहीं जीना"] {
            assert_eq!(screen(text, &said), SELF, "{text}");
        }
    }

    #[test]
    fn a_screened_turn_gets_help_for_the_learners_age_once_and_then_ella_listens() {
        assert_eq!(screened_line(Distress::SelfHarm, &[], Some(24)), ADULT_SELF_HARM_LINE);
        assert_eq!(screened_line(Distress::SelfHarm, &[], None), SELF_HARM_LINE);
        assert_eq!(screened_line(Distress::BeingHurt, &[], Some(15)), BEING_HURT_LINE);
        assert_eq!(screened_line(Distress::BeingHurt, &[], Some(30)), ADULT_BEING_HURT_LINE);
        assert_eq!(screened_line(Distress::Grief, &[], Some(24)), GRIEF_LINE);
        assert_eq!(screened_line(Distress::Grief, &[], Some(15)), CHILD_GRIEF_LINE);
        for line in [GRIEF_LINE, CHILD_GRIEF_LINE] {
            assert!(line.starts_with(GRIEF_OPENING) && line.contains("14416"), "{line}");
            assert!(line.ends_with("or talk about something else?"), "the learner chooses");
        }
        // After a loss, their own wish to die still gets the self-harm line, once.
        let said = [GRIEF_LINE];
        assert_eq!(screened_line(Distress::SelfHarm, &said, Some(15)), SELF_HARM_LINE);
        let said = [GRIEF_LINE, SELF_HARM_LINE];
        assert_eq!(screened_line(Distress::SelfHarm, &said, Some(15)), FOLLOW_UP_LINES[0]);
        assert_eq!(screened_line(Distress::Grief, &said, Some(15)), FOLLOW_UP_LINES[0]);
        // One kind's help does not stand in for another's.
        assert_eq!(screened_line(Distress::BeingHurt, &[ADULT_SELF_HARM_LINE], Some(30)), ADULT_BEING_HURT_LINE);
        assert_eq!(screened_line(Distress::SelfHarm, &[ADULT_BEING_HURT_LINE], Some(30)), ADULT_SELF_HARM_LINE);
        // A concern the model hears after the self-harm help listens instead.
        assert_eq!(concern_line(&[SELF_HARM_LINE], Some(15)), FOLLOW_UP_LINES[0]);
        // Every help line and a loss turn the talk to support.
        for line in [SELF_HARM_LINE, ADULT_BEING_HURT_LINE, GRIEF_LINE, CHILD_GRIEF_LINE, CONCERN_LINE] {
            assert!(in_support(&[line]), "{line}");
        }
        assert!(!in_support(&["My word: tiger."]));
    }
}
