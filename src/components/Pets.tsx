// Pets (`pets.rs`), as Ella Mobile draws them: a learner's friend, which grows
// as they finish steps, the card on Home that leads to it, and the Friends
// page where they meet Taru, meet a friend on each island they reach, and
// choose which friend is with them. Ella stays as she is, their mentor.
//
// The drawings are the illustrator's own (`lib/petArt.ts`), put inline so
// that a crop is a view of the same box, a friend still to meet is one flat
// shape, and the closet's things (`lib/closetArt.ts`) go in its `wear-`
// groups.

import { useCallback, useEffect, useId, useRef, useState, type CSSProperties } from "react";
import { createPortal } from "react-dom";
import { useSheet } from "./Badges";
import { EllaMascot } from "./EllaMascot";
import { Lock } from "./Glyphs";
import { PetGrew, grewUp, type Growing } from "./PetGrew";
import { ShellGlyph } from "./Quests";
import { THING_ART, type ThingArt } from "../lib/closetArt";
import { PET_FACES, PET_POSES } from "../lib/petArt";
import type { FriendView, HomePet, PetAnimal, PetPage, PetStage, PetView, Standing, StoryEntry } from "../types";

/** How much of the 320 x 420 box a figure shows: all of it, as the stages
 * compare; all of it at the grown size, filling its square, one pet on its
 * own; or its head and shoulders, for a round tile. */
export type PetCrop = "whole" | "fit" | "portrait";

const VIEW: Record<PetCrop, string> = {
  whole: "0 0 320 420",
  fit: "0 50 320 370",
  portrait: "40 112 240 240",
};

/** Each friend's tint, behind its round portrait and on its island: Mobile's
 * `petTint`. */
export const PET_TINT: Record<PetAnimal, string> = {
  leopard: "#edf6e1",
  dodo: "#fff1e4",
  lemur: "#ddf3f0",
  polarbear: "#e6ecfd",
  tortoise: "#f8ebcf",
  devil: "#ffe3ee",
};

/** What each friend is, in a word, as "Baby leopard" says it. */
export const PET_WORD: Record<PetAnimal, string> = {
  leopard: "leopard",
  dodo: "dodo",
  lemur: "lemur",
  polarbear: "polar bear",
  tortoise: "tortoise",
  devil: "Tasmanian devil",
};

/** Each friend's name, for Home, which is sent only the animal. */
export const PET_NAME: Record<PetAnimal, string> = {
  leopard: "Taru",
  dodo: "Pip",
  lemur: "Kiko",
  polarbear: "Nuka",
  tortoise: "Moss",
  devil: "Tilly",
};

const STAGE_WORD: Record<PetStage, string> = { baby: "Baby", young: "Young", grown: "Grown" };

/** The drawing of `animal` at `stage`, cropped, its ids its own as `prefix`'s
 * so two on one page never share a clip. Cropped, it is drawn at the grown
 * size, with its own stage's features, so a baby fills its tile too. Empty
 * for an animal there is no drawing of. */
/** The places on a pet a thing goes, in the order the closet's tabs list
 * them. */
export const SLOTS = ["head", "face", "neck"] as const;

/** A thing the window has no drawing of, as one added since: a plain tag on
 * the head, as Mobile's `ClosetArt` draws it. */
const UNKNOWN_THING: ThingArt = {
  slot: "head",
  back: "",
  front: '<path fill="#C9C4D3" d="M140 90 H180 Q188 90 188 98 V126 Q188 134 180 134 H140 Q132 134 132 126 V98 Q132 90 140 90 Z"/>',
  tile: '<path fill="#C9C4D3" d="M140 90 H180 Q188 90 188 98 V126 Q188 134 180 134 H140 Q132 134 132 126 V98 Q132 90 140 90 Z"/>',
  box: [132, 90, 56, 44],
};

/** The drawing of the thing kept as `id`. */
export function thingArt(id: string): ThingArt {
  return THING_ART[id] ?? UNKNOWN_THING;
}

/** `pose` wearing `wears`, slot by slot: each thing in its slot's group,
 * and whatever it has behind the pet, as a scarf's loop, at the back. */
function dressed(pose: string, wears: Record<string, string>): string {
  let out = pose;
  const back: string[] = [];
  for (const slot of SLOTS) {
    const id = wears[slot];
    if (!id) continue;
    const art = thingArt(id);
    back.push(art.back);
    out = out.replace(`<g id="wear-${slot}" />`, `<g id="wear-${slot}">${art.front}</g>`);
  }
  return out.replace('<g id="wear-back" />', `<g id="wear-back">${back.join("")}</g>`);
}

/** Every id in `markup` and every reference to one made `prefix`'s own, so
 * that two drawings on a page never share one. */
function ownIds(markup: string, prefix: string): string {
  return markup.replace(/ id="([^"]+)"/g, ` id="${prefix}-$1"`).replace(/url\(#([^)]+)\)/g, `url(#${prefix}-$1)`);
}

/** How a friend looks: resting, or as Mobile's other poses have it. */
export type PetFace = "happy" | "excited" | "proud";

/** Where the group whose whole markup is `part` starts and ends in `pose`,
 * by its id: from its `<g` to the `</g>` that closes it. */
function groupAt(pose: string, part: string): [number, number] | null {
  const id = /^<g id="([^"]+)"/.exec(part)?.[1];
  const start = id ? pose.indexOf(`<g id="${id}"`) : -1;
  if (start < 0) return null;
  const tags = /<g\b[^>]*?(\/?)>|<\/g>/g;
  tags.lastIndex = start;
  let depth = 0;
  for (let tag = tags.exec(pose); tag; tag = tags.exec(pose)) {
    if (tag[0] === "</g>") depth -= 1;
    else if (tag[1] !== "/") depth += 1;
    if (depth === 0) return [start, tags.lastIndex];
  }
  return null;
}

/** `pose`, the resting one, with `face`'s own parts in place of its own. */
function withFace(pose: string, animal: PetAnimal, stage: PetStage, face: PetFace): string {
  if (face === "happy") return pose;
  let out = pose;
  for (const part of PET_FACES[animal]?.[stage]?.[face] ?? []) {
    const at = groupAt(out, part);
    if (at) out = out.slice(0, at[0]) + part + out.slice(at[1]);
  }
  return out;
}

export function petMarkup(
  animal: PetAnimal,
  stage: PetStage,
  crop: PetCrop,
  prefix: string,
  wears: Record<string, string> = {},
  face: PetFace = "happy",
): string {
  const resting = PET_POSES[animal]?.[stage];
  if (!resting) return "";
  const pose = withFace(resting, animal, stage, face);
  const sized = crop === "whole" ? pose : pose.replace(/<g id="stage" transform="[^"]*"/, '<g id="stage"');
  return ownIds(dressed(sized, wears), prefix);
}

/** A thing on its own, as its closet tile shows it: all of it fitted to the
 * square, as Mobile's `ThingIcon` draws it; `dim`, one pale shape, a thing
 * still to be earned. */
export function ThingIcon({ id, dim, className }: { id: string; dim?: boolean; className?: string }) {
  const prefix = `thing${useId().replace(/[^a-zA-Z0-9]/g, "")}`;
  const art = thingArt(id);
  const classes = ["thing-icon", dim ? "thing-icon--dim" : "", className ?? ""].filter(Boolean).join(" ");
  return (
    <svg
      className={classes}
      viewBox={art.box.join(" ")}
      preserveAspectRatio="xMidYMid meet"
      aria-hidden="true"
      data-thing={id}
      dangerouslySetInnerHTML={{ __html: ownIds(art.tile, prefix) }}
    />
  );
}

/** A friend as the illustrator draws it: `silhouette` draws it as one flat
 * shape in that colour, a stage or friend still to come. */
export function PetFigure({
  animal,
  stage,
  crop = "whole",
  silhouette,
  wears,
  face = "happy",
  label,
  className,
  at,
}: {
  animal: PetAnimal;
  stage: PetStage;
  crop?: PetCrop;
  silhouette?: string;
  /** What it wears, slot by slot. */
  wears?: Record<string, string>;
  /** How it looks: resting, unless it is excited or proud. */
  face?: PetFace;
  /** What a screen reader says; none leaves it out, as decoration. */
  label?: string;
  className?: string;
  /** Where it stands inside another drawing: its square's top left corner
   * and how wide the square is, in that drawing's own lengths. */
  at?: { x: number; y: number; size: number };
}) {
  const prefix = `pet${useId().replace(/[^a-zA-Z0-9]/g, "")}`;
  const classes = ["pet-figure", silhouette ? "pet-figure--silhouette" : "", className ?? ""].filter(Boolean).join(" ");
  return (
    <svg
      className={classes}
      viewBox={VIEW[crop]}
      preserveAspectRatio="xMidYMid meet"
      x={at?.x}
      y={at?.y}
      width={at?.size}
      height={at?.size}
      role={label ? "img" : undefined}
      aria-label={label}
      aria-hidden={label ? undefined : true}
      data-animal={animal}
      data-stage={stage}
      data-face={face}
      style={
        silhouette || at
          ? ({
              ...(silhouette ? { "--pet-silhouette": silhouette } : {}),
              // Inside a drawing its square is in the drawing's lengths, not
              // the 100% a figure on a page fills.
              ...(at ? { width: at.size, height: at.size } : {}),
            } as CSSProperties)
          : undefined
      }
      dangerouslySetInnerHTML={{ __html: petMarkup(animal, stage, crop, prefix, wears, face) }}
    />
  );
}

/** A friend's head and shoulders in a circle of its tint. */
export function PetPortrait({
  animal,
  stage,
  silhouette,
  wears,
  face,
}: {
  animal: PetAnimal;
  stage: PetStage;
  silhouette?: string;
  wears?: Record<string, string>;
  face?: PetFace;
}) {
  return (
    <span className="pet-portrait" style={{ background: silhouette ? "#f1eef5" : PET_TINT[animal] }}>
      <PetFigure animal={animal} stage={stage} crop="portrait" silhouette={silhouette} wears={wears} face={face} />
    </span>
  );
}

/** What Home's card says of the learner's friend: Mobile's
 * `PetLevelStrip`. */
export function petStripTitle(pet: HomePet | null | undefined, step: number): string {
  if (!pet) return "Meet Taru";
  const name = PET_NAME[pet.animal] ?? "Your friend";
  if (pet.grows_in !== undefined && pet.grows_in > 1) return `${name} grows in ${pet.grows_in} steps`;
  if (pet.grows_on === undefined) return `${name} is with you`;
  return `${name} grows after step ${step}`;
}

/** Home's card for the learner's friend, under their level: its portrait,
 * when it grows, and the level's steps as dots, the one they are on a ring.
 * Before they meet a friend, it introduces Taru. It opens Friends. */
export function PetStrip({
  pet,
  standing,
  onOpen,
}: {
  pet: HomePet | null | undefined;
  standing: Standing | null | undefined;
  onOpen: () => void;
}) {
  const steps = standing?.step_count ?? 5;
  const step = Math.min(Math.max(standing?.step ?? 1, 1), steps);
  const title = petStripTitle(pet, step);
  const level = standing ? `${standing.level_name}, step ${step} of ${steps}.` : "";
  return (
    <button className="card pet-strip" onClick={onOpen} aria-label={`${title}. ${level}`.trim()} data-testid="pet-strip">
      <PetPortrait animal={pet?.animal ?? "leopard"} stage={pet?.stage ?? "baby"} wears={pet?.wears} />
      <span className="pet-strip__text">
        <span className="display pet-strip__title">{title}</span>
        {standing && (
          <span className="pet-strip__steps">
            {Array.from({ length: steps }, (_, index) => {
              const at = index + 1;
              const state = at < step ? "is-done" : at === step ? "is-here" : "";
              return <span key={at} className={`pet-strip__dot ${state}`.trim()} />;
            })}
            <span className="pet-strip__level">{standing.level_name}</span>
          </span>
        )}
      </span>
      <Chevron />
    </button>
  );
}

function Chevron({ size = 16 }: { size?: number }) {
  return (
    <svg className="chevron" viewBox="0 0 24 24" width={size} height={size} aria-hidden="true">
      <path d="M9 6l6 6-6 6" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** A day as the pet's story says it: "24 Nov". */
export function shortDate(day: string): string {
  const [, month, date] = day.split("-").map(Number);
  if (!month || !date) return day;
  return `${date} ${MONTHS[month - 1]}`;
}

/** What a line of the story says: its heading and its line. */
export function storyWords(entry: StoryEntry, name: string): [string, string] {
  switch (entry.kind) {
    case "next":
      return ["Next growth", entry.step ? `Finish “${entry.step}”.` : "Finish your next learning step."];
    case "grew":
      return [`Grew · ${shortDate(entry.on)}`, entry.step ? `You finished “${entry.step}”.` : "You finished a step."];
    case "met":
      return [`You met · ${shortDate(entry.on)}`, `${name} joined your friends.`];
  }
}

/** What the row of friends says under it: a friend to meet, or where the
 * rest wait. */
export function friendsHint(animals: FriendView[]): string | null {
  if (animals.some((friend) => friend.state === "open")) return "You have a new friend to meet.";
  if (animals.some((friend) => friend.state === "locked")) return "Reach each friend’s island to meet them.";
  return null;
}

function meetOn(friend: FriendView): string {
  return friend.island ?? friend.from;
}

/**
 * The Friends page: Ella introduces Taru, then the friend with the learner,
 * the friends to meet and switch to, and its story. `load` reads the page,
 * `choose` keeps a choice and answers with the page after; `onChanged` tells
 * Home a friend was met or chosen; `onNextStep` starts the step the story's
 * Next growth names.
 */
export function PetScreen({
  load,
  choose,
  introduce,
  onBack,
  onChanged = () => {},
  onNextStep,
  onShop,
}: {
  load: () => Promise<PetPage>;
  choose: (animal: PetAnimal, meetOnly: boolean) => Promise<PetPage>;
  /** A friend waiting to be met, for Ella to introduce as the page opens:
   * one on an island a talk crossed to. */
  introduce?: PetAnimal;
  onBack: () => void;
  onChanged?: () => void;
  onNextStep: () => void;
  /** The Shop, where shells dress the friend; none leaves it out. */
  onShop?: () => void;
}) {
  const [page, setPage] = useState<PetPage | null>(null);
  const [error, setError] = useState<string | null>(null);
  // A friend come back to that grew bigger while it was away, celebrated.
  const [away, setAway] = useState<Growing | null>(null);

  const read = useCallback(() => {
    setError(null);
    load().then(setPage, (failed: unknown) => setError(errorText(failed, "Your friends could not be loaded just now.")));
  }, [load]);
  useEffect(read, [read]);

  const chosen = async (animal: PetAnimal, meetOnly: boolean): Promise<string | null> => {
    try {
      const next = await choose(animal, meetOnly);
      setPage(next);
      onChanged();
      const grew = next.grew_away;
      if (grew && grewUp(grew)) setAway({ animal: grew.animal, stage: grew.stage, was: grew.was, away: grew.times });
      return null;
    } catch (failed) {
      return errorText(failed, "That did not work just now. Try again.");
    }
  };

  if (!page) {
    return (
      <div className="screen screen--pets" data-screen="pets">
        <PetHeader title="Friends" onBack={onBack} />
        <div className="pets-loading">
          {error ? (
            <>
              <p>{error}</p>
              <button className="btn btn--violet" onClick={read}>
                Try again
              </button>
            </>
          ) : (
            <p className="pets-loading__wait">Loading your friends…</p>
          )}
        </div>
      </div>
    );
  }
  const taru = page.animals.find((friend) => friend.id === "leopard");
  if (!page.pet) {
    return (
      <div className="screen screen--pets" data-screen="pets">
        <FriendIntroduction
          friend={taru ?? { id: "leopard", name: "Taru", kind: "Sri Lankan leopard", from: "Sri Lanka", state: "open" }}
          onBack={onBack}
          onMeet={() => chosen("leopard", false)}
        />
      </div>
    );
  }
  return (
    <div className="screen screen--pets" data-screen="pets">
      <Story
        page={page}
        pet={page.pet}
        introduce={introduce}
        onBack={onBack}
        onChoose={chosen}
        onNextStep={onNextStep}
        onShop={onShop}
      />
      {away && <PetGrew growing={away} wears={page.pet.wears} onDone={() => setAway(null)} />}
    </div>
  );
}

function errorText(failed: unknown, fallback: string): string {
  const text = typeof failed === "string" ? failed : failed instanceof Error ? failed.message : "";
  return text.trim() || fallback;
}

/** The page's way back, its title, and the learner's shells, which open the
 * Shop where they are spent. */
export function PetHeader({
  title,
  onBack,
  shells,
  onShells,
}: {
  title: string;
  onBack: () => void;
  shells?: number;
  onShells?: () => void;
}) {
  const said = shells === undefined ? "" : `${shells} ${shells === 1 ? "shell" : "shells"}`;
  return (
    <header className="pet-header">
      <button className="pet-header__back" onClick={onBack} aria-label="Back">
        <svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true">
          <path d="M15 6l-6 6 6 6" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      </button>
      <h1 className="display pet-header__title">{title}</h1>
      {shells !== undefined &&
        (onShells ? (
          <button className="pet-header__shells" onClick={onShells} aria-label={`${said}. Open the shop`}>
            <ShellGlyph size={17} />
            <span aria-hidden="true">{shells}</span>
          </button>
        ) : (
          <span className="pet-header__shells" aria-label={said}>
            <ShellGlyph size={17} />
            <span aria-hidden="true">{shells}</span>
          </span>
        ))}
    </header>
  );
}

/** Ella welcomes a friend on its island: Taru, the learner's first, or one
 * met on an island they reached, the friend with them staying with them. */
function FriendIntroduction({
  friend,
  current,
  onBack,
  onMeet,
}: {
  friend: FriendView;
  /** The name of the friend with them; none for their first. */
  current?: string;
  onBack: () => void;
  onMeet: () => Promise<string | null>;
}) {
  const [waiting, setWaiting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const first = current === undefined;
  const away = friend.island ? `, from ${friend.from}` : "";
  const speech = first
    ? "This is Taru! Your new friend will grow as you learn."
    : `Welcome to ${meetOn(friend)}! This is ${friend.name}${away}. ${current} will stay with you.`;
  const meet = async () => {
    if (waiting) return;
    setWaiting(true);
    setError(null);
    const failed = await onMeet();
    setWaiting(false);
    setError(failed);
  };
  return (
    <section className={`friend-intro ${friend.id === "polarbear" ? "is-snowy" : ""}`.trim()} aria-label={first ? "Your first friend" : "A new friend"}>
      <PetHeader title={first ? "Your first friend" : "A new friend"} onBack={onBack} />
      <div className="friend-intro__ella">
        <EllaMascot variant="mentor" scale={0.32} decorative />
        <p className="friend-intro__speech" aria-label={`Ella says, ${speech}`}>
          {speech}
        </p>
      </div>
      <div className="friend-intro__land">
        <PetFigure animal={friend.id} stage="baby" crop="fit" label={friend.name} className="friend-intro__pet" />
      </div>
      <div className="friend-intro__foot">
        <h2 className="display friend-intro__name">{friend.name}</h2>
        <p className="friend-intro__kind">{first ? "Baby leopard" : friend.kind}</p>
        {error && (
          <p className="friend-intro__error" role="alert">
            {error}
          </p>
        )}
        <button className="btn btn--violet btn--block" onClick={meet} disabled={waiting}>
          {waiting ? `Meeting ${friend.name}…` : `Meet ${friend.name}`}
        </button>
      </div>
    </section>
  );
}

/** The friend with the learner, the row of friends, and its story. */
function Story({
  page,
  pet,
  introduce,
  onBack,
  onChoose,
  onNextStep,
  onShop,
}: {
  page: PetPage;
  pet: PetView;
  introduce?: PetAnimal;
  onBack: () => void;
  onChoose: (animal: PetAnimal, meetOnly: boolean) => Promise<string | null>;
  onNextStep: () => void;
  onShop?: () => void;
}) {
  const [meeting, setMeeting] = useState<FriendView | null>(
    () => page.animals.find((friend) => friend.id === introduce && friend.state === "open") ?? null,
  );
  const [switching, setSwitching] = useState<FriendView | null>(null);
  const [saving, setSaving] = useState<FriendView | null>(null);
  const [error, setError] = useState<string | null>(null);

  if (meeting) {
    return (
      <FriendIntroduction
        friend={meeting}
        current={pet.name}
        onBack={() => setMeeting(null)}
        onMeet={async () => {
          const failed = await onChoose(meeting.id, true);
          if (!failed) setMeeting(null);
          return failed;
        }}
      />
    );
  }

  const tap = (friend: FriendView) => {
    if (saving) return;
    if (friend.state === "open") setMeeting(friend);
    else if (friend.state === "met") setSwitching(friend);
  };
  const confirm = async (friend: FriendView) => {
    setSwitching(null);
    setSaving(friend);
    setError(null);
    const failed = await onChoose(friend.id, false);
    setSaving(null);
    setError(failed);
  };

  const met = page.animals.filter((friend) => friend.state === "with" || friend.state === "met").length;
  const status = saving ? `Switching to ${saving.name}…` : error ?? friendsHint(page.animals);
  return (
    <>
      <PetHeader title="Friends" onBack={onBack} shells={page.shells} onShells={onShop} />
      <div className="pets-body">
        <section className="pet-scene" style={{ "--pet-tint": PET_TINT[pet.animal] } as CSSProperties}>
          <div className="pet-scene__words">
            <p className="mono pet-scene__eyebrow">WITH YOU</p>
            <h2 className="display pet-scene__name">{pet.name}</h2>
            <p className="pet-scene__stage">
              {STAGE_WORD[pet.stage]} {PET_WORD[pet.animal] ?? pet.kind}
            </p>
            {pet.from && <p className="pet-scene__from">{pet.from}</p>}
            {onShop && (
              <button className="pet-scene__shop" onClick={onShop}>
                Visit shop
                <Chevron size={13} />
              </button>
            )}
          </div>
          <PetFigure
            animal={pet.animal}
            stage={pet.stage}
            crop="fit"
            wears={pet.wears}
            label={pet.name}
            className="pet-scene__pet"
          />
        </section>

        <section className="pet-friends" aria-labelledby="pet-friends-heading">
          <div className="pet-friends__head">
            <h3 className="display" id="pet-friends-heading">
              Your friends
            </h3>
            <span className="pet-friends__count">
              {met} of {page.animals.length} met
            </span>
          </div>
          <ul className="pet-friends__row">
            {page.animals.map((friend) => (
              <li key={friend.id}>
                <FriendTile friend={friend} onTap={saving ? undefined : () => tap(friend)} />
              </li>
            ))}
          </ul>
          {status && (
            <p className={`pet-friends__hint ${error && !saving ? "is-error" : ""}`.trim()} aria-live="polite">
              {status}
            </p>
          )}
        </section>

        {pet.story.length > 0 && (
          <section className="pet-story" aria-labelledby="pet-story-heading">
            <h3 className="display" id="pet-story-heading">
              {pet.name}’s story
            </h3>
            <ol className="pet-story__lines">
              {pet.story.map((entry, index) => (
                <StoryLine
                  key={`${entry.kind}-${index}`}
                  entry={entry}
                  animal={pet.animal}
                  name={pet.name}
                  onTap={entry.kind === "next" ? onNextStep : undefined}
                />
              ))}
            </ol>
          </section>
        )}
      </div>
      {switching && (
        <SwitchConfirmation
          current={pet}
          friend={switching}
          onSwitch={() => confirm(switching)}
          onKeep={() => setSwitching(null)}
        />
      )}
    </>
  );
}

/** A friend in the row: its head and shoulders in a circle, its name, and
 * what a tap does. */
function FriendTile({ friend, onTap }: { friend: FriendView; onTap?: () => void }) {
  const locked = friend.state === "locked";
  const note = { with: "With you", open: "Meet", met: "Switch", locked: meetOn(friend) || "Locked" }[friend.state];
  const grewAway = friend.state === "met" && (friend.grew_away ?? 0) > 0;
  const label = {
    with: `${friend.name}, with you`,
    met: grewAway
      ? `${friend.name} grew while you were away. Have ${friend.name} with you`
      : `${friend.name}. Have ${friend.name} with you`,
    open: `${friend.name}. Meet ${friend.name}`,
    locked: `Meet ${friend.name} in ${meetOn(friend)}`,
  }[friend.state];
  const tappable = friend.state === "met" || friend.state === "open";
  return (
    <button
      className={`friend-tile is-${friend.state}`}
      onClick={tappable ? onTap : undefined}
      disabled={!tappable || !onTap}
      aria-label={label}
      aria-pressed={friend.state === "with" ? true : undefined}
      data-friend={friend.id}
    >
      <span className="friend-tile__circle">
        <PetPortrait animal={friend.id} stage={friend.stage ?? "baby"} silhouette={locked ? "#d9d3e3" : undefined} />
        {grewAway && <span className="friend-tile__star" aria-hidden="true" data-testid="friend-grew-away" />}
        {locked && (
          <span className="friend-tile__lock" aria-hidden="true">
            <Lock size={13} />
          </span>
        )}
      </span>
      <span className="friend-tile__name">{friend.name}</span>
      <span className="friend-tile__note">{note}</span>
    </button>
  );
}

/** A line of the story: the pet as it was, or will be, in a circle on the
 * line that joins them, and what happened. Next growth starts the step. */
function StoryLine({
  entry,
  animal,
  name,
  onTap,
}: {
  entry: StoryEntry;
  animal: PetAnimal;
  name: string;
  onTap?: () => void;
}) {
  const [head, text] = storyWords(entry, name);
  const next = entry.kind === "next";
  const body = (
    <>
      <span className={`pet-story__portrait ${next ? "is-next" : ""}`.trim()}>
        <PetFigure animal={animal} stage={entry.stage} crop="portrait" silhouette={next ? "#d9c9f0" : undefined} />
      </span>
      <span className="pet-story__words">
        <span className={`display pet-story__head ${next ? "is-next" : ""}`.trim()}>{head}</span>
        <span className="pet-story__text">{text}</span>
      </span>
      {onTap && <Chevron size={14} />}
    </>
  );
  return (
    <li className="pet-story__line">
      {onTap ? (
        <button className="pet-story__button" onClick={onTap} aria-label={`${head}. ${text} Start it`}>
          {body}
        </button>
      ) : (
        <div className="pet-story__button">{body}</div>
      )}
    </li>
  );
}

/** Asks before another friend takes the place of the one with the learner.
 * A sheet over the window as the others are (`useSheet`): portalled beside
 * the app, which goes inert behind it, focus on Switch and Tab kept inside,
 * Escape keeps the friend, and focus goes back to the friend's tile. */
function SwitchConfirmation({
  current,
  friend,
  onSwitch,
  onKeep,
}: {
  current: PetView;
  friend: FriendView;
  onSwitch: () => void;
  onKeep: () => void;
}) {
  const action = `Switch to ${friend.name}`;
  const heading = useId();
  const card = useRef<HTMLDivElement>(null);
  const first = useRef<HTMLButtonElement>(null);
  const keepNow = useRef(onKeep);
  keepNow.current = onKeep;
  useSheet(card, first, keepNow);
  return createPortal(
    <div className="pet-confirm" role="presentation" onClick={onKeep}>
      <div
        ref={card}
        className="pet-confirm__sheet"
        role="dialog"
        aria-modal="true"
        aria-labelledby={heading}
        onClick={(event) => event.stopPropagation()}
      >
        <section className="pet-scene" style={{ "--pet-tint": PET_TINT[friend.id] } as CSSProperties}>
          <div className="pet-scene__words">
            <h2 className="display" id={heading}>
              {action}?
            </h2>
            <p>
              {friend.name} will be your active friend. You can switch back to {current.name} anytime.
            </p>
          </div>
          <PetFigure
            animal={friend.id}
            stage={friend.stage ?? "baby"}
            crop="fit"
            wears={current.wears}
            className="pet-scene__pet"
          />
        </section>
        <button ref={first} className="btn btn--violet btn--block" onClick={onSwitch}>
          {action}
        </button>
        <button className="btn btn--light btn--block pet-confirm__keep" onClick={onKeep}>
          Keep {current.name}
        </button>
      </div>
    </div>,
    document.body,
  );
}
