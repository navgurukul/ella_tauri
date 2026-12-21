//! Word chain's rules, as Ella Mobile's `chain_test.ts` checks them: Ella's
//! words, by level and round; how a learner's word is judged; a game won,
//! missed and timed out; the talk as kept and as sent; and its recap card.

use super::*;

const LETTERS: &str = "abcdefghijklmnopqrstuvwxyz";

fn letters() -> impl Iterator<Item = &'static str> {
    (0..LETTERS.len()).map(|at| &LETTERS[at..=at])
}

fn codes() -> Vec<&'static str> {
    curriculum::levels().iter().map(|level| level.code.as_str()).collect()
}

fn set(words: &[&str]) -> HashSet<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

/// Everything `links` has said, as said and as the words they are forms of.
fn said_in(links: &[Link]) -> HashSet<String> {
    links
        .iter()
        .flat_map(|link| [link.word.clone(), vocab::listed_word(&link.word).unwrap_or(&link.word).to_owned()])
        .collect()
}

/// One of Word chain's own words starting with `letter`, not yet said in `talk`'s game.
fn fitting(talk: &ChainTalk, letter: &str) -> &'static str {
    let used = said_in(&talk.links);
    CHAIN_WORDS
        .iter()
        .map(|(word, _)| *word)
        .find(|word| word.starts_with(letter) && !used.contains(*word))
        .unwrap_or_else(|| panic!("a word with {letter}"))
}

/// The letter the learner's word must start with now.
fn letter_of(talk: &ChainTalk) -> String {
    chain_view(talk).letter.expect("a turn")
}

fn last_char(word: &str) -> char {
    word.chars().last().expect("a word")
}

#[test]
fn word_chains_own_words_are_real_single_words_each_with_a_short_meaning() {
    let plain = Regex::new("^[a-z]{3,}$").unwrap();
    let meaning_shape = Regex::new(r"^[A-Z].*\.$").unwrap();
    let mut seen = HashSet::new();
    for (word, meaning) in CHAIN_WORDS {
        assert!(plain.is_match(word), "{word}");
        assert!(seen.insert(word), "{word} twice");
        // So a learner who says it back is caught as a repeat, in any form.
        assert!(vocab::listed_word(word).is_some(), "{word} is in the English word list");
        assert!(!vocab::is_little(word), "{word}");
        assert!(meaning_shape.is_match(meaning), "{meaning}");
        assert!(meaning.len() <= 80, "{word}'s meaning is {} long", meaning.len());
    }
    // Every letter has some, so Ella always has a word to answer with.
    let missing: Vec<&str> = letters().filter(|l| !CHAIN_WORDS.iter().any(|(w, _)| w.starts_with(l))).collect();
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn ella_answers_every_letter_at_every_level_and_round_with_a_word_that_starts_with_it() {
    for level in codes() {
        for round in 1..ROUNDS {
            for letter in letters() {
                let word = ella_word(level, round, Some(letter), &HashSet::new(), 7);
                assert!(word.is_some_and(|w| w.starts_with(letter)), "{level}, round {round}, {letter}: {word:?}");
                assert!(meaning_of(word.unwrap()).is_some(), "{word:?} has a meaning");
            }
        }
    }
}

#[test]
fn ellas_first_word_in_a_game_is_from_the_level_below_the_learners_ending_on_an_easy_letter() {
    let codes = codes();
    for (i, level) in codes.iter().enumerate() {
        let below: HashSet<&str> = words::words_for(codes[i.saturating_sub(1)]).iter().map(|w| w.word.as_str()).collect();
        for seed in 0..20 {
            let word = ella_word(level, 0, None, &HashSet::new(), seed).unwrap();
            assert!(below.contains(word), "{level}: {word}");
            assert!(EASY.contains(last_char(word)), "{level}: {word}");
        }
    }
}

#[test]
fn at_the_two_lowest_levels_ella_never_ends_on_q_x_or_z_and_later_rounds_end_harder_higher_up() {
    for level in ["A0", "A1"] {
        for round in 0..ROUNDS {
            let starts: Vec<Option<&str>> = if round == 0 { vec![None] } else { letters().map(Some).collect() };
            for start in starts {
                for seed in 0..5 {
                    let word = ella_word(level, round, start, &HashSet::new(), seed).unwrap();
                    assert!(!"qxz".contains(last_char(word)), "{level}, round {round}: {word}");
                }
            }
        }
    }
    // Ending on a letter fewer words start with: none in the first round, and
    // most of a Speak Precisely learner's last.
    let harder = |level: &str, round: usize| {
        letters()
            .filter(|letter| !EASY.contains(last_char(ella_word(level, round, Some(letter), &HashSet::new(), 3).unwrap())))
            .count()
    };
    assert_eq!(harder("C1", 0), 0);
    assert!(harder("C1", 4) > LETTERS.len() / 2, "{}", harder("C1", 4));
    assert!(harder("C1", 4) > harder("A1", 4));
}

#[test]
fn ella_never_says_a_word_said_before_in_the_game_in_any_form() {
    let used = set(&["tiger", "tea", "table", "tree"]);
    for seed in 0..30 {
        let word = ella_word("A0", 3, Some("t"), &used, seed).unwrap();
        assert!(word.starts_with('t') && !used.contains(word), "{word}");
    }
}

fn fits(word: &str) -> Judged {
    Judged::Fits(word.into())
}

#[test]
fn a_learners_word_is_the_last_real_word_in_what_they_said_that_fits() {
    let used = set(&["tiger"]);
    assert_eq!(judge("Okay, table", "t", &used), fits("table"));
    assert_eq!(judge("rabbit... tomato", "t", &used), fits("tomato"));
    assert_eq!(judge("tomato... rabbit", "t", &used), fits("tomato"));
    assert_eq!(judge("table, no, tomato", "t", &used), fits("tomato"));
    assert_eq!(judge("Teacher's", "t", &used), fits("teacher"));
    // The words around an answer are not it.
    assert_eq!(judge("My word is water", "w", &used), fits("water"));
    assert_eq!(judge("I think it is tomato", "t", &used), fits("tomato"));
    // A word with a plain ending on a word said before is that word again.
    assert_eq!(judge("umm tigers", "t", &used), Judged::Again("tigers".into()));
    assert_eq!(judge("Rabbit", "t", &used), Judged::Letter("rabbit".into()));
    assert_eq!(judge("My word is rabbit", "w", &used), Judged::Letter("rabbit".into()));
    // No word at all: a sound, a mishearing, a contraction, a swear word.
    for said in ["umm", "tigr", "", "to", "don't", "shit", "123"] {
        assert_eq!(judge(said, "t", &used), Judged::Unheard, "{said}");
    }
}

#[test]
fn everyday_words_count_numbers_in_words_or_figures_common_verbs_and_short_nouns() {
    let used = HashSet::new();
    for (said, letter, word) in [
        ("ten", "t", "ten"),
        ("10", "t", "ten"),
        ("Five", "f", "five"),
        ("7", "s", "seven"),
        ("take", "t", "take"),
        ("make", "m", "make"),
        ("call", "c", "call"),
        ("find", "f", "find"),
        ("keep", "k", "keep"),
        ("come", "c", "come"),
        ("look", "l", "look"),
        ("saw", "s", "saw"),
        ("told", "t", "told"),
        ("tab", "t", "tab"),
        ("mat", "m", "mat"),
        ("one", "o", "one"),
    ] {
        assert_eq!(judge(said, letter, &used), fits(word), "{said}");
    }
}

#[test]
fn a_word_said_around_an_answer_never_ends_the_game_and_fits_when_it_is_all_that_was_said() {
    let used = set(&["tiger"]);
    // Thinking aloud, with the wrong letter: said again in the time left.
    for said in ["Wait", "wait wait", "Sorry", "I don't know", "the", "yes", "okay umm"] {
        assert_eq!(judge(said, "e", &used), Judged::Unheard, "{said}");
    }
    // With nothing else said, one that fits is the answer.
    assert_eq!(judge("wait", "w", &used), fits("wait"));
    assert_eq!(judge("I say good", "g", &used), fits("good"));
    assert_eq!(judge("yes", "y", &used), fits("yes"));
    // But never over a word said as the answer: "word" is not their answer here.
    assert_eq!(judge("My word is tiger", "w", &used), Judged::Letter("tiger".into()));
}

#[test]
fn a_word_said_before_is_the_same_word_only_with_a_plain_ending() {
    for (a, b) in [
        ("tiger", "tigers"),
        ("box", "boxes"),
        ("smile", "smiled"),
        ("smile", "smiling"),
        ("stop", "stopped"),
        ("run", "running"),
        ("cry", "cries"),
        ("play", "played"),
    ] {
        assert!(same_word(a, b), "{a} {b}");
        assert!(same_word(b, a), "{b} {a}");
    }
    // Words the word list files under another, or that only share letters.
    for (a, b) in [
        ("ground", "grind"),
        ("number", "numb"),
        ("rose", "rise"),
        ("left", "leave"),
        ("saw", "see"),
        ("car", "card"),
        ("star", "start"),
    ] {
        assert!(!same_word(a, b), "{a} {b}");
    }
    assert_eq!(judge("grind", "g", &set(&["ground"])), fits("grind"));
    assert_eq!(judge("numbers", "n", &set(&["number"])), Judged::Again("numbers".into()));
    // Ella keeps to it too: never a word that is one said with an ending.
    for seed in 0..30 {
        let word = ella_word("A0", 3, Some("t"), &set(&["tables", "trees"]), seed).unwrap();
        assert!(!["table", "tree"].contains(&word), "{word}");
    }
}

#[test]
fn five_words_in_a_row_win_ella_answers_each_from_its_last_letter_with_a_new_word() {
    let mut talk = plan_chain("A1", 3);
    let first = talk.links[0].word.clone();
    assert_eq!(talk.line, format!("{RULES} My word: {first}."));
    assert_eq!((talk.phase, talk.step), (Phase::Turn, 0));
    for round in 1..=ROUNDS {
        let word = fitting(&talk, &letter_of(&talk));
        let (moved, line) = answered(&talk, &format!("Okay {word}"));
        talk = moved;
        assert_eq!(talk.step, round as u32);
        if round < ROUNDS {
            let ellas = talk.links.last().unwrap();
            assert_eq!(ellas.by, By::Ella);
            assert!(ellas.word.starts_with(last_char(word)), "{word} → {}", ellas.word);
            assert_eq!(used_in(&talk.links).len(), talk.links.len());
            assert_eq!(line, format!("{} My word: {}.", PRAISE[(round - 1) % PRAISE.len()], ellas.word));
            assert_eq!(chain_view(&talk).round, round as u32 + 1);
        } else {
            assert_eq!(line, WON);
            assert_eq!((talk.phase, talk.result), (Phase::End, Some(ChainResult::Won)));
        }
    }
    assert_eq!(talk.played.len(), 1);
    assert_eq!(yours_in(&talk.played[0].links), ROUNDS);
    // Speaking once it is over moves nothing.
    assert_eq!(answered(&talk, "tiger"), (talk.clone(), OVER.to_owned()));
}

#[test]
fn a_word_with_another_letter_or_one_said_before_ends_the_game_with_a_word_that_fitted() {
    let start = ChainTalk {
        links: vec![Link::ella("tiger"), Link::you("rain"), Link::ella("nest")],
        ..plan_chain("A2", 1)
    };
    let (letter, line) = answered(&start, "rabbit");
    assert_eq!((letter.phase, letter.result), (Phase::End, Some(ChainResult::Letter)));
    assert_eq!(letter.missed.as_deref(), Some("rabbit"));
    let could = letter.could.clone().unwrap();
    assert!(could.starts_with('t') && !["tiger", "rabbit"].contains(&could.as_str()), "{could}");
    assert_eq!(line, format!("Rabbit starts with R, not T. You could say {could}."));
    assert_eq!(letter.step, start.step + 1);

    let (again, line) = answered(&start, "Tigers!");
    assert_eq!((again.result, again.missed.as_deref()), (Some(ChainResult::Again), Some("tigers")));
    assert_eq!(line, format!("We already said tigers. You could say {}.", again.could.clone().unwrap()));
    assert_eq!(again.played, [Played { result: ChainResult::Again, links: start.links.clone() }]);
}

#[test]
fn no_word_at_all_is_shown_as_heard_for_the_learner_to_say_again_in_the_time_left() {
    let talk = plan_chain("A0", 2);
    let (heard, line) = answered(&talk, "  tigr ");
    assert_eq!(line, UNHEARD);
    assert_eq!((heard.phase, heard.step, heard.heard.as_deref()), (Phase::Turn, 0, Some("tigr")));
    assert_eq!(chain_view(&heard).heard.as_deref(), Some("tigr"));
    // A word that fits then moves on, and what was heard goes.
    let word = fitting(&talk, &letter_of(&talk));
    let (moved, _) = answered(&heard, word);
    assert_eq!((moved.step, moved.heard), (1, None));
    // Only the last thing said is shown, whole, and never a swear word.
    let on_r = ChainTalk { links: vec![Link::ella("tiger")], ..talk.clone() };
    assert_eq!(answered(&on_r, "umm I said tigr").0.heard.as_deref(), Some("tigr"));
    assert_eq!(answered(&on_r, "sorry I can't").0.heard.as_deref(), Some("can't"));
    assert_eq!(answered(&on_r, "shit").0.heard, None);
    assert_eq!(answered(&on_r, "").0.heard, None);
}

#[test]
fn the_time_running_out_ends_the_game_and_the_next_move_starts_another() {
    let talk = plan_chain("B1", 5);
    let (late, line) = move_on(&talk);
    assert_eq!((late.phase, late.result, late.step), (Phase::End, Some(ChainResult::Late), 1));
    assert!(late.could.as_deref().unwrap().starts_with(&letter_of(&talk)));
    assert_eq!(line, format!("Time's up! You could say {}.", late.could.clone().unwrap()));
    assert_eq!(late.line, line);

    let (next, line) = move_on(&late);
    assert_eq!((next.phase, next.result, next.step), (Phase::Turn, None, 2));
    assert_eq!(next.links.len(), 1);
    assert_eq!(line, format!("Here we go! My word: {}.", next.links[0].word));
    assert_eq!(next.played, late.played);
}

#[test]
fn the_talk_as_the_window_is_sent_it_the_letter_in_play_the_chain_with_ellas_meanings() {
    let talk = plan_chain("A0", 0);
    let word = talk.links[0].word.clone();
    assert_eq!(
        chain_view(&talk),
        ChainShown {
            phase: Phase::Turn,
            step: 0,
            round: 1,
            rounds: ROUNDS as u32,
            seconds: TURN_SECONDS,
            letter: Some(last_letter(&word).to_owned()),
            links: vec![LinkShown { by: By::Ella, word: word.clone(), meaning: meaning_of(&word).map(str::to_owned) }],
            heard: None,
            result: None,
            missed: None,
            could: None,
        }
    );
    let late = chain_view(&move_on(&talk).0);
    assert_eq!((late.phase, late.round, late.letter, late.result), (Phase::End, 0, None, Some(ChainResult::Late)));
}

#[test]
fn a_talk_as_kept_reads_back_the_same_and_anything_else_is_none() {
    let mut talk = plan_chain("A2", 9);
    talk = answered(&talk, fitting(&talk, &letter_of(&talk))).0;
    talk = move_on(&talk).0;
    assert_eq!(read_chain_talk(&keep(&talk)), Some(talk));
    for kept in ["", "[]", "{}", r#"{"level":"A2","links":[]}"#, "not json"] {
        assert_eq!(read_chain_talk(kept), None, "{kept}");
    }
}

#[test]
fn the_recaps_card_is_the_talks_best_game_a_win_first_then_the_longest_chain() {
    let mut talk = plan_chain("A1", 4);
    assert_eq!(chain_recap(&keep(&talk)), None);
    // One word, then a game left part way: it counts as played.
    talk = answered(&talk, fitting(&talk, &letter_of(&talk))).0;
    let one = chain_recap(&keep(&talk)).unwrap();
    assert_eq!((one.headline.as_str(), one.won, one.games), ("Your longest chain: 1 word in a row.", false, 1));
    assert_eq!(one.links.iter().map(|l| l.by).collect::<Vec<_>>(), [By::Ella, By::You, By::Ella]);
    assert!(one.links[0].meaning.is_some());
    // Timed out, then a game won: the win is the card's.
    talk = move_on(&talk).0;
    talk = move_on(&talk).0;
    for _ in 0..ROUNDS {
        talk = answered(&talk, fitting(&talk, &letter_of(&talk))).0;
    }
    let won = chain_recap(&keep(&talk)).unwrap();
    assert_eq!((won.headline.as_str(), won.won, won.games), ("You beat Ella at Word chain!", true, 2));
    assert_eq!(won.links.iter().filter(|l| l.by == By::You).count(), ROUNDS);
}

#[test]
fn picks_match_the_phones_so_a_seed_names_the_same_word_on_both() {
    // FNV-1a over the parts, as Mobile's `seedOf` gives it.
    assert_eq!(seed_of(&[]), 2_166_136_261);
    assert_eq!(seed_of(&[0]), 0x050c_5d1f);
    assert_eq!(seed_of(&[3, 0, 0]), seed_of(&[3, 0, 0]));
    assert_ne!(seed_of(&[3, 0, 0]), seed_of(&[3, 1, 0]));
}

#[test]
fn a_game_stopped_for_ellas_help_keeps_its_words_and_waits_for_play_again() {
    let talk = plan_chain("A2", 6);
    let stopped_talk = stopped(&talk, "That's not something I talk about.");
    assert_eq!((stopped_talk.phase, stopped_talk.result), (Phase::End, Some(ChainResult::Stopped)));
    assert_eq!(stopped_talk.line, "That's not something I talk about.");
    assert_eq!(stopped_talk.played.len(), 1);
    // Once over, it only takes the line.
    let again = stopped(&stopped_talk, "Help line.");
    assert_eq!((again.played.len(), again.line.as_str()), (1, "Help line."));
}

#[test]
fn an_answer_is_declined_only_if_still_flagged_without_the_words_said_around_it() {
    // The filter reads "is hat" as a swear across the space.
    assert!(safety::flagged("My word is hat"), "the case this is for");
    assert!(!flagged("My word is hat"));
    assert!(!flagged("hat"));
    assert!(!flagged("My word is horse"));
    // A swear stays a swear, in a sentence or alone.
    assert!(flagged("My word is shit"));
    assert!(flagged("shit"));
    assert!(flagged("Okay, fuck this game"));
}
