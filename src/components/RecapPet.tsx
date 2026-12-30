/**
 * The pet's part of a talk's recap (#349): the shells the talk earned, Mobile's
 * `RecapEarnedCard`, the friend waiting on an island it crossed to, Mobile's
 * `FriendWaitingCard`, and how near the pet is to growing, which Mobile's
 * step sheet says (`moved_on_sheet.dart`). Each is a short row beside the
 * talk's other tiles, as tall as what it says.
 */
import type { FriendWaiting, PetNext, ShellEarning, ShellsEarned } from "../types";
import { PET_NAME, PET_WORD, PetPortrait } from "./Pets";
import { ShellGlyph } from "./Quests";

const REASON_LABEL: Record<string, string> = {
  day: "First talk today",
  stop: "Ella’s lesson",
  island: "Island crossed",
  level: "New level",
  milestone: "Streak bonus",
  goal: "Goal reached",
  quest: "Quest chest",
  chest: "Island chest",
  placement: "Level check chest",
};

/** What the recap says earned them: "7-day streak" for a milestone. */
export function earningLabel(earning: ShellEarning): string {
  if (earning.for === "milestone" && earning.days) return `${earning.days}-day streak`;
  if (earning.for === "goal" && earning.days) return `${earning.days}-day goal`;
  return REASON_LABEL[earning.for] ?? "Shells";
}

/** The tile's headline: the biggest thing the talk finished, if it finished
 * more than the day's first talk. */
export function shellsHeadline(shells: ShellsEarned): string {
  const reasons = new Set(shells.earned.map((earning) => earning.for));
  if (reasons.has("level")) return "New level!";
  if (reasons.has("island")) return "Island crossed!";
  if (reasons.has("goal")) return "Goal reached!";
  if (reasons.has("stop")) return "Stop cleared!";
  if (reasons.has("milestone")) return "Streak bonus!";
  return "Shells earned!";
}

function shellsWord(count: number): string {
  return count === 1 ? "1 shell" : `${count} shells`;
}

/** What the talk earned in shells, each thing once with what earned it, and
 * what the learner has now. `short`, in a crowded column, it is a row as the
 * island's chest is: how many in all, and what each was for only read out. */
export function RecapShellsTile({ shells, short = false }: { shells: ShellsEarned; short?: boolean }) {
  if (short) {
    const earned = shells.earned.reduce((sum, earning) => sum + earning.shells, 0);
    return (
      <section
        className="recap-tile recap-tile--shells is-short"
        aria-label={`Shells earned: ${shells.earned.map((earning) => `${shellsWord(earning.shells)}, ${earningLabel(earning)}`).join("; ")}`}
        data-testid="recap-shells"
      >
        <ShellGlyph size={34} />
        <div className="recap-shells__text">
          <p className="display recap-shells__headline">+{shellsWord(earned)}</p>
          <p className="recap-shells__total" data-testid="recap-shells-total">
            You have <strong>{shellsWord(shells.total)}</strong> now
          </p>
        </div>
      </section>
    );
  }
  return (
    <section className="recap-tile recap-tile--shells" aria-label="Shells earned" data-testid="recap-shells">
      <div className="recap-shells__head">
        <ShellGlyph size={30} />
        <p className="display recap-shells__headline">{shellsHeadline(shells)}</p>
      </div>
      <ul className="recap-shells__list">
        {shells.earned.map((earning, index) => (
          <li
            key={`${earning.for}-${index}`}
            className="recap-shells__earned"
            aria-label={`${shellsWord(earning.shells)}, ${earningLabel(earning)}`}
          >
            <span className="display recap-shells__amount" aria-hidden="true">
              +{earning.shells}
            </span>
            <span className="recap-shells__label" aria-hidden="true">
              {earningLabel(earning)}
            </span>
          </li>
        ))}
      </ul>
      <p className="recap-shells__total" data-testid="recap-shells-total">
        You have <strong>{shellsWord(shells.total)}</strong> now
      </p>
    </section>
  );
}

/** The friend who waits on the island the talk crossed to: its face, and
 * who it is. */
export function FriendWaitingTile({ friend }: { friend: FriendWaiting }) {
  return (
    <section
      className="recap-tile recap-tile--friend"
      aria-label={`New friend: ${friend.name}, a ${PET_WORD[friend.id] ?? friend.kind} from ${friend.from}, is waiting for you`}
      data-testid="recap-friend-waiting"
    >
      <span aria-hidden="true">
        <PetPortrait animal={friend.id} stage="baby" face="excited" />
      </span>
      <div className="recap-friend__text" aria-hidden="true">
        <p className="recap-badge__label recap-friend__eyebrow">New friend</p>
        <p className="display recap-friend__name">{friend.name}</p>
        <p className="recap-friend__line">
          A {PET_WORD[friend.id] ?? friend.kind} from {friend.from}, waiting for you.
        </p>
      </div>
    </section>
  );
}

/** "1 more step and Taru grows up.", under the step the talk finished. */
export function petNextLine(next: PetNext): string {
  const name = PET_NAME[next.animal] ?? "Your pet";
  return next.steps === 1 ? `1 more step and ${name} grows up.` : `${next.steps} more steps and ${name} grows up.`;
}
