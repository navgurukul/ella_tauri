import type { AppSnapshot, DayPart, LearnerWords, Pace, VoiceKind } from "../types";

/**
 * My words' lines and what this laptop remembers about it, as Ella Mobile has
 * them (`widgets/learner_words.dart`, `state/app_state.dart`).
 */

/** How many talks My words waits for, as `vocab::FIRST_LOOK_TALKS`. */
export const FIRST_LOOK_TALKS = 3;

/** The words said most that My words lists before "Show all". */
export const SAID_SHOWN = 8;

/** The words said most that Profile's card shows. */
export const CARD_WORDS = 3;

/** A kind of speaker's name, on My words' "How you speak" card and Profile's. */
export function voiceName(kind: VoiceKind): string {
  switch (kind) {
    case "storyteller":
      return "The Storyteller";
    case "explainer":
      return "The Explainer";
    case "collector":
      return "The Word Collector";
    case "quick":
      return "The Quick Talker";
    case "steady":
      return "The Steady Speaker";
  }
}

/** Its line under the name. */
export function voiceLine(kind: VoiceKind): string {
  switch (kind) {
    case "storyteller":
      return "Long, full answers.";
    case "explainer":
      return "You often say why.";
    case "collector":
      return "Lots of different words.";
    case "quick":
      return "You talk at a quick pace.";
    case "steady":
      return "Talk after talk, you keep going.";
  }
}

/** When the learner talks most, as the card says it, and the word in that
 * sentence which is the fact. */
export function activeLine(part: DayPart): [string, string] {
  switch (part) {
    case "mornings":
      return ["You talk most in the mornings", "mornings"];
    case "afternoons":
      return ["You talk most in the afternoons", "afternoons"];
    case "evenings":
      return ["You talk most in the evenings", "evenings"];
    case "nights":
      return ["You talk most at night", "night"];
  }
}

/** Their pace, the same way. */
export function paceLine(pace: Pace): [string, string] {
  return [`You speak at a ${pace} pace`, pace];
}

/** "1 talk", "4 talks". */
export function talksLabel(talks: number): string {
  return talks === 1 ? "1 talk" : `${talks} talks`;
}

/** Whether My words has words to show: open, and something said. */
export function hasWords(words: LearnerWords | null | undefined): words is LearnerWords {
  return !!words && words.unlocked && words.most_said.length > 0;
}

/** Who is signed in, for what this laptop keeps of each learner. Outside the
 * app, where there is one learner and no list, they are "default". */
export function learnerKey(snapshot: AppSnapshot): string {
  return snapshot.profiles?.find((profile) => profile.active)?.id ?? "default";
}

/** Where this laptop keeps that a learner has opened My words with their
 * words in it (Mobile's `ella_words_page_opened_<id>`). */
export function wordsSeenKey(learner: string): string {
  return `ella_words_page_opened_${learner}`;
}

export function wordsSeen(learner: string, storage: Pick<Storage, "getItem"> = window.localStorage): boolean {
  try {
    return storage.getItem(wordsSeenKey(learner)) === "1";
  } catch {
    // A window that cannot keep it says nothing is new.
    return true;
  }
}

export function markWordsSeen(learner: string, storage: Pick<Storage, "setItem"> = window.localStorage) {
  try {
    storage.setItem(wordsSeenKey(learner), "1");
  } catch {
    // Then it is new again next time; never in the way.
  }
}
