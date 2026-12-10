//! Google Analytics from the window (`src/lib/analytics.ts`): whether this
//! laptop sends it, and the batch on its way to the proxy, which passes it
//! to GA4 (`supabase/functions/ella-desktop/analytics.ts`).
//!
//! In order, the first that holds:
//!
//! 1. `ELLA_ANALYTICS_SEND=0` (or off, false, no): nothing is sent, and the
//!    window drops what it kept.
//! 2. `ELLA_ANALYTICS_SEND=1` (or on, true, yes): sent.
//! 3. A release build: sent. The default for every installed copy of Ella.
//! 4. A development build: not sent, so a developer's runs never reach the
//!    learners' numbers unless asked.

/// What became of a batch, as the window reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    /// Passed on to Google Analytics.
    Sent,
    /// Refused as written: dropped, not sent again.
    Dropped,
    /// Could not go now: the window keeps it and tries again.
    Later,
    /// Analytics are off on this laptop: the window keeps nothing.
    Off,
}

impl Sent {
    pub fn as_str(self) -> &'static str {
        match self {
            Sent::Sent => "sent",
            Sent::Dropped => "dropped",
            Sent::Later => "later",
            Sent::Off => "off",
        }
    }
}

/// Whether analytics leave this laptop, from the kind of build and
/// `ELLA_ANALYTICS_SEND`, as the module's rules say.
pub fn analytics_on(release_build: bool, switch: Option<&str>) -> bool {
    match switch.map(|value| value.trim().to_lowercase()).as_deref() {
        Some("0" | "off" | "false" | "no") => false,
        Some("1" | "on" | "true" | "yes") => true,
        _ => release_build,
    }
}

/// Whether this copy of Ella sends analytics.
pub fn analytics_enabled() -> bool {
    analytics_on(!cfg!(debug_assertions), std::env::var("ELLA_ANALYTICS_SEND").ok().as_deref())
}

/// What the proxy's answer means for the batch.
pub fn outcome(answer: Result<bool, String>) -> Sent {
    match answer {
        Ok(true) => Sent::Sent,
        Ok(false) => Sent::Dropped,
        Err(_) => Sent::Later,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_build_sends_and_a_development_build_does_not_unless_asked() {
        assert!(analytics_on(true, None));
        assert!(!analytics_on(false, None));
        assert!(analytics_on(false, Some("1")));
        assert!(analytics_on(false, Some(" Yes ")));
        for off in ["0", "off", " OFF ", "false", "no"] {
            assert!(!analytics_on(true, Some(off)), "{off}");
        }
        assert!(analytics_on(true, Some("maybe")));
        assert!(!analytics_on(false, Some("maybe")));
    }

    #[test]
    fn the_proxys_answer_says_whether_the_window_keeps_the_batch() {
        assert_eq!(outcome(Ok(true)), Sent::Sent);
        assert_eq!(outcome(Ok(false)), Sent::Dropped);
        assert_eq!(outcome(Err("offline".into())), Sent::Later);
        assert_eq!(Sent::Off.as_str(), "off");
    }
}
