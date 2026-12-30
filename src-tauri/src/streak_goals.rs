//! Streak goals: Ella Mobile's `streak_goal.ts` (#432), rule for rule, with
//! the island map on. The learner commits to a streak of so many days in a
//! row, and earns shells for making it. Nothing is staked: a missed day ends
//! the goal with its run, and the next run is asked again.
//!
//! - A goal is a streak to reach, on [`GOAL_LADDER`]. A learner with no goal
//!   running can choose from the next [`GOAL_CHOICES`] above the streak they
//!   have: 7, 14 or 30 days on a new streak.
//! - It belongs to the run of days talked it was set in (`streak_goals`,
//!   named by the run's first day), so a missed day leaves it behind.
//! - The window asks once, in a sheet after a talk's recap: a run with no
//!   goal, and one whose goal was reached, for the next. "Not now" is kept as
//!   a goal of 0 days: that run is not asked again, and the next is. The
//!   goals stay there to choose, on Home's streak card, whenever none runs.
//! - A goal is reached on the day the run reaches its days. Its shells are
//!   paid as a talk on the run is completed, not once it is scored, for
//!   every goal kept for the run that the run has reached ([`goals_reached`]);
//!   they are kept by the run and the goal, so they come once.
//!
//! What differs from Mobile: the day is the laptop's own, as the streak's
//! is; and goals are kept on the laptop, so setting one cannot fail to reach
//! a server, and nothing is kept aside to send later.
//!
//! Every number here is Mobile's, changed there first.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::error::{EllaError, EllaResult};

/// The streaks a goal can aim at, in days in a row.
pub const GOAL_LADDER: [u32; 6] = [7, 14, 30, 50, 100, 365];

/// How many goals are offered at once.
pub const GOAL_CHOICES: usize = 3;

/// The shells reaching each goal earns, by its days.
pub const GOAL_SHELLS: [(u32, u32); 6] = [(7, 25), (14, 60), (30, 150), (50, 250), (100, 500), (365, 1500)];

/// The reason a goal's shells are kept under, by its run and days
/// (`2026-12-18:7`).
pub const GOAL_REASON: &str = "goal";

/// The goals offered on a streak of `days`: the next ones up the ladder.
pub fn goal_choices(days: u32) -> Vec<u32> {
    GOAL_LADDER.iter().copied().filter(|goal| *goal > days).take(GOAL_CHOICES).collect()
}

/// The shells reaching the goal of `days` earns; `None` for no goal.
pub fn goal_shells(days: u32) -> Option<u32> {
    GOAL_SHELLS.iter().find(|(at, _)| *at == days).map(|(_, shells)| *shells)
}

/// The learner's run of days talked: how long it is, and the day it began.
/// Today not talked yet does not end a run that reached yesterday, as the
/// streak on screen counts it (`crate::desktop_settings::streak_days`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run {
    pub days: u32,
    pub start: Option<NaiveDate>,
}

/// The run `talked` (`YYYY-MM-DD`, any order) makes up to `today`.
pub fn run_of(talked: &[String], today: NaiveDate) -> Run {
    let talked: std::collections::HashSet<NaiveDate> = talked
        .iter()
        .filter_map(|day| NaiveDate::parse_from_str(day, "%Y-%m-%d").ok())
        .collect();
    let mut day = today;
    if !talked.contains(&day) {
        day = day.pred_opt().unwrap_or(day);
    }
    let mut run = Run { days: 0, start: None };
    while talked.contains(&day) {
        run.days += 1;
        run.start = Some(day);
        let Some(before) = day.pred_opt() else { break };
        day = before;
    }
    run
}

/// The goal in force: the one that runs, or was reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Goal {
    pub days: u32,
    pub reached: bool,
}

/// Where the learner stands with the goal of the run they are on, as the
/// window is sent it (Mobile's `goalView`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoalStanding {
    /// The goal that runs, or was reached; none for none, or "Not now".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<Goal>,
    /// The goals they can choose now, nearest first; empty while one runs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<u32>,
    /// Whether to ask them now: there are choices, and they have not said
    /// "Not now".
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ask: bool,
}

/// Where a learner on a run of `days` stands, `latest` being the goal kept
/// last for the run (0 for "Not now"), if any. No streak, no goal and
/// nothing to choose.
pub fn standing(latest: Option<u32>, days: u32) -> GoalStanding {
    if days < 1 {
        return GoalStanding::default();
    }
    let choices = goal_choices(days);
    let ask = !choices.is_empty();
    match latest {
        None => GoalStanding { goal: None, choices, ask },
        Some(0) => GoalStanding { goal: None, choices, ask: false },
        Some(goal) if days >= goal => GoalStanding { goal: Some(Goal { days: goal, reached: true }), choices, ask },
        Some(goal) => GoalStanding { goal: Some(Goal { days: goal, reached: false }), choices: Vec::new(), ask: false },
    }
}

/// The goals a talk on a run of `days` pays, `kept` being every goal kept
/// for the run (0 for "Not now"): each one of no more days than the run's,
/// fewest first, not only the latest. One that a talk ended before it was
/// paid, or that a later goal was set over before the talk reaching it ended,
/// is paid by the next talk on the run. Their shells are kept by the run and
/// the goal (`goal_ref`), so none is paid twice; and a goal can only be
/// chosen above the streak, so none is paid unearned.
pub fn goals_reached(kept: &[u32], days: u32) -> Vec<u32> {
    let mut reached: Vec<u32> = kept
        .iter()
        .copied()
        .filter(|goal| *goal > 0 && *goal <= days && goal_shells(*goal).is_some())
        .collect();
    reached.sort_unstable();
    reached.dedup();
    reached
}

/// What a goal's shells are kept by: its run and days.
pub fn goal_ref(run: &str, days: u32) -> String {
    format!("{run}:{days}")
}

/// Whether the learner may set the goal of `days` now, `latest` being the
/// goal kept last for the run they are on: `Ok(false)` when it is what they
/// have already, and nothing changes; `Ok(true)` to keep it. Mobile's route
/// refuses anything else, in its words.
pub fn may_set(latest: Option<u32>, run_days: u32, days: u32) -> EllaResult<bool> {
    if run_days < 1 {
        return Err(EllaError::Validation("A goal needs a streak: talk with Ella first.".into()));
    }
    let now = standing(latest, run_days);
    let running = now.goal.is_some_and(|goal| !goal.reached);
    if latest == Some(days) && (days == 0 || running) {
        return Ok(false);
    }
    // "Not now" never drops a goal that runs.
    if (days == 0 && !running) || now.choices.contains(&days) {
        return Ok(true);
    }
    Err(EllaError::Validation("That goal can't be chosen now.".into()))
}

#[cfg(test)]
mod tests;
