//! The topic catalogue (`ella_prompts::topics`), and which day it is on the
//! laptop, which that crate cannot read.

use chrono::Local;

pub use ella_prompts::topics::*;

/// Today's number on the laptop's own calendar, which the streak and the week
/// strip are drawn in too, so Home moves on at the learner's midnight.
pub fn today() -> i64 {
    day_number(Local::now().date_naive())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn today_is_counted_from_1970() {
        assert!(today() > 20_000);
    }
}
