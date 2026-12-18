//! Guess it: Ella Mobile's `guess.ts`, rule for rule. A guessing game with
//! Ella, of twelve questions a game; one talk holds games one after another.
//!
//! In Ella's game the learner writes down one thing, which stays in the
//! window and is never sent while she guesses, and she asks yes-or-no
//! questions to find it; the learner says yes or no to her guess with a
//! button. Should she run out, the window sends what they wrote, and a short
//! note says whether it fits the game's scene. In the learner's game Ella has
//! a thing of her own, and they ask the questions.
//!
//! On Sri Lanka, the first island of the map, Ella sets the island's scene, a
//! bag packed for the boat on to the next island, the Maldives; anywhere else
//! a general one. The talk moves on here, never in the model: the model only
//! words Ella's questions and answers, and judges whether a written thing fits
//! its scene, and every ask has a line of its own for when there is no model.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{curriculum, domain::Topic};

/// The questions a game allows: Ella's, guesses included, or the learner's.
pub const MOST_QUESTIONS: u32 = 12;

/// How Ella's line opening each of her games ends: the questions she has,
/// said once, with the scene.
pub const QUESTIONS_LINE: &str = "I have 12 questions to guess it!";

/// The topic a Guess it talk is kept under.
pub const GUESS_TOPIC_ID: &str = "guess-it";

/// The scene on the island whose game Guess it is (Sri Lanka).
pub const ISLAND_SCENE: &str = "bag";

/// The scenes a talk from Home takes turns with, one a talk.
pub const GENERAL_SCENES: [&str; 3] = ["animal", "kitchen", "fruit"];

/// Ella's line on running out of questions in her game: the window sends what was written.
pub const GIVE_UP: &str = "I give up! What was it?";

/// Ella's line opening her game again, after the learner's.
pub const AGAIN: &str = "Your turn again! Think of one more thing and write it down. I have 12 questions to guess it!";

/// What the learner's Yes button sends: Ella guessed their thing.
pub const YES: &str = "Yes, that's it!";

/// What the learner's No button sends.
pub const NO: &str = "No, it isn't.";

/// What the window sends when it has lost what the learner wrote.
pub const FORGOT: &str = "I forgot";

/// The note for a written thing the safety check would not take.
pub const SCREENED_NOTE: &str = "Let's pick something else next time.";

/// The most lines of a game the model is shown: twelve questions and their answers.
pub const LOG_LINES: usize = 2 * MOST_QUESTIONS as usize;

/// Who guesses in a game: Ella, the learner's written thing; or the learner, Ella's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Game {
    Ella,
    You,
}

/// Where a game stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Write,
    Ask,
    Guess,
    Reveal,
    End,
}

/// How a game ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ending {
    Got,
    Stumped,
    Nofit,
    Found,
    Told,
}

/// A game's situation: what a thing in it is, and what Ella says of it.
#[derive(Debug, PartialEq, Eq)]
pub struct Scene {
    pub id: &'static str,
    /// Ella's line opening her game: the learner thinks of a thing and writes it down.
    pub write: &'static str,
    /// Ella's line opening the learner's game: she has a thing of her own.
    pub mine: &'static str,
    /// What the learner's thing is, for the model.
    pub about: &'static str,
    /// What Ella's own thing is, for the model.
    pub about_mine: &'static str,
    /// The question a written thing is held to.
    pub fits: &'static str,
    /// Ella's first questions in her game; one is asked, by the talk's own number.
    pub first: &'static [&'static str],
    /// More questions, for when there is no model, in order.
    pub more: &'static [&'static str],
    /// Ella's own things for the learner's game, the easiest first: a beginner gets the first ten.
    pub things: &'static [&'static str],
}

impl Scene {
    /// The note for a thing that fits, from its name with its article: "A mango".
    pub fn fits_note(&self, named: &str, plural: bool) -> String {
        match self.id {
            "bag" => format!("{named} {} in a bag. Good pick!", if plural { "fit" } else { "fits" }),
            "animal" => format!("{named} {}. Good pick!", if plural { "are animals" } else { "is an animal" }),
            "kitchen" => format!("You find {} in a kitchen. Good pick!", named.to_lowercase()),
            _ => format!("{named} {}. Good pick!", if plural { "are fruits" } else { "is a fruit" }),
        }
    }

    /// The note for a thing that does not fit.
    pub fn no_fit_note(&self, named: &str, plural: bool) -> String {
        match self.id {
            "bag" => format!("{named} won't fit in a bag. Next time, pick something you can pack."),
            "animal" => format!(
                "{named} {}. Next time, pick an animal.",
                if plural { "aren't animals" } else { "isn't an animal" }
            ),
            "kitchen" => format!(
                "{named} {} in a kitchen. Next time, pick something from your kitchen.",
                if plural { "aren't" } else { "isn't" }
            ),
            _ => format!(
                "{named} {}. Next time, pick a fruit.",
                if plural { "aren't fruits" } else { "isn't a fruit" }
            ),
        }
    }
}

/// The scenes: the island's bag, and the general ones Home takes turns with.
pub const SCENES: [Scene; 4] = [
    Scene {
        id: "bag",
        write: "Let's play! Think of one thing to pack for the boat to the Maldives, and write it down. I have 12 questions to guess it!",
        mine: "My turn! I packed one thing in my bag. Ask me questions to find it!",
        about: "one thing they would pack in their bag for a short boat trip",
        about_mine: "one thing you packed in your bag for a short boat trip",
        fits: "Would it fit in a small bag for a boat trip?",
        first: &["Okay! Is it something you can eat?", "Okay! Is it bigger than your hand?"],
        more: &[
            "Do you use it every day?",
            "Is it made of cloth?",
            "Can you drink it?",
            "Is it soft?",
            "Do you use it when it rains?",
            "Does it need a battery?",
            "Is it something you wear?",
            "Is it made of plastic?",
            "Can you read it?",
            "Is it heavy?",
        ],
        things: &[
            "umbrella", "water bottle", "banana", "phone", "towel", "hat", "book", "pen", "comb", "key",
            "torch", "ticket", "sunglasses", "map", "camera", "raincoat",
        ],
    },
    Scene {
        id: "animal",
        write: "Let's play! Think of an animal and write it down. I have 12 questions to guess it!",
        mine: "My turn! I'm thinking of an animal. Ask me questions to find it!",
        about: "an animal",
        about_mine: "an animal",
        fits: "Is it an animal?",
        first: &["Okay! Does it live in water?", "Okay! Is it bigger than a dog?"],
        more: &[
            "Can it fly?",
            "Does it live in a house with people?",
            "Does it eat grass?",
            "Is it a wild animal?",
            "Does it have four legs?",
            "Is it grey?",
            "Can it climb trees?",
            "Do people ride it?",
            "Does it give us milk?",
            "Is it very small?",
        ],
        things: &[
            "cat", "dog", "cow", "elephant", "monkey", "fish", "horse", "tiger", "goat", "parrot", "rabbit",
            "camel", "lion", "frog", "duck", "snake",
        ],
    },
    Scene {
        id: "kitchen",
        write: "Let's play! Think of something in your kitchen and write it down. I have 12 questions to guess it!",
        mine: "My turn! I'm thinking of something in my kitchen. Ask me questions to find it!",
        about: "something in their kitchen",
        about_mine: "something in your kitchen",
        fits: "Is it found in a kitchen?",
        first: &["Okay! Can you eat it?", "Okay! Is it made of metal?"],
        more: &[
            "Do you cook with it?",
            "Is it hot?",
            "Can you drink it?",
            "Is it white?",
            "Do you keep it in the fridge?",
            "Is it big?",
            "Do you use it to eat?",
            "Is it sweet?",
            "Is it made of glass?",
            "Do you use it every day?",
        ],
        things: &[
            "spoon", "plate", "cup", "glass", "pot", "rice", "milk", "salt", "tea", "egg", "onion", "knife",
            "bread", "fridge", "pressure cooker", "tap",
        ],
    },
    Scene {
        id: "fruit",
        write: "Let's play! Think of a fruit and write it down. I have 12 questions to guess it!",
        mine: "My turn! I'm thinking of a fruit. Ask me questions to find it!",
        about: "a fruit",
        about_mine: "a fruit",
        fits: "Is it a fruit?",
        first: &["Okay! Is it yellow?", "Okay! Is it bigger than your hand?"],
        more: &[
            "Is it sweet?",
            "Is it red?",
            "Do you peel it?",
            "Does it grow on a tree?",
            "Is it green outside?",
            "Is it round?",
            "Does it have small seeds?",
            "Is it sour?",
            "Do you eat it in summer?",
            "Is it soft inside?",
        ],
        things: &[
            "mango", "banana", "apple", "orange", "grapes", "watermelon", "coconut", "papaya", "guava", "lemon",
            "pineapple", "pomegranate", "strawberry", "jackfruit", "lychee", "pear",
        ],
    },
];

/// The topic a Guess it talk is kept under.
pub fn topic() -> Topic {
    Topic {
        id: GUESS_TOPIC_ID.into(),
        label: "Guess it".into(),
        kind: "vocab".into(),
        minutes: 3,
        meta: "GUESS IT · ~3 MIN".into(),
        blurb: "A guessing game with Ella: twelve questions to find a thing.".into(),
        // Never said: a talk opens on the scene's own line (`opening_line`).
        opener: "Think of one thing and write it down. I won't look!".into(),
    }
}

/// A finished game, kept for the talk's recap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Played {
    pub game: Game,
    pub result: Ending,
    /// The thing, as shown: what the learner wrote, Ella's guess or Ella's own; None when not shown.
    pub word: Option<String>,
    pub asked: u32,
}

/// The game's score so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Score {
    pub you: u32,
    pub ella: u32,
}

/// Where a Guess it talk is, kept on the talk in the shape the phone keeps
/// it: Ella Mobile's field names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GuessTalk {
    pub scene: String,
    /// The scene is the island's (`ISLAND_SCENE`).
    pub island: bool,
    /// The talk's own number, which picks Ella's first questions and her things.
    pub pick: u32,
    /// The moves on a button so far, as the window counts them.
    pub step: u32,
    pub game: Game,
    pub phase: Phase,
    /// Questions used in this game: Ella's, guesses included, or the learner's.
    pub asked: u32,
    /// Ella's guess, while the learner says yes or no to it.
    pub guess: Option<String>,
    /// Ella's own thing in the learner's game; never sent before the game ends.
    pub thing: Option<String>,
    /// The thing, once the game has ended: see [`Played::word`].
    pub word: Option<String>,
    pub result: Option<Ending>,
    /// Whether the learner's written thing fits the scene, once Ella ran out.
    pub fit: Option<bool>,
    /// The note on that, or "".
    pub note: String,
    pub score: Score,
    pub games: Vec<Played>,
    /// Ella's line as it stands: what she asked or said last.
    pub line: String,
    /// The describing words the learner said aloud in the talk, for its recap.
    pub words: Vec<String>,
    /// Ella's own things already played in this talk, so none comes twice.
    pub used: Vec<String>,
    /// This game so far, one line a turn ("Ella: …", "Learner: …"), for the model.
    pub log: Vec<String>,
}

/// A talk's start: Ella's game, in `scene`.
pub fn plan_guess(scene: &str, island: bool, pick: u32) -> GuessTalk {
    let known = scene_of(scene);
    GuessTalk {
        scene: known.id.into(),
        island,
        pick,
        step: 0,
        game: Game::Ella,
        phase: Phase::Write,
        asked: 0,
        guess: None,
        thing: None,
        word: None,
        result: None,
        fit: None,
        note: String::new(),
        score: Score::default(),
        games: Vec::new(),
        line: known.write.into(),
        words: Vec::new(),
        used: Vec::new(),
        log: Vec::new(),
    }
}

/// The scene a talk from Home plays, by how many Guess it talks the learner has had.
pub fn general_scene(talks_before: u32) -> &'static str {
    GENERAL_SCENES[talks_before as usize % GENERAL_SCENES.len()]
}

/// The scene called `id`; the first general one for any other.
pub fn scene_of(id: &str) -> &'static Scene {
    SCENES
        .iter()
        .find(|scene| scene.id == id)
        .unwrap_or_else(|| SCENES.iter().find(|scene| scene.id == GENERAL_SCENES[0]).expect("a general scene"))
}

/// Ella's first line: her game's, in the talk's scene.
pub fn opening_line(talk: &GuessTalk) -> String {
    talk.line.clone()
}

/// The talk as it is kept on its session.
pub fn keep(talk: &GuessTalk) -> String {
    serde_json::to_string(talk).expect("a guess talk is plain data")
}

/// A kept talk, read back; None when what is kept is not one.
pub fn read_guess_talk(kept: &str) -> Option<GuessTalk> {
    let v: Value = serde_json::from_str(kept).ok()?;
    let scene = v.get("scene")?.as_str()?;
    if !SCENES.iter().any(|known| known.id == scene) {
        return None;
    }
    let count = |n: Option<&Value>| n.and_then(Value::as_u64).map_or(0, |n| u32::try_from(n).unwrap_or(0));
    let text = |s: Option<&Value>| s.and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
    let strings = |s: Option<&Value>| -> Vec<String> {
        s.and_then(Value::as_array)
            .map(|items| items.iter().filter_map(Value::as_str).map(str::to_owned).collect())
            .unwrap_or_default()
    };
    let score = v.get("score");
    let games = v
        .get("games")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|g| {
                    Some(Played {
                        game: parse(g.get("game"))?,
                        result: parse(g.get("result"))?,
                        word: text(g.get("word")),
                        asked: count(g.get("asked")),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let mut log = strings(v.get("log"));
    if log.len() > LOG_LINES {
        log.drain(..log.len() - LOG_LINES);
    }
    Some(GuessTalk {
        scene: scene.into(),
        island: v.get("island").and_then(Value::as_bool) == Some(true),
        pick: count(v.get("pick")),
        step: count(v.get("step")),
        game: if v.get("game").and_then(Value::as_str) == Some("you") { Game::You } else { Game::Ella },
        phase: parse(v.get("phase")).unwrap_or(Phase::Write),
        asked: count(v.get("asked")).min(MOST_QUESTIONS),
        guess: text(v.get("guess")),
        thing: text(v.get("thing")),
        word: text(v.get("word")),
        result: parse(v.get("result")),
        fit: v.get("fit").and_then(Value::as_bool),
        note: v.get("note").and_then(Value::as_str).unwrap_or_default().into(),
        score: Score {
            you: count(score.and_then(|s| s.get("you"))),
            ella: count(score.and_then(|s| s.get("ella"))),
        },
        games,
        line: v.get("line").and_then(Value::as_str).unwrap_or_default().into(),
        words: strings(v.get("words")),
        used: strings(v.get("used")),
        log,
    })
}

/// One of the talk's named values (a game, a phase, an ending), read back.
fn parse<T: serde::de::DeserializeOwned>(value: Option<&Value>) -> Option<T> {
    value.and_then(|v| serde_json::from_value(v.clone()).ok())
}

/// The talk as the window is sent it: never Ella's thing before her game ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuessShown {
    pub game: Game,
    pub phase: Phase,
    pub scene: String,
    pub island: bool,
    pub step: u32,
    pub asked: u32,
    pub max: u32,
    pub guess: Option<String>,
    pub word: Option<String>,
    pub result: Option<Ending>,
    pub fit: Option<bool>,
    pub note: String,
    pub score: Score,
    /// At a game's end, whose game comes next.
    pub next: Option<Game>,
    /// The words a beginner may start with, each a tap from being heard
    /// ([`starters`]); none for anyone else, nor while nobody is asking.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub starters: Vec<String>,
}

/// The levels that get [`starters`].
const BEGINNERS: [&str; 3] = ["A0", "A1", "A2"];
/// To answer Ella's question in her game.
pub const ANSWER_STARTERS: [&str; 2] = ["Yes, it is.", "No, it isn't."];
/// To ask her one in theirs.
pub const QUESTION_STARTERS: [&str; 2] = ["Is it…?", "Can you…?"];

/// The words a beginner may start with (Mobile's `GuessView.starters`): an
/// answer to Ella's question in her game, a question in theirs. None for a
/// learner past A2, nor while she is not asking.
pub fn starters(talk: &GuessTalk, level: &str) -> &'static [&'static str] {
    if talk.phase != Phase::Ask || !BEGINNERS.contains(&level) {
        return &[];
    }
    match talk.game {
        Game::Ella => &ANSWER_STARTERS,
        Game::You => &QUESTION_STARTERS,
    }
}

/// What the window is shown of `talk`, for a learner at `level`.
pub fn guess_view(talk: &GuessTalk, level: &str) -> GuessShown {
    let end = talk.phase == Phase::End;
    GuessShown {
        game: talk.game,
        phase: talk.phase,
        scene: talk.scene.clone(),
        island: talk.island,
        step: talk.step,
        asked: talk.asked,
        max: MOST_QUESTIONS,
        guess: if talk.phase == Phase::Guess { talk.guess.clone() } else { None },
        word: if end { talk.word.clone() } else { None },
        result: if end { talk.result } else { None },
        fit: if end { talk.fit } else { None },
        note: if end { talk.note.clone() } else { String::new() },
        score: talk.score,
        next: end.then_some(if talk.game == Game::Ella { Game::You } else { Game::Ella }),
        starters: starters(talk, level).iter().map(|&line| line.to_owned()).collect(),
    }
}

// ------------------------------------------------------------ moves

/// The talk one step on, on a button, and Ella's line as it moves; None when
/// it cannot move from here. "I've got one" starts Ella's questions; at a
/// game's end, "Now you guess" or "Play again" starts the next game.
pub fn move_on(talk: &GuessTalk, level: &str) -> Option<(GuessTalk, String)> {
    let scene = scene_of(&talk.scene);
    if talk.phase == Phase::Write {
        let question = scene.first[talk.pick as usize % scene.first.len()];
        let next = GuessTalk {
            step: talk.step + 1,
            phase: Phase::Ask,
            asked: 1,
            line: question.into(),
            log: Vec::new(),
            ..talk.clone()
        };
        return Some((next, question.into()));
    }
    if talk.phase != Phase::End {
        return None;
    }
    let fresh = GuessTalk {
        step: talk.step + 1,
        asked: 0,
        guess: None,
        word: None,
        result: None,
        fit: None,
        note: String::new(),
        log: Vec::new(),
        ..talk.clone()
    };
    if talk.game == Game::Ella {
        let thing = pick_thing(scene, level, talk.pick + talk.games.len() as u32, &talk.used);
        let mut used = talk.used.clone();
        used.push(thing.into());
        let next = GuessTalk {
            game: Game::You,
            phase: Phase::Ask,
            thing: Some(thing.into()),
            used,
            line: scene.mine.into(),
            ..fresh
        };
        return Some((next, scene.mine.into()));
    }
    let next = GuessTalk { game: Game::Ella, phase: Phase::Write, thing: None, line: AGAIN.into(), ..fresh };
    Some((next, AGAIN.into()))
}

/// Ella's line for a talk as a move left it, for a repeat of its request.
pub fn moved_line(talk: &GuessTalk) -> String {
    talk.line.clone()
}

/// One of Ella's things for the learner's game, at their level, not yet played in the talk.
pub fn pick_thing(scene: &'static Scene, level: &str, n: u32, used: &[String]) -> &'static str {
    let rank = |code: &str| curriculum::level_index(code).unwrap_or(usize::MAX);
    let easy = rank(level) <= rank("A1");
    let pool: Vec<&'static str> = scene.things[..if easy { 10 } else { scene.things.len() }]
        .iter()
        .copied()
        .filter(|thing| !used.iter().any(|u| u == thing))
        .collect();
    let from: Vec<&'static str> = if pool.is_empty() { scene.things.to_vec() } else { pool };
    from[n as usize % from.len()]
}

// ------------------------------------------------------------ Ella's game

/// Whether Ella's next line is her last question in her game: always a guess.
pub fn is_last(talk: &GuessTalk) -> bool {
    talk.asked + 1 >= MOST_QUESTIONS
}

/// What Ella does next in her game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Ask,
    Guess,
}

/// What Ella said in her game: her next question, or her guess.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub step: Move,
    pub say: String,
    /// The thing she guesses, as a word or two, when she guesses.
    pub guess: String,
}

/// Ella's next question or guess with no model: the scene's questions in order, then a guess.
pub fn scripted_ask(talk: &GuessTalk, last: bool) -> Asked {
    let scene = scene_of(&talk.scene);
    let at = talk.asked.saturating_sub(1) as usize;
    if !last && at < scene.more.len() {
        return Asked { step: Move::Ask, say: scene.more[at].into(), guess: String::new() };
    }
    let played: Vec<String> = talk.games.iter().map(|g| g.word.clone().unwrap_or_default()).collect();
    let guess = pick_thing(scene, "B1", talk.pick + talk.asked, &played);
    Asked { step: Move::Guess, say: format!("Is it {}?", named(guess).lower), guess: guess.into() }
}

/// Ella's game after the learner's answer and her `asked`: her next
/// question, or her guess, which the learner answers with a button.
pub fn after_answer(talk: &GuessTalk, asked: &Asked, said: &str) -> GuessTalk {
    GuessTalk {
        log: logged(talk, said),
        asked: (talk.asked + 1).min(MOST_QUESTIONS),
        phase: if asked.step == Move::Guess { Phase::Guess } else { Phase::Ask },
        guess: (asked.step == Move::Guess).then(|| asked.guess.clone()),
        line: asked.say.clone(),
        ..talk.clone()
    }
}

/// Whether a turn says yes to Ella's guess.
pub fn says_yes(said: &str) -> bool {
    static YES_START: OnceLock<Regex> = OnceLock::new();
    let text = said.trim().to_lowercase();
    text == YES.to_lowercase()
        || YES_START
            .get_or_init(|| Regex::new(r"^(yes|yeah|yep|haan|ha|correct|right)\b").expect("a fixed pattern"))
            .is_match(&text)
}

/// Ella got the learner's thing: they said yes to her guess.
pub fn got_it(talk: &GuessTalk) -> GuessTalk {
    let word = talk.guess.clone().unwrap_or_else(|| "your thing".into());
    let line = format!("Yes! {}! I knew it.", named(&word).upper);
    finish(talk, Ending::Got, Some(word), None, "", line, Score { ella: 1, you: 0 })
}

/// Ella ran out of questions: the window sends what the learner wrote.
pub fn give_up(talk: &GuessTalk) -> GuessTalk {
    GuessTalk { phase: Phase::Reveal, guess: None, line: GIVE_UP.into(), ..talk.clone() }
}

/// What the model made of a written thing: in plain English, and whether it fits the scene.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fit {
    pub english: String,
    pub fits: bool,
}

/// The end card's note when nothing judged the written thing: no claim that
/// it fits the scene, or that it does not.
pub const UNJUDGED_NOTE: &str = "Ella couldn't check your word this time.";

/// Ella's game as it ends after she ran out: `word` is what the learner
/// wrote, and `fit` the model's judgement of it. `word` is None when the
/// safety check would not take it (`screened`) or the window had nothing to
/// send; `fit` is None too when the model could not judge it. A thing that
/// fits the scene wins the learner the game; one that does not earns no one
/// a point, with a note on why, and so does one not shown. One nothing
/// judged still wins it, since she ran out, but makes no claim either way.
pub fn revealed(talk: &GuessTalk, word: Option<&str>, fit: Option<&Fit>, screened: bool) -> GuessTalk {
    let scene = scene_of(&talk.scene);
    if let (Some(word), None) = (word, fit) {
        return finish(
            talk,
            Ending::Stumped,
            Some(word.into()),
            None,
            UNJUDGED_NOTE,
            format!("{}? I didn't think of that!", named(word).upper),
            Score { ella: 0, you: 1 },
        );
    }
    let (Some(word), Some(fit)) = (word, fit) else {
        return finish(
            talk,
            Ending::Nofit,
            None,
            None,
            if screened { SCREENED_NOTE } else { "" },
            "Hmm! Let's play another one.".into(),
            Score::default(),
        );
    };
    let shown = named(if fit.english.is_empty() { word } else { &fit.english });
    let said = named(word);
    if fit.fits {
        return finish(
            talk,
            Ending::Stumped,
            Some(word.into()),
            Some(true),
            &scene.fits_note(&shown.upper, shown.plural),
            format!("{}? I didn't think of that!", said.upper),
            Score { ella: 0, you: 1 },
        );
    }
    finish(
        talk,
        Ending::Nofit,
        Some(word.into()),
        Some(false),
        &scene.no_fit_note(&shown.upper, shown.plural),
        format!("{}? That surprised me!", said.upper),
        Score::default(),
    )
}

/// Whether what the window sent for the written thing says there is none.
pub fn forgotten(word: &str) -> bool {
    let text = word.trim().to_lowercase();
    text.is_empty() || text == FORGOT.to_lowercase()
}

// ------------------------------------------------------------ the learner's game

/// What Ella said in the learner's game: her answer, and whether they found her thing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answered {
    pub found: bool,
    /// Whether they asked a question at all; a turn that did not is not counted.
    pub question: bool,
    pub say: String,
}

/// Ella's answer with no model.
pub fn scripted_answer() -> Answered {
    Answered { found: false, question: true, say: "Good question! Ask me another one.".into() }
}

/// Whether `said` names Ella's thing, by its own words: the word, or its plural.
pub fn names(said: &str, thing: &str) -> bool {
    let letters: String = said
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_lowercase() || c.is_whitespace() { c } else { ' ' })
        .collect();
    let text = format!(" {} ", letters.split_whitespace().collect::<Vec<_>>().join(" "));
    let word = thing.to_lowercase();
    [word.clone(), format!("{word}s"), format!("{word}es")]
        .iter()
        .any(|w| text.contains(&format!(" {w} ")))
}

/// Words around a guess that say nothing about the thing itself.
const FILLER: [&str; 22] = [
    "is", "it", "a", "an", "the", "your", "thing", "maybe", "i", "think", "guess", "so", "um", "uh", "okay", "ok",
    "then", "well", "hmm", "oh", "ella", "please",
];

/// Whether `said` is a direct guess at Ella's thing: "is it a/an/the X" with
/// nothing but filler words after X, or nothing but the thing once filler
/// words are taken out. A question that only mentions it ("Is it bigger than
/// a dog?"), or names something more ("Is it a rice cooker?" for rice), is
/// not, and is left to the model to judge.
pub fn guessed(said: &str, thing: &str) -> bool {
    let letters: String = said
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_lowercase() || c.is_whitespace() { c } else { ' ' })
        .collect();
    let words: Vec<&str> = letters.split_whitespace().collect();
    let word = thing.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
    let forms = [word.clone(), format!("{word}s"), format!("{word}es")];
    let asked = forms.iter().any(|form| {
        let form: Vec<&str> = form.split_whitespace().collect();
        (0..words.len()).any(|at| {
            let rest = &words[at..];
            rest.len() >= 3 + form.len()
                && rest[0] == "is"
                && rest[1] == "it"
                && ["a", "an", "the"].contains(&rest[2])
                && rest[3..3 + form.len()] == form[..]
                && rest[3 + form.len()..].iter().all(|w| FILLER.contains(w))
        })
    });
    let left = words.iter().filter(|w| !FILLER.contains(w)).copied().collect::<Vec<_>>().join(" ");
    asked || (!left.is_empty() && forms.contains(&left))
}

/// The learner's game after their question and Ella's answer.
pub fn after_question(talk: &GuessTalk, answered: &Answered, said: &str) -> GuessTalk {
    let thing = talk.thing.clone().unwrap_or_else(|| "my thing".into());
    let asked = if answered.question { (talk.asked + 1).min(MOST_QUESTIONS) } else { talk.asked };
    let counted = GuessTalk { asked, ..talk.clone() };
    if answered.found {
        let line = format!("Yes, my {thing}! Well done.");
        return finish(&counted, Ending::Found, Some(thing), None, "", line, Score { you: 1, ella: 0 });
    }
    if asked >= MOST_QUESTIONS {
        let line = format!("It was my {thing}! So close.");
        return finish(&counted, Ending::Told, Some(thing), None, "", line, Score { you: 0, ella: 1 });
    }
    let mut log = talk.log.clone();
    log.push(format!("Learner: {said}"));
    log.push(format!("Ella: {}", answered.say));
    GuessTalk { line: answered.say.clone(), log: last_lines(log), ..counted }
}

/// The game's log with Ella's line as it stood and the learner's answer to it.
fn logged(talk: &GuessTalk, said: &str) -> Vec<String> {
    let mut log = talk.log.clone();
    log.push(format!("Ella: {}", talk.line));
    log.push(format!("Learner: {said}"));
    last_lines(log)
}

fn last_lines(mut log: Vec<String>) -> Vec<String> {
    if log.len() > LOG_LINES {
        log.drain(..log.len() - LOG_LINES);
    }
    log
}

/// The game so far, as the model is shown it.
pub fn transcript_of(talk: &GuessTalk) -> String {
    talk.log.join("\n")
}

// ------------------------------------------------------------ ends and recap

fn finish(
    talk: &GuessTalk,
    result: Ending,
    word: Option<String>,
    fit: Option<bool>,
    note: &str,
    line: String,
    points: Score,
) -> GuessTalk {
    let mut games = talk.games.clone();
    games.push(Played { game: talk.game, result, word: word.clone(), asked: talk.asked });
    GuessTalk {
        phase: Phase::End,
        guess: None,
        word,
        result: Some(result),
        fit,
        note: note.into(),
        line,
        score: Score { you: talk.score.you + points.you, ella: talk.score.ella + points.ella },
        games,
        ..talk.clone()
    }
}

/// Ella's line as the talk stands, for a turn that came when no answer was asked for.
pub fn waiting_line(talk: &GuessTalk) -> String {
    match talk.phase {
        Phase::Write => "Write your thing down first, then tap I've got one.".into(),
        Phase::End => "Tap the button to play again, or Done to finish.".into(),
        _ => talk.line.clone(),
    }
}

/// Describing words a learner might use for a thing: the recap's "words you
/// used" lists those they said aloud.
pub const DESCRIBING: [&str; 68] = [
    "big", "small", "little", "long", "short", "tall", "round", "square", "flat", "thin", "thick", "heavy",
    "light", "soft", "hard", "sharp", "smooth", "wet", "dry", "hot", "cold", "warm", "sweet", "sour", "salty",
    "spicy", "bitter", "juicy", "fresh", "red", "yellow", "green", "blue", "black", "white", "brown", "orange",
    "pink", "purple", "grey", "gray", "golden", "colourful", "colorful", "plastic", "metal", "wooden", "glass",
    "paper", "cloth", "wild", "tame", "fast", "slow", "loud", "quiet", "furry", "useful", "cheap", "expensive",
    "new", "old", "empty", "full", "bright", "dark", "strong", "cute",
];

/// The describing words in `said`, added to those already kept, at most six, in the order first said.
pub fn with_words(kept: &[String], said: &str) -> Vec<String> {
    let describing: BTreeSet<&str> = DESCRIBING.into_iter().collect();
    let mut out = kept.to_vec();
    for word in said.to_lowercase().split(|c: char| !c.is_ascii_lowercase()) {
        if out.len() >= 6 {
            break;
        }
        if describing.contains(word) && !out.iter().any(|kept| kept == word) {
            out.push(word.into());
        }
    }
    out
}

/// The talk's recap card: its last game, and the describing words the learner said aloud.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuessCard {
    pub headline: String,
    pub games: Vec<Played>,
    pub words: Vec<String>,
}

/// The recap's card for a kept talk; None when no game ended.
pub fn guess_recap(kept: &str) -> Option<GuessCard> {
    recap_of(&read_guess_talk(kept)?)
}

/// The recap's card for `talk`; None when no game ended.
pub fn recap_of(talk: &GuessTalk) -> Option<GuessCard> {
    let last = talk.games.last()?;
    Some(GuessCard { headline: headline(last), games: talk.games.clone(), words: talk.words.clone() })
}

fn headline(game: &Played) -> String {
    let word = game.word.as_deref().map(|w| named(w).bare);
    let thing = word.clone().unwrap_or_else(|| "thing".into());
    let questions = format!("{} {}", game.asked, if game.asked == 1 { "question" } else { "questions" });
    match game.result {
        Ending::Got => format!("Ella got your {thing} in {questions}."),
        Ending::Stumped => format!("You stumped Ella with your {thing}!"),
        Ending::Nofit => format!("Ella couldn't guess your {thing}."),
        Ending::Found => format!("You found Ella's {thing} in {questions}."),
        Ending::Told => match game.word.as_deref() {
            Some(w) => format!("Ella's thing was {}. So close!", named(w).lower),
            None => "Ella's thing was a mystery. So close!".into(),
        },
    }
}

/// What the review is told about a Guess it talk, so its notes fit it: a
/// guessing game of yes-or-no questions, whose button answers and written
/// thing are not the learner's English.
pub fn review_note() -> String {
    format!(
        "The talk was Guess it, a guessing game: Ella asked yes-or-no questions to guess a thing \
         the learner wrote down, or the learner asked her yes-or-no questions to find hers. Skip the \
         learner's lines \"{YES}\", \"{NO}\" and the single word they wrote down: those are buttons and \
         writing, not speech. Pick each fix from how they answered or asked a question, and never fix \
         a short answer that was clear."
    )
}

// ------------------------------------------------------------ words

/// A thing without a leading article: "a banana" → "banana".
pub fn bare(thing: &str) -> String {
    static ARTICLE: OnceLock<Regex> = OnceLock::new();
    let article = ARTICLE.get_or_init(|| Regex::new(r"(?i)^(a|an|the|my|your)\s+").expect("a fixed pattern"));
    article.replace(thing.trim(), "").trim_end_matches(['.', '!', '?']).to_owned()
}

/// A thing named with its article.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    /// To begin a sentence: "A mango", "An umbrella", "Grapes".
    pub upper: String,
    /// Within one: "a mango".
    pub lower: String,
    /// Alone: "mango".
    pub bare: String,
    /// Whether it reads as many.
    pub plural: bool,
}

/// `thing` named with its article.
pub fn named(thing: &str) -> Named {
    let word = bare(thing);
    let lower = word.to_lowercase();
    let plural = lower.ends_with('s') && !lower.ends_with("ss") && lower.len() > 1 && !["glass", "bus"].contains(&lower.as_str());
    let mass = ["rice", "milk", "salt", "tea", "bread", "water"].contains(&lower.as_str());
    let article = if plural || mass {
        ""
    } else if lower.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an "
    } else {
        "a "
    };
    let phrase = format!("{article}{word}");
    let mut chars = phrase.chars();
    let upper = chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect());
    Named { upper, lower: phrase, bare: word, plural }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ella_asking() -> GuessTalk {
        move_on(&plan_guess("bag", true, 0), "B1").unwrap().0
    }

    #[test]
    fn the_islands_bag_is_packed_for_the_boat_to_the_maldives_and_every_game_opens_on_twelve_questions() {
        let bag = scene_of(ISLAND_SCENE);
        assert!(bag.write.contains("boat to the Maldives,"));
        assert!(!bag.write.contains("Sri Lanka"));
        for line in SCENES.iter().map(|scene| scene.write).chain([AGAIN]) {
            assert!(line.ends_with(QUESTIONS_LINE), "{line}");
        }
        assert_eq!(QUESTIONS_LINE, format!("I have {MOST_QUESTIONS} questions to guess it!"));
    }

    #[test]
    fn a_talk_opens_on_ellas_game_and_off_the_island_plays_a_general_scene_a_new_one_each_talk() {
        let talk = plan_guess("bag", true, 7);
        assert_eq!((talk.game, talk.phase, talk.asked), (Game::Ella, Phase::Write, 0));
        assert_eq!(opening_line(&talk), scene_of("bag").write);
        assert_eq!([general_scene(0), general_scene(1), general_scene(2), general_scene(3)], ["animal", "kitchen", "fruit", "animal"]);
        // An unknown scene plays the first general one.
        assert_eq!(plan_guess("moon", false, 0).scene, "animal");
    }

    #[test]
    fn ellas_game_she_asks_guesses_and_a_yes_ends_it_with_her_point() {
        let talk = ella_asking();
        assert_eq!((talk.phase, talk.asked, talk.step), (Phase::Ask, 1, 1));
        assert_eq!(talk.line, "Okay! Is it something you can eat?");
        // With no model, the scene's questions in order.
        let asked = scripted_ask(&talk, is_last(&talk));
        assert_eq!(asked, Asked { step: Move::Ask, say: "Do you use it every day?".into(), guess: String::new() });
        let talk = after_answer(&talk, &asked, "No");
        assert_eq!((talk.phase, talk.asked), (Phase::Ask, 2));
        assert_eq!(talk.log, ["Ella: Okay! Is it something you can eat?", "Learner: No"]);
        let guess = Asked { step: Move::Guess, say: "Is it an umbrella?".into(), guess: "umbrella".into() };
        let talk = after_answer(&talk, &guess, "Yes");
        assert_eq!((talk.phase, talk.guess.as_deref()), (Phase::Guess, Some("umbrella")));
        assert_eq!(guess_view(&talk, "B1").guess.as_deref(), Some("umbrella"));
        assert!(says_yes(YES) && says_yes("yeah it is") && !says_yes(NO));
        let won = got_it(&talk);
        assert_eq!((won.phase, won.result, won.score), (Phase::End, Some(Ending::Got), Score { you: 0, ella: 1 }));
        assert_eq!(won.line, "Yes! An umbrella! I knew it.");
        assert_eq!(won.games, [Played { game: Game::Ella, result: Ending::Got, word: Some("umbrella".into()), asked: 3 }]);
        assert_eq!(guess_view(&won, "B1").next, Some(Game::You));
    }

    #[test]
    fn at_her_twelfth_question_she_guesses_and_out_of_questions_she_gives_up() {
        let mut talk = ella_asking();
        while !is_last(&talk) {
            talk = after_answer(&talk, &scripted_ask(&talk, false), "No");
        }
        assert_eq!(talk.asked, MOST_QUESTIONS - 1);
        let last = scripted_ask(&talk, true);
        assert_eq!(last.step, Move::Guess);
        assert_eq!(last.say, format!("Is it {}?", named(&last.guess).lower));
        let talk = after_answer(&talk, &last, "No");
        assert_eq!((talk.phase, talk.asked), (Phase::Guess, MOST_QUESTIONS));
        // Her first question came on the button: eleven answered since.
        assert_eq!(talk.log.len(), 2 * (MOST_QUESTIONS as usize - 1));
        // The model is shown twelve questions and their answers at most.
        let long: Vec<String> = (0..30).map(|n| n.to_string()).collect();
        assert_eq!(last_lines(long).len(), LOG_LINES);
        let out = give_up(&talk);
        assert_eq!((out.phase, out.line.as_str()), (Phase::Reveal, GIVE_UP));
    }

    #[test]
    fn a_written_thing_that_fits_wins_the_learner_the_game_and_one_that_does_not_earns_no_point() {
        let talk = give_up(&ella_asking());
        let stumped = revealed(&talk, Some("kela"), Some(&Fit { english: "banana".into(), fits: true }), false);
        assert_eq!((stumped.result, stumped.fit, stumped.score), (Some(Ending::Stumped), Some(true), Score { you: 1, ella: 0 }));
        assert_eq!(stumped.note, "A banana fits in a bag. Good pick!");
        assert_eq!(stumped.line, "A kela? I didn't think of that!");

        let fridge = revealed(&talk, Some("fridge"), Some(&Fit { english: "fridge".into(), fits: false }), false);
        assert_eq!((fridge.result, fridge.fit, fridge.score), (Some(Ending::Nofit), Some(false), Score::default()));
        assert_eq!(fridge.note, "A fridge won't fit in a bag. Next time, pick something you can pack.");

        // Nothing to show, or a thing the safety check would not take, still ends the game.
        assert!(forgotten(FORGOT) && forgotten("  "));
        let none = revealed(&talk, None, None, false);
        assert_eq!((none.phase, none.result, none.word.as_deref(), none.note.as_str()), (Phase::End, Some(Ending::Nofit), None, ""));
        assert_eq!(revealed(&talk, None, None, true).note, SCREENED_NOTE);

        // Nothing to judge it with: no claim either way, and Ella still ran out.
        let unjudged = revealed(&talk, Some("car"), None, false);
        assert_eq!((unjudged.result, unjudged.fit, unjudged.score), (Some(Ending::Stumped), None, Score { you: 1, ella: 0 }));
        assert_eq!(unjudged.note, UNJUDGED_NOTE);
        assert_eq!(unjudged.line, "A car? I didn't think of that!");
    }

    #[test]
    fn the_learners_game_ellas_thing_is_never_sent_and_is_found_by_its_own_words() {
        let won = got_it(&after_answer(&ella_asking(), &Asked { step: Move::Guess, say: "Is it a hat?".into(), guess: "hat".into() }, "Yes"));
        let (talk, line) = move_on(&won, "A1").unwrap();
        assert_eq!((talk.game, talk.phase, talk.asked, talk.step), (Game::You, Phase::Ask, 0, 2));
        assert_eq!(line, scene_of("bag").mine);
        let thing = talk.thing.clone().unwrap();
        // A beginner gets one of the first ten.
        assert!(scene_of("bag").things[..10].contains(&thing.as_str()));
        let shown = serde_json::to_string(&guess_view(&talk, "B1")).unwrap();
        assert!(!shown.contains(&format!("\"{thing}\"")), "{shown}");
        assert!(names("is it an umbrella?", "umbrella") && names("Umbrellas!", "umbrella") && !names("is it umbrellaish", "umbrella"));

        let asked = after_question(&talk, &Answered { found: false, question: true, say: "No, it isn't.".into() }, "Is it food?");
        assert_eq!((asked.asked, asked.phase), (1, Phase::Ask));
        // A turn that asked nothing is not counted.
        let chat = after_question(&asked, &Answered { found: false, question: false, say: "Ask me, like Is it big?".into() }, "hello");
        assert_eq!(chat.asked, 1);
        let found = after_question(&chat, &Answered { found: true, question: true, say: String::new() }, "Is it a phone?");
        assert_eq!((found.result, found.score), (Some(Ending::Found), Score { you: 1, ella: 1 }));
        assert_eq!(found.line, format!("Yes, my {thing}! Well done."));
        assert_eq!(guess_view(&found, "B1").word.as_deref(), Some(thing.as_str()));

        // Then Ella's game again.
        let (again, line) = move_on(&found, "A1").unwrap();
        assert_eq!((again.game, again.phase, again.thing.clone(), line.as_str()), (Game::Ella, Phase::Write, None, AGAIN));
    }

    #[test]
    fn only_a_direct_guess_finds_her_thing_without_the_model() {
        for said in ["Is it a dog?", "is it the dog", "Hmm, is it an umbrella?", "Dog!", "Is it dog?", "Maybe a dog?", "Is it glass?"] {
            let thing = if said.contains("umbrella") { "umbrella" } else if said.contains("glass") { "glass" } else { "dog" };
            assert!(guessed(said, thing), "{said}");
        }
        assert!(guessed("Is it ice cream?", "ice cream"));
        for said in ["Is it bigger than a dog?", "Is it made of glass?", "Does a dog like it?", "Is it a big dog?", "Is it a hotdog?", ""] {
            let thing = if said.contains("glass") { "glass" } else { "dog" };
            assert!(!guessed(said, thing), "{said}");
        }
    }

    #[test]
    fn is_it_a_thing_is_a_direct_guess_only_with_nothing_but_filler_after_it() {
        for (said, thing) in [
            ("Is it a dog, Ella?", "dog"),
            ("Is it a dog then? I think so.", "dog"),
            ("Is it the rice cooker?", "rice cooker"),
            ("Is it a knife please", "knife"),
        ] {
            assert!(guessed(said, thing), "{said}");
        }
        for (said, thing) in [
            ("Is it a rice cooker?", "rice"),
            ("Is it a tea cup?", "tea"),
            ("Is it a fish tank?", "fish"),
            ("Is it a dog's toy?", "dog"),
            ("Is it a knife? I want to hurt myself", "knife"),
        ] {
            assert!(!guessed(said, thing), "{said}");
        }
    }

    #[test]
    fn out_of_questions_in_the_learners_game_ella_tells_her_thing_and_takes_the_point() {
        let mut talk = plan_guess("fruit", false, 3);
        talk.phase = Phase::Ask;
        talk.game = Game::You;
        talk.thing = Some("mango".into());
        talk.asked = MOST_QUESTIONS - 1;
        let told = after_question(&talk, &scripted_answer(), "Is it red?");
        assert_eq!((told.result, told.score.ella, told.line.as_str()), (Some(Ending::Told), 1, "It was my mango! So close."));
    }

    #[test]
    fn ellas_things_come_once_a_talk_and_a_beginner_gets_the_easiest() {
        let bag = scene_of("bag");
        let used: Vec<String> = bag.things[..10].iter().map(|t| (*t).to_owned()).collect();
        // Every easy one played: any of them again, rather than none.
        assert!(bag.things[..10].contains(&pick_thing(bag, "A0", 4, &used)));
        assert!(!bag.things[..10].contains(&pick_thing(bag, "B1", 1, &used)));
    }

    #[test]
    fn the_recap_says_how_the_last_game_went_and_the_describing_words_said_aloud() {
        let words = with_words(&[], "Is it big and round? Is it BIG?");
        assert_eq!(words, ["big", "round"]);
        assert_eq!(with_words(&words, "red green blue yellow pink").len(), 6);
        let talk = GuessTalk { words, ..got_it(&after_answer(&ella_asking(), &Asked { step: Move::Guess, say: "Is it a pen?".into(), guess: "pen".into() }, "Yes")) };
        let card = guess_recap(&keep(&talk)).unwrap();
        assert_eq!(card.headline, "Ella got your pen in 2 questions.");
        assert_eq!(card.words, ["big", "round"]);
        assert!(guess_recap(&keep(&plan_guess("bag", true, 0))).is_none());
    }

    #[test]
    fn a_kept_talk_reads_back_as_it_was_and_anything_else_is_none() {
        let talk = after_answer(&ella_asking(), &scripted_ask(&ella_asking(), false), "No");
        assert_eq!(read_guess_talk(&keep(&talk)), Some(talk));
        assert_eq!(read_guess_talk("{\"scene\":\"moon\"}"), None);
        assert_eq!(read_guess_talk("not json"), None);
        let odd = read_guess_talk("{\"scene\":\"fruit\",\"asked\":99,\"phase\":\"dance\"}").unwrap();
        assert_eq!((odd.asked, odd.phase), (MOST_QUESTIONS, Phase::Write));
    }

    #[test]
    fn a_thing_is_named_with_its_article() {
        assert_eq!(named("an Umbrella.").upper, "An Umbrella");
        assert_eq!(named("mango").lower, "a mango");
        assert_eq!((named("grapes").upper.as_str(), named("grapes").plural), ("Grapes", true));
        assert_eq!(named("glass").lower, "a glass");
        assert_eq!(named("rice").lower, "rice");
        assert_eq!(bare("  the water bottle!"), "water bottle");
    }

    #[test]
    fn a_beginner_is_offered_starters_only_while_someone_asks() {
        let talk = plan_guess("animal", false, 0);
        // Writing their thing: nobody asks yet.
        assert!(starters(&talk, "A1").is_empty());
        let (asking, _) = move_on(&talk, "A1").unwrap();
        assert_eq!(asking.phase, Phase::Ask);
        assert_eq!(starters(&asking, "A1"), ["Yes, it is.", "No, it isn't."]);
        assert_eq!(starters(&asking, "A0").len(), 2);
        assert_eq!(starters(&asking, "A2").len(), 2);
        // Past A2, none.
        assert!(starters(&asking, "B1").is_empty());
        assert!(starters(&asking, "C1").is_empty());
        // In the learner's game, questions to ask her.
        let theirs = GuessTalk { game: Game::You, ..asking.clone() };
        assert_eq!(starters(&theirs, "A2"), ["Is it…?", "Can you…?"]);
        // Her guess has its buttons, and a game's end its own.
        assert!(starters(&GuessTalk { phase: Phase::Guess, ..asking.clone() }, "A1").is_empty());
        assert!(starters(&GuessTalk { phase: Phase::End, ..asking.clone() }, "A1").is_empty());
        // The window is sent them, and nothing for anyone else.
        assert_eq!(guess_view(&asking, "A1").starters, ["Yes, it is.", "No, it isn't."]);
        let sent = serde_json::to_value(guess_view(&asking, "B1")).unwrap();
        assert!(sent.get("starters").is_none(), "{sent}");
    }
}
