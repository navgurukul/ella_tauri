//! A learner's PIN: four numbers that keep the other learners on a shared
//! laptop out of their talks.
//!
//! Every learner on a laptop has a file of their own (`crate::profiles`), and
//! the learner picker and "Log in" can open any of them. The PIN is what signs
//! a learner in to theirs. The backend checks it, not the window, so nothing
//! the window sends can skip it.
//!
//! It is a lock against a brother or a classmate at the same laptop, not
//! against somebody who can read the app's files: those are not encrypted,
//! and a program can try every four-number PIN in moments. So the PIN is kept
//! salted and hashed rather than as typed, and wrong guesses in the app are
//! slowed down.

use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};

use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::{EllaError, EllaResult};

/// How many numbers a PIN has.
const LENGTH: usize = 4;
/// Wrong PINs in a row before the learner has to wait.
const TRIES: u32 = 5;
/// How long they wait then.
const WAIT: Duration = Duration::from_secs(30);
/// Rounds of SHA-256 per check, so a guess costs more than one cheap call.
const ROUNDS: u32 = 10_000;

/// Refuses anything but exactly four numbers.
pub fn check(pin: &str) -> EllaResult<()> {
    if pin.len() == LENGTH && pin.bytes().all(|byte| byte.is_ascii_digit()) {
        Ok(())
    } else {
        Err(EllaError::Validation("A PIN is 4 numbers.".into()))
    }
}

/// The PIN as the learner's file keeps it: `v1$<salt>$<hash>`.
pub fn hash(pin: &str) -> String {
    let salt = Uuid::new_v4().simple().to_string();
    format!("v1${salt}${}", digest(&salt, pin))
}

/// Whether `pin` is the PIN `stored` was made from. Anything stored that is
/// not a hash `hash` makes matches nothing.
pub fn matches(stored: &str, pin: &str) -> bool {
    let mut parts = stored.split('$');
    let (Some("v1"), Some(salt), Some(expected), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    let actual = digest(salt, pin);
    // Every byte is compared, so a wrong PIN takes as long as a nearly right one.
    actual.len() == expected.len()
        && actual
            .bytes()
            .zip(expected.bytes())
            .fold(0, |differ, (a, b)| differ | (a ^ b))
            == 0
}

fn digest(salt: &str, pin: &str) -> String {
    let mut sum = Sha256::new()
        .chain_update(salt)
        .chain_update(":")
        .chain_update(pin)
        .finalize();
    for _ in 1..ROUNDS {
        sum = Sha256::digest(sum);
    }
    sum.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Wrong PINs, by learner id, while Ella is open. Five in a row and that
/// learner waits 30 seconds before the next try. Closing Ella forgets them,
/// but reopening her takes long enough that guessing stays slow.
pub struct Tries {
    missed: Mutex<HashMap<String, Missed>>,
    wait: Duration,
}

struct Missed {
    count: u32,
    last: Instant,
}

impl Default for Tries {
    fn default() -> Self {
        Self::waiting(WAIT)
    }
}

impl Tries {
    /// Tries whose wait after too many wrong PINs is `wait`.
    pub fn waiting(wait: Duration) -> Self {
        Self {
            missed: Mutex::new(HashMap::new()),
            wait,
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Missed>> {
        self.missed.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Refuses while learner `id` is waiting after too many wrong PINs. Once
    /// the wait is over they have five tries again.
    pub fn allow(&self, id: &str) -> EllaResult<()> {
        let mut missed = self.lock();
        let Some(theirs) = missed.get(id) else {
            return Ok(());
        };
        if theirs.count < TRIES {
            return Ok(());
        }
        let waited = theirs.last.elapsed();
        if waited >= self.wait {
            missed.remove(id);
            return Ok(());
        }
        let seconds = (self.wait - waited).as_secs_f64().ceil().max(1.0) as u64;
        let unit = if seconds == 1 { "second" } else { "seconds" };
        Err(EllaError::Conflict(format!(
            "That was too many tries. Wait {seconds} {unit}, then try again."
        )))
    }

    /// Counts a wrong PIN for learner `id`.
    pub fn miss(&self, id: &str) {
        let mut missed = self.lock();
        let theirs = missed.entry(id.to_string()).or_insert(Missed {
            count: 0,
            last: Instant::now(),
        });
        theirs.count += 1;
        theirs.last = Instant::now();
    }

    /// Learner `id` typed their PIN: their count starts again.
    pub fn clear(&self, id: &str) {
        self.lock().remove(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pin_is_four_numbers() {
        assert!(check("0427").is_ok());
        for bad in ["", "123", "12345", "12a4", " 1234", "١٢٣٤", "12.4"] {
            assert!(matches!(check(bad), Err(EllaError::Validation(_))), "{bad:?}");
        }
    }

    #[test]
    fn only_the_pin_it_was_made_from_matches_a_hash() {
        let stored = hash("0427");
        assert!(stored.starts_with("v1$"));
        assert!(!stored.contains("0427"), "never kept as typed");
        assert!(matches(&stored, "0427"));
        assert!(!matches(&stored, "0428"));
        assert!(!matches(&stored, ""));
        // Salted: the same PIN makes a different hash every time.
        assert_ne!(hash("0427"), stored);
        for broken in ["", "0427", "v1$salt", "v2$salt$abc", &format!("{stored}$extra")] {
            assert!(!matches(broken, "0427"), "{broken:?}");
        }
    }

    #[test]
    fn five_wrong_pins_make_that_learner_wait() {
        let tries = Tries::waiting(Duration::from_millis(200));
        for _ in 0..4 {
            tries.miss("main");
            assert!(tries.allow("main").is_ok());
        }
        tries.miss("main");
        let refused = tries.allow("main").unwrap_err();
        assert!(matches!(refused, EllaError::Conflict(_)));
        assert_eq!(refused.to_string(), "That was too many tries. Wait 1 second, then try again.");
        assert!(tries.allow("learner-kabir").is_ok(), "only that learner waits");

        std::thread::sleep(Duration::from_millis(250));
        assert!(tries.allow("main").is_ok(), "the wait ends");
        tries.miss("main");
        assert!(tries.allow("main").is_ok(), "with five tries again");

        tries.clear("main");
        for _ in 0..4 {
            tries.miss("main");
        }
        assert!(tries.allow("main").is_ok(), "a right PIN started the count again");
    }

    #[test]
    fn the_wait_is_thirty_seconds() {
        let tries = Tries::default();
        for _ in 0..5 {
            tries.miss("main");
        }
        assert_eq!(
            tries.allow("main").unwrap_err().to_string(),
            "That was too many tries. Wait 30 seconds, then try again."
        );
    }
}
