// Daily quests and chests, as Ella Mobile draws them (`quests.dart`,
// `chest_celebration.dart`, #433): three small quests a day, ticking off as
// talks do them, and a chest for doing all three. Where the island is named,
// on Home's island card and on the open map, the chest stands with a dot for
// each quest ([QuestsBadge]); a tap opens the sheet that lists them
// ([QuestsSheet]), or, once all three are done, opens the chest over the
// whole window ([ChestCelebration]) for its shells. Once opened, it says how
// long until the next one: the laptop's own midnight, as the streak's day is.
//
// The chests are the illustrator's own drawings (`lib/rewardArt.ts`).
import { useEffect, useId, useRef, useState, type CSSProperties } from "react";
import { createPortal } from "react-dom";
import { useSheet } from "./Badges";
import { IslandStamp } from "./IslandStamp";
import { ThingIcon } from "./Pets";
import { lookOf } from "../lib/islandLook";
import { DAILY_CLOSED, DAILY_OPEN, ISLAND_CLOSED, ISLAND_OPEN, SHELL } from "../lib/rewardArt";
import type { ChestOpened, DailyQuest, DailyQuests, IslandCrossing, QuestKind, QuestsAfterTalk } from "../types";

/* ------------------------------------------------------------ the art --- */

/** A chest, closed or open, in the illustrator's layers: the dark inside,
 * the box, the lid, and the glow over an open chest. The island chest's
 * badge takes `islandColour`, in place of the green it is drawn in. */
export function ChestArt({
  kind = "daily",
  open = false,
  size,
  islandColour,
  className,
}: {
  kind?: "daily" | "island";
  open?: boolean;
  size: number;
  islandColour?: string;
  className?: string;
}) {
  const drawing = kind === "daily" ? (open ? DAILY_OPEN : DAILY_CLOSED) : open ? ISLAND_OPEN : ISLAND_CLOSED;
  const layers = [
    ["inside", drawing.inside],
    ["base", drawing.base],
    ["lid", drawing.lid],
    ["glow", drawing.glow],
  ] as const;
  return (
    <svg
      className={`chest-art ${open ? "is-open" : "is-closed"} ${className ?? ""}`}
      viewBox={`0 0 ${drawing.box} ${drawing.box}`}
      width={size}
      height={size}
      aria-hidden="true"
    >
      {layers.map(([part, paths]) => (
        <g key={part} className={`chest-art__${part}`}>
          {paths.map((path, k) => (
            <path key={k} d={path.d} fill={path.id === "island-colour" && islandColour ? islandColour : path.fill} />
          ))}
        </g>
      ))}
    </svg>
  );
}

/** A shell, the coin a chest holds. */
export function ShellGlyph({ size = 18 }: { size?: number }) {
  return (
    <svg className="shell-glyph" viewBox="0 0 24 24" width={size} height={size} aria-hidden="true">
      {SHELL.map((path, k) => (
        <path key={k} d={path.d} fill={path.fill} />
      ))}
    </svg>
  );
}

/** Each quest's glyph, Mobile's own: a bubble for talks, the spark for XP,
 * a flag for a lesson, a star for today's word, a newspaper for the news. */
const GLYPHS: Record<QuestKind, { paths: string[]; stroke?: number }> = {
  talks: {
    paths: [
      "M12 2.9c5.3 0 9.6 3.5 9.6 7.8 0 4.3-4.3 7.8-9.6 7.8-.86 0-1.7-.09-2.5-.26l-3.9 1.86c-.9.43-1.86-.46-1.5-1.4l.94-2.5C3.4 14.9 2.4 13 2.4 10.7c0-4.3 4.3-7.8 9.6-7.8z",
    ],
  },
  xp: { paths: ["M12 2c.8 5.5 4.5 9.2 10 10-5.5.8-9.2 4.5-10 10-.8-5.5-4.5-9.2-10-10 5.5-.8 9.2-4.5 10-10z"] },
  lesson: {
    paths: [
      "M5.5 3c.6 0 1.1.5 1.1 1.1v.5c1.6-.8 3.3-.9 5.3-.2 1.9.7 3.8.8 6-.1.6-.2 1.3.2 1.3.9v8.3c0 .4-.2.8-.6.9-2.4 1-4.6.9-6.8.1-1.8-.6-3.5-.6-5.2.3v6.1c0 .6-.5 1.1-1.1 1.1s-1.1-.5-1.1-1.1V4.1c0-.6.5-1.1 1.1-1.1z",
    ],
  },
  word: { paths: ["M12 2.8l2.8 5.7 6.2.9-4.5 4.4 1.1 6.2L12 17.1 6.4 20l1.1-6.2L3 9.4l6.2-.9z"] },
  news: {
    paths: [
      "M5 4.5h11a1.5 1.5 0 0 1 1.5 1.5v12a2 2 0 0 0 2 2H6.5A2.5 2.5 0 0 1 4 17.5V5.5a1 1 0 0 1 1-1z",
      "M7.5 8.5h6.5M7.5 12h6.5M7.5 15.5h4",
    ],
    stroke: 2,
  },
};

/** What each kind of quest is drawn in: its colour, and the wash behind it. */
const LOOKS: Record<QuestKind, { color: string; wash: string }> = {
  talks: { color: "#9347DD", wash: "#EDE2FA" },
  xp: { color: "#F5A300", wash: "#FFF4D6" },
  lesson: { color: "#1F8A78", wash: "#DDF3F0" },
  word: { color: "#FF3181", wash: "#FFE3EE" },
  news: { color: "#539105", wash: "#E7F4D6" },
};

function QuestGlyph({ kind, done, size = 24 }: { kind: QuestKind; done: boolean; size?: number }) {
  if (done) {
    return (
      <svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true">
        <path d="M5 12.5l4.5 4.5L19 7.5" fill="none" stroke="#3F7A00" strokeWidth={3.4} strokeLinecap="round" strokeLinejoin="round" />
      </svg>
    );
  }
  const { paths, stroke } = GLYPHS[kind];
  const { color } = LOOKS[kind];
  return (
    <svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true">
      {paths.map((d, k) =>
        stroke ? (
          <path key={k} d={d} fill="none" stroke={color} strokeWidth={stroke} strokeLinecap="round" strokeLinejoin="round" />
        ) : (
          <path key={k} d={d} fill={color} fillRule="evenodd" />
        ),
      )}
    </svg>
  );
}

/* ------------------------------------------------------ the next chest --- */

/** When the next day's quests come, and a new chest with them: the laptop's
 * midnight after the day these are for. Null for a day it cannot read. */
export function nextChestAt(day: string): Date | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day);
  if (!match) return null;
  return new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]) + 1);
}

/** How long until the next chest, as an opened chest says it under itself:
 * "5h", and "45m" in the last hour. */
export function nextChestShort(ms: number): string {
  const hours = Math.floor(ms / 3_600_000);
  return hours >= 1 ? `${hours}h` : `${Math.max(1, Math.floor(ms / 60_000))}m`;
}

/** The same in words: "5 hours", "1 hour", "45 minutes". */
export function nextChestWords(ms: number): string {
  const hours = Math.floor(ms / 3_600_000);
  if (hours >= 1) return `${hours} ${hours === 1 ? "hour" : "hours"}`;
  const minutes = Math.max(1, Math.floor(ms / 60_000));
  return `${minutes} ${minutes === 1 ? "minute" : "minutes"}`;
}

/** How long there is until the next chest, once the day's is open, looked at
 * again every half minute; null before it is open, and once the day is over:
 * Home has the next day's quests when it next loads. */
function useUntilNextChest(quests: DailyQuests): number | null {
  const open = quests.chest.state === "open";
  const at = nextChestAt(quests.day)?.getTime() ?? null;
  // The clock is read as it draws, so a chest opened hours after the badge
  // came up says the time from now; the half-minute look only redraws it.
  const [, look] = useState(0);
  useEffect(() => {
    if (!open || at === null) return undefined;
    const timer = window.setInterval(() => look((n) => n + 1), 30_000);
    return () => window.clearInterval(timer);
  }, [open, at]);
  const now = Date.now();
  if (!open || at === null || at <= now) return null;
  return at - now;
}

/** What the quests say: a title, and the line under it; once the chest is
 * open, how long until the next one, `left`, in words, or short. */
export function questsWords(quests: DailyQuests, left: number | null = null, short = false): [string, string] {
  switch (quests.chest.state) {
    case "ready":
      return ["Your chest is ready!", "All three done. Click to open it!"];
    case "open": {
      const shells = quests.chest.shells;
      const next =
        left === null ? "New quests tomorrow." : `New chest in ${short ? nextChestShort(left) : nextChestWords(left)}.`;
      return ["Quests done for today", shells === undefined ? next : `+${shells} shells. ${next}`];
    }
    default: {
      const next = quests.quests.find((quest) => !quest.done) ?? quests.quests[0];
      if (!next) return ["Today's quests", ""];
      return ["Today's quests", next.need > 1 ? `${next.title} · ${next.have} of ${next.need}` : next.title];
    }
  }
}

/* ------------------------------------------------------------ the badge --- */

/** A dot for each quest, ticked once done. */
function Pips({ quests }: { quests: DailyQuests }) {
  return (
    <span className="quest-pips" aria-hidden="true">
      {quests.quests.map((quest, k) => (
        <span key={k} className={`quest-pip ${quest.done ? "is-done" : ""}`} />
      ))}
    </span>
  );
}

/**
 * The day's quests where the island is named: the chest, with a dot under it
 * for each quest. Once all three are done, the chest stands alone, bigger,
 * and rattles now and then to be opened; opened, it stands open over the time
 * until the next one. A tap opens a ready chest, else the sheet.
 */
export function QuestsBadge({ quests, onTap }: { quests: DailyQuests; onTap: () => void }) {
  const left = useUntilNextChest(quests);
  const [title, line] = questsWords(quests, left);
  const state = quests.chest.state;
  return (
    <button
      type="button"
      className={`quests-badge is-${state}`}
      data-testid="quests-badge"
      onClick={onTap}
      aria-label={`${title}${/[.!?]$/.test(title) ? "" : "."} ${line}`}
      aria-haspopup={state === "ready" ? undefined : "dialog"}
    >
      <ChestArt open={state === "open"} size={state === "ready" ? 56 : 40} className="quests-badge__chest" />
      {state !== "ready" &&
        (left === null ? <Pips quests={quests} /> : <span className="quests-badge__time">{nextChestShort(left)}</span>)}
    </button>
  );
}

/* ------------------------------------------------------------ the sheet --- */

/** One quest in the sheet: its glyph, what it asks, how far the learner is,
 * and a bar; a tick once done. A quest today's word or news does leads to
 * it, while Home offers it. */
function QuestRow({ quest, onOpen }: { quest: DailyQuest; onOpen?: () => void }) {
  const look = LOOKS[quest.kind];
  const done = quest.done;
  const share = Math.min(1, Math.max(0, quest.have / quest.need));
  const body = (
    <>
      <span className="quest-row__glyph" style={{ background: done ? "#E7F4D6" : look.wash }}>
        <QuestGlyph kind={quest.kind} done={done} />
      </span>
      <span className="quest-row__body">
        <span className="quest-row__top">
          <span className="display quest-row__title">
            {quest.title}
            {onOpen && (
              <svg viewBox="0 0 24 24" width={15} height={15} aria-hidden="true">
                <path d="M9 5l7 7-7 7" fill="none" stroke={look.color} strokeWidth={3} strokeLinecap="round" strokeLinejoin="round" />
              </svg>
            )}
          </span>
          <span className={`quest-row__count ${done ? "is-done" : ""}`}>
            {done ? "Done" : `${quest.have} of ${quest.need}`}
          </span>
        </span>
        <span className="quest-row__bar">
          <span style={{ width: `${share * 100}%`, background: done ? "var(--green)" : look.color }} />
        </span>
      </span>
    </>
  );
  const label = `${quest.title}: ${done ? "done" : `${quest.have} of ${quest.need}`}`;
  return onOpen ? (
    <li>
      <button type="button" className="quest-row is-link" data-testid={`quest-row-${quest.kind}`} onClick={onOpen} aria-label={label}>
        {body}
      </button>
    </li>
  ) : (
    <li className="quest-row" data-testid={`quest-row-${quest.kind}`} aria-label={label}>
      {body}
    </li>
  );
}

/**
 * The day's quests, over the window: the chest, big, over each quest with
 * its glyph, how far the learner is and a bar; and "Start talking", which
 * starts what Home's own button starts, or, once all three are done, "Open
 * the chest".
 */
export function QuestsSheet({
  quests,
  onClose,
  onStart,
  onOpenChest,
  onMode,
}: {
  quests: DailyQuests;
  onClose: () => void;
  /** What Home's own button starts. */
  onStart: () => void;
  onOpenChest: () => void;
  /** Starts the mode that does a quest still to do, today's word or news,
   * while Home offers it; absent for one it cannot start. */
  onMode: (kind: QuestKind) => (() => void) | undefined;
}) {
  const title = useId();
  const card = useRef<HTMLDivElement>(null);
  const close = useRef<HTMLButtonElement>(null);
  const closeNow = useRef(onClose);
  closeNow.current = onClose;
  useSheet(card, close, closeNow);
  const left = useUntilNextChest(quests);
  const state = quests.chest.state;
  const shells = quests.chest.shells;
  const line =
    state === "locked"
      ? "Do all three today to open the chest."
      : state === "ready"
        ? questsWords(quests)[1]
        : shells === undefined
          ? "All three done."
          : `All three done. You got ${shells} shells.`;

  return createPortal(
    <div className="badge-sheet quests-sheet">
      <div className="badge-sheet__scrim" onClick={onClose} aria-hidden="true" />
      <div ref={card} className="badge-sheet__card quests-sheet__card" role="dialog" aria-modal="true" aria-labelledby={title}>
        <button ref={close} className="badge-sheet__close" onClick={onClose} aria-label="Close">
          <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true">
            <path d="M6 6l12 12M18 6L6 18" />
          </svg>
        </button>
        <div className="quests-sheet__head">
          {state === "ready" ? (
            <button type="button" className="quests-sheet__chest is-ready" onClick={onOpenChest} aria-label="Open your chest">
              <ChestArt size={104} />
            </button>
          ) : (
            <span className="quests-sheet__chest">
              <ChestArt open={state === "open"} size={104} />
            </span>
          )}
          <h2 id={title} className="display quests-sheet__title">
            Today's quests
          </h2>
          <p className="quests-sheet__line">
            {state === "open" && left === null ? `${line} New quests tomorrow.` : line}
          </p>
          {state === "open" && left !== null && (
            <p className="quests-sheet__next" data-testid="quests-next-chest">
              New chest in {nextChestWords(left)}
            </p>
          )}
        </div>
        <ul className="quests-sheet__list">
          {quests.quests.map((quest) => (
            <QuestRow key={quest.kind} quest={quest} onOpen={quest.done ? undefined : onMode(quest.kind)} />
          ))}
        </ul>
        {state === "ready" ? (
          <button className="btn btn--violet quests-sheet__go" onClick={onOpenChest}>
            Open the chest
          </button>
        ) : (
          <button className="btn btn--violet quests-sheet__go" onClick={onStart}>
            <svg viewBox="0 0 24 24" width={17} height={17} aria-hidden="true">
              <path d="M12 3a3 3 0 013 3v5a3 3 0 01-6 0V6a3 3 0 013-3z" fill="currentColor" />
              <path d="M6 11a6 6 0 0012 0h2a8 8 0 01-7 7.94V21h-2v-2.06A8 8 0 014 11z" fill="currentColor" />
            </svg>
            Start talking
          </button>
        )}
      </div>
    </div>,
    document.body,
  );
}

/* -------------------------------------------------- the chest opening --- */

/** The drop and rattle before the chest opens, at the least, and the count
 * running up once it has: Mobile's own. */
const RATTLE_MS = 1100;
const COUNT_MS = 1000;

function stillMotion(): boolean {
  return typeof window !== "undefined" && window.matchMedia?.("(prefers-reduced-motion: reduce)").matches === true;
}

/**
 * Opens the day's chest over the whole window, as games do: the chest drops
 * in big and rattles while it is being opened, then its lid bursts open,
 * light turns behind it and the count runs up to what it held. "Collect"
 * closes it. `opening` says what it held; null, it could not be opened, and
 * the screen goes at once.
 */
export function ChestCelebration({ opening, onDone }: { opening: Promise<ChestOpened | null>; onDone: () => void }) {
  const [held, setHeld] = useState<number | null>(null);
  const [count, setCount] = useState(0);
  const stage = useRef<HTMLDivElement>(null);
  const collect = useRef<HTMLButtonElement>(null);
  const done = useRef(onDone);
  done.current = onDone;

  // Over the whole window, as the sheets are (`useSheet`): the app behind it
  // goes inert, so no key reaches the quests badge while the chest opens,
  // and focus comes back to what had it once the celebration goes.
  useEffect(() => {
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const app = document.getElementById("root");
    const wasInert = app?.hasAttribute("inert") ?? false;
    app?.setAttribute("inert", "");
    stage.current?.focus();
    return () => {
      if (!wasInert) app?.removeAttribute("inert");
      if (opener?.isConnected) opener.focus();
    };
  }, []);

  useEffect(() => {
    let live = true;
    const still = stillMotion();
    const wait = new Promise((resolve) => window.setTimeout(resolve, still ? 0 : RATTLE_MS));
    void Promise.all([opening, wait]).then(([opened]) => {
      if (!live) return;
      if (!opened) {
        done.current();
        return;
      }
      setHeld(opened.shells);
    });
    return () => {
      live = false;
    };
  }, [opening]);

  useEffect(() => {
    if (held === null) return undefined;
    collect.current?.focus();
    if (stillMotion()) {
      setCount(held);
      return undefined;
    }
    const start = performance.now();
    let frame = 0;
    const step = (now: number) => {
      const share = Math.min(1, (now - start) / COUNT_MS);
      setCount(Math.round(held * share));
      if (share < 1) frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, [held]);

  const open = held !== null;
  return createPortal(
    <div
      ref={stage}
      tabIndex={-1}
      className={`chest-celebration ${open ? "is-open" : "is-rattling"}`}
      role="dialog"
      aria-modal="true"
      aria-label={open ? `Chest opened! ${held} shells.` : "Opening your chest"}
      data-testid="chest-celebration"
    >
      <div className="chest-celebration__rays" aria-hidden="true" />
      <div className="chest-celebration__chest">
        <ChestArt open={open} size={220} />
      </div>
      {open && (
        <div className="chest-celebration__words">
          <h2 className="display chest-celebration__title">Chest opened!</h2>
          <p className="display chest-celebration__count" style={{ "--shells": held } as CSSProperties}>
            <ShellGlyph size={34} />+{count}
          </p>
          <button ref={collect} className="btn chest-celebration__collect" onClick={() => done.current()}>
            Collect
          </button>
        </div>
      )}
    </div>,
    document.body,
  );
}

/* ------------------------------------------------------------ the recap --- */

/** The recap card's headline (Mobile's `RecapQuestsCard.headline`). */
export function recapQuestsHeadline(quests: QuestsAfterTalk): string {
  if (quests.quests.every((quest) => quest.done)) return "All quests done!";
  return quests.finished.length > 1 ? "Quests done!" : "Quest done!";
}

/** The line under it (Mobile's `RecapQuestsCard.line`). */
export function recapQuestsLine(quests: QuestsAfterTalk): string {
  const all = quests.quests.length;
  const done = quests.quests.filter((quest) => quest.done).length;
  if (done === all) return "Your chest is waiting on Home.";
  return all - done === 1 ? "One more for the chest!" : `${done} of ${all} done today.`;
}

/**
 * The day's quests on the recap, after a talk that finished one (Mobile's
 * `RecapQuestsCard`, made compact, as it shares its column on the laptop's
 * one-page recap: the chest beside the headline): the chest, which rattles once all three are done,
 * waiting on Home to be opened; the quest the talk did, its tick popping in
 * over its glyph; and the others, done or still to do. `short`, above the new
 * words, the list is only read out.
 */
export function RecapQuestsTile({ quests, short = false }: { quests: QuestsAfterTalk; short?: boolean }) {
  const state = quests.chest.state;
  return (
    <section className="recap-tile recap-tile--quests" aria-label="Today's quests" data-testid="recap-quests">
      <div className="recap-quests__head">
        <span className={`recap-quests__chest ${state === "ready" ? "is-ready" : ""}`}>
          <ChestArt open={state === "open"} size={44} />
        </span>
        <div>
          <h3 className="display recap-quests__title">{recapQuestsHeadline(quests)}</h3>
          <p className="recap-quests__line">{recapQuestsLine(quests)}</p>
        </div>
      </div>
      <ul className={short ? "sr-only" : "recap-quests__list"}>
        {quests.quests.map((quest, k) => {
          const justDone = quests.finished.includes(quest.kind);
          const look = LOOKS[quest.kind];
          const count = quest.done ? "Done" : `${quest.have} of ${quest.need}`;
          return (
            <li
              key={quest.kind}
              className={`recap-quest ${justDone ? "is-just-done" : ""}`}
              style={{ "--k": k } as CSSProperties}
              aria-label={`${quest.title}: ${quest.done ? (justDone ? "done just now" : "done") : count}`}
              data-testid={`recap-quest-${quest.kind}`}
            >
              <span className="recap-quest__badge" aria-hidden="true">
                {!(quest.done && !justDone) && (
                  <span className="recap-quest__glyph" style={{ background: look.wash }}>
                    <QuestGlyph kind={quest.kind} done={false} size={18} />
                  </span>
                )}
                {quest.done && (
                  <span className="recap-quest__tick">
                    <svg viewBox="0 0 24 24" width={16} height={16}>
                      <path d="M5 12.5l4.5 4.5L19 7.5" fill="none" stroke="#fff" strokeWidth={3.4} strokeLinecap="round" strokeLinejoin="round" />
                    </svg>
                  </span>
                )}
              </span>
              <span className="display recap-quest__title" aria-hidden="true">
                {quest.title}
              </span>
              <span className={`recap-quest__count ${quest.done ? "is-done" : ""}`} aria-hidden="true">
                {count}
              </span>
            </li>
          );
        })}
      </ul>
    </section>
  );
}

/** How long the island chest takes to open and empty (Mobile's own). */
const ISLAND_CHEST_OPENING_MS = 2000;

/**
 * The chest of an island crossed for the first time, on the recap (Mobile's
 * `IslandChestTile`): shut, in the island's colour, rattling now and then
 * until it is clicked; then open, and out of it come, one by one, the
 * island's stamp and its shells with the bonus. Its shells were kept as the
 * talk was scored: the chest only shows them. Then the island's souvenir, now
 * the learner's, for a learner who had a pet when they crossed it.
 */
export function IslandChestTile({
  crossing,
  onOpened,
}: {
  crossing: IslandCrossing;
  /** It has been opened: what it held is the learner's to count now. */
  onOpened?: () => void;
}) {
  const [opened, setOpened] = useState(false);
  const chest = crossing.chest;
  if (!chest) return null;
  const look = lookOf(crossing.island, crossing.name);
  const total = chest.shells + chest.bonus;
  const souvenir = chest.souvenir;
  return (
    <button
      type="button"
      className={`recap-tile island-chest ${opened ? "is-open" : "is-shut"}`}
      style={{ "--island": look.color, "--island-deep": look.deep, "--opening": `${ISLAND_CHEST_OPENING_MS}ms` } as CSSProperties}
      onClick={() => {
        if (opened) return;
        setOpened(true);
        onOpened?.();
      }}
      aria-disabled={opened || undefined}
      aria-label={
        opened
          ? `Island chest, opened: the ${crossing.name} stamp, ${total} shells${souvenir ? `, and ${souvenir.name}` : ""}`
          : "Island chest. Click to open it."
      }
      data-testid="recap-island-chest"
    >
      <span className="island-chest__art" aria-hidden="true">
        <ChestArt kind="island" open={opened} size={60} islandColour={look.color} />
      </span>
      {opened ? (
        <span className="island-chest__out" aria-hidden="true">
          <span className="island-chest__thing" style={{ "--k": 0 } as CSSProperties} data-testid="recap-island-chest-stamp">
            <span className="island-chest__thing-art">
              <IslandStamp look={look} height={36} />
            </span>
            <span className="island-chest__thing-label">Stamp</span>
          </span>
          <span className="island-chest__thing" style={{ "--k": 1 } as CSSProperties} data-testid="recap-island-chest-shells">
            <span className="island-chest__thing-art display">
              <ShellGlyph size={22} />+{total}
            </span>
            <span className="island-chest__thing-label">{total === 1 ? "shell" : "shells"}</span>
          </span>
          {souvenir && (
            <span
              className="island-chest__thing"
              style={{ "--k": 2 } as CSSProperties}
              data-testid="recap-island-chest-souvenir"
            >
              <span className="island-chest__thing-art island-chest__souvenir">
                <ThingIcon id={souvenir.id} />
              </span>
              <span className="island-chest__thing-label">{souvenir.name}</span>
            </span>
          )}
        </span>
      ) : (
        <span className="island-chest__ask" aria-hidden="true">
          <span className="island-chest__eyebrow">Island chest</span>
          <span className="display island-chest__go">Click to open it!</span>
        </span>
      )}
    </button>
  );
}
