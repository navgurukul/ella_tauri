// The streak goal a learner answered on the streak goal page before it could
// be kept (Mobile's `_goalPledge`, #818): a placement chat with no answer in
// it begins no streak, and a goal needs one. This laptop keeps the answer, in
// days, 0 for "Not now", until a recap asks for a goal: that ask is answered
// with it rather than asked again. A goal set any other way drops it.

type Storage = Pick<globalThis.Storage, "getItem" | "setItem" | "removeItem">;

function local(): Storage | null {
  try {
    return typeof window !== "undefined" ? window.localStorage : null;
  } catch {
    return null;
  }
}

/** Where it is kept for a learner (Mobile's `ella_streak_goal_pledge_<id>`). */
export function goalPledgeKey(learner: string): string {
  return `ella_streak_goal_pledge_${learner}`;
}

/** The goal kept for `learner`, in days, 0 for "Not now"; null for none. */
export function goalPledge(learner: string, storage: Storage | null = local()): number | null {
  const kept = storage?.getItem(goalPledgeKey(learner));
  if (kept == null) return null;
  const days = Number(kept);
  return Number.isInteger(days) && days >= 0 ? days : null;
}

export function keepGoalPledge(learner: string, days: number, storage: Storage | null = local()) {
  try {
    storage?.setItem(goalPledgeKey(learner), String(days));
  } catch {
    // A laptop that keeps nothing asks again at the next recap.
  }
}

export function dropGoalPledge(learner: string, storage: Storage | null = local()) {
  try {
    storage?.removeItem(goalPledgeKey(learner));
  } catch {
    // Nothing kept.
  }
}
