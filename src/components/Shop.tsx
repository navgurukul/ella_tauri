// The Shop (`pets.rs`'s closet), as Ella Mobile's `ClosetScreen` works: the
// learner's friend, large, wearing what it wears, and beside it everything it
// can wear, a tab for each place on it. A click on a thing from the shop, or
// one still to earn, tries it on, and a thing from the shop tried on is then
// bought in its own tile; a click on one of the learner's own puts it on, or
// takes it off. A change shows at once, while it is kept, and goes back as it
// was, saying why, should it be refused.

import { useCallback, useEffect, useState, type CSSProperties } from "react";
import { Lock } from "./Glyphs";
import { PET_TINT, PetFigure, PetHeader, SLOTS, ThingIcon } from "./Pets";
import { ShellGlyph } from "./Quests";
import type { ClosetThing, PetPage, ThingState } from "../types";

type Slot = (typeof SLOTS)[number];

/** Each place's tab, as Mobile labels it. */
const SLOT_LABEL: Record<Slot, string> = { head: "Head", face: "Face", neck: "Neck" };

/** A change to what the pet wears, as the Shop shows it while it is kept:
 * `wear` in `slot`, or nothing there; and the shells it spends. */
interface Change {
  slot: string;
  wear: string | null;
  spend: number;
}

/** `thing`'s state with `change` made. */
function shown(thing: ClosetThing, change: Change | null): ThingState {
  if (!change || thing.slot !== change.slot) return thing.state;
  if (thing.id === change.wear) return "wearing";
  return thing.state === "wearing" ? "yours" : thing.state;
}

/** `things` in the places they had when the learner first changed something
 * here, so a tile never moves under the pointer; any new since, after them. */
function inPlace(things: ClosetThing[], places: Map<string, number> | null): ClosetThing[] {
  if (!places) return things;
  return things
    .map((thing, index) => [places.get(thing.id) ?? places.size + index, thing] as const)
    .sort((a, b) => a[0] - b[0])
    .map(([, thing]) => thing);
}

function errorText(failed: unknown, fallback: string): string {
  const text = typeof failed === "string" ? failed : failed instanceof Error ? failed.message : "";
  return text.trim() || fallback;
}

export function ShopScreen({
  load,
  buy,
  wear,
  onBack,
  onMeet,
  onChanged = () => {},
}: {
  load: () => Promise<PetPage>;
  buy: (item: string) => Promise<PetPage>;
  wear: (item: string | null, slot: string | null) => Promise<PetPage>;
  onBack: () => void;
  /** Before the learner has a friend: Friends, to meet Taru. */
  onMeet: () => void;
  onChanged?: () => void;
}) {
  const [page, setPage] = useState<PetPage | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const [tab, setTab] = useState<Slot>("head");
  const [picked, setPicked] = useState<string | null>(null);
  const [change, setChange] = useState<Change | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [places, setPlaces] = useState<Map<string, number> | null>(null);

  const read = useCallback(() => {
    setFailed(null);
    load().then(setPage, (why: unknown) => setFailed(errorText(why, "The shop could not be loaded just now.")));
  }, [load]);
  useEffect(read, [read]);

  if (!page) {
    return (
      <div className="screen screen--pets screen--shop" data-screen="shop">
        <PetHeader title="Shop" onBack={onBack} />
        <div className="pets-loading">
          {failed ? (
            <>
              <p>{failed}</p>
              <button className="btn btn--violet" onClick={read}>
                Try again
              </button>
            </>
          ) : (
            <p className="pets-loading__wait">Loading the shop…</p>
          )}
        </div>
      </div>
    );
  }
  const pet = page.pet;
  if (!pet) {
    return (
      <div className="screen screen--pets screen--shop" data-screen="shop">
        <PetHeader title="Shop" onBack={onBack} />
        <div className="pets-loading">
          <button className="btn btn--violet" onClick={onMeet}>
            Meet Taru
          </button>
        </div>
      </div>
    );
  }

  /** Shows `next` at once while `send` keeps it; refused, the Shop goes back
   * as it was, and says why. */
  const send = async (next: Change, keep: () => Promise<PetPage>) => {
    if (change) return;
    const tried = picked;
    setPlaces((kept) => kept ?? new Map(page.closet.map((thing, index) => [thing.id, index])));
    setChange(next);
    setPicked(null);
    setError(null);
    try {
      setPage(await keep());
      onChanged();
    } catch (why) {
      setError(errorText(why, "That did not work just now. Try again."));
      setPicked(tried);
    }
    setChange(null);
  };

  const tap = (thing: ClosetThing) => {
    switch (thing.state) {
      case "wearing":
        void send({ slot: thing.slot, wear: null, spend: 0 }, () => wear(null, thing.slot));
        return;
      case "yours":
        void send({ slot: thing.slot, wear: thing.id, spend: 0 }, () => wear(thing.id, null));
        return;
      default:
        setPicked((was) => (was === thing.id ? null : thing.id));
        setError(null);
    }
  };

  const slots = (page.slots as Slot[]).filter((slot) => SLOTS.includes(slot));
  const current = slots.includes(tab) ? tab : slots[0];
  const things = inPlace(
    page.closet.filter((thing) => thing.slot === current),
    places,
  );
  const tried = page.closet.find((thing) => thing.id === picked);
  const shells = page.shells - (change?.spend ?? 0);
  // The pet wears the change on its way, and tries on the thing picked over
  // what it has in that slot.
  const wears = { ...pet.wears };
  if (change) {
    if (change.wear) wears[change.slot] = change.wear;
    else delete wears[change.slot];
  }
  if (tried) wears[tried.slot] = tried.id;

  return (
    <div className="screen screen--pets screen--shop" data-screen="shop">
      <PetHeader title="Shop" onBack={onBack} shells={shells} />
      <div className="shop-body">
        <section
          className="shop-preview"
          style={{ "--pet-tint": PET_TINT[pet.animal] } as CSSProperties}
          aria-label={tried ? `${pet.name}, trying on ${tried.name}` : pet.name}
        >
          <PetFigure animal={pet.animal} stage={pet.stage} crop="fit" wears={wears} className="shop-preview__pet" />
        </section>

        <section className="shop-panel">
          {error && (
            <p className="shop-panel__error" role="alert">
              {error}
            </p>
          )}
          <div className="shop-tabs" role="tablist" aria-label="Where it goes">
            {slots.map((slot) => (
              <button
                key={slot}
                role="tab"
                aria-selected={slot === current}
                className={`shop-tab ${slot === current ? "is-current" : ""}`.trim()}
                onClick={() => {
                  setTab(slot);
                  setPicked(null);
                  setError(null);
                }}
              >
                {SLOT_LABEL[slot]}
              </button>
            ))}
          </div>
          {things.length === 0 ? (
            <p className="shop-panel__empty">No items in this category yet.</p>
          ) : (
            <ul className="shop-grid" role="tabpanel" aria-label={SLOT_LABEL[current]}>
              {things.map((thing) => (
                <ShopTile
                  key={thing.id}
                  thing={thing}
                  state={shown(thing, change)}
                  shells={shells}
                  picked={picked === thing.id}
                  onTap={() => tap(thing)}
                  onBuy={() =>
                    void send({ slot: thing.slot, wear: thing.id, spend: thing.price ?? 0 }, () => buy(thing.id))
                  }
                />
              ))}
            </ul>
          )}
        </section>
      </div>
    </div>
  );
}

/** A thing: its drawing and its name, then only what the learner needs, as
 * Mobile's tile shows it. A price, red when they have too few shells, or the
 * Buy button in its place once it is tried on; a lock and what unlocks it; a
 * tick on what the pet wears; and nothing on the rest of their own. */
function ShopTile({
  thing,
  state,
  shells,
  picked,
  onTap,
  onBuy,
}: {
  thing: ClosetThing;
  state: ThingState;
  shells: number;
  picked: boolean;
  onTap: () => void;
  onBuy: () => void;
}) {
  const locked = state === "locked";
  const wearing = state === "wearing";
  const price = state === "open" ? thing.price ?? null : null;
  const short = price !== null && price > shells;
  const buying = picked && price !== null && !short;
  const [label, hint] =
    state === "wearing"
      ? [`${thing.name}, wearing`, "Takes it off"]
      : state === "yours"
        ? [`${thing.name}, yours`, "Puts it on"]
        : state === "locked"
          ? [`${thing.name}, locked: ${thing.badge ?? "not yet"}`, "Tries it on"]
          : price === null
            ? [thing.name, "Tries it on"]
            : [
                `${thing.name}, ${price} shells${short ? `, ${price - shells} more than you have` : ""}`,
                "Tries it on",
              ];
  const well = locked ? "is-locked" : price !== null ? "is-shop" : "is-yours";
  return (
    <li
      className={`shop-tile ${picked ? "is-picked" : ""} ${wearing ? "is-wearing" : ""}`.replace(/\s+/g, " ").trim()}
      data-thing={thing.id}
    >
      <button
        className="shop-tile__main"
        onClick={onTap}
        aria-label={label}
        aria-description={hint}
        aria-pressed={picked || wearing}
      >
        <span className={`shop-tile__well ${well}`} aria-hidden="true">
          <ThingIcon id={thing.id} />
        </span>
        <span className="shop-tile__name" aria-hidden="true">
          {thing.name}
        </span>
        {/* The price keeps its room while Buy takes its place, so that
            trying a thing on moves nothing, as on Mobile. */}
        {price !== null && (
          <span
            className={`shop-tile__price ${short ? "is-short" : ""} ${buying ? "is-hidden" : ""}`.replace(/\s+/g, " ").trim()}
            aria-hidden="true"
          >
            <ShellGlyph size={15} />
            {price}
          </span>
        )}
        {locked && (
          <span className="shop-tile__badge" aria-hidden="true">
            <Lock size={12} />
            {thing.badge ?? "Locked"}
          </span>
        )}
      </button>
      {buying && (
        <button className="shop-tile__buy" onClick={onBuy} aria-label={`Buy ${thing.name} for ${price} shells`}>
          Buy <ShellGlyph size={14} />
          {price}
        </button>
      )}
      {wearing && (
        <span className="shop-tile__worn" aria-hidden="true" data-testid="shop-worn">
          <svg viewBox="0 0 12 12" width="11" height="11">
            <path d="M2.5 6.2l2.3 2.3 4.7-5" fill="none" stroke="#fff" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
          </svg>
        </span>
      )}
    </li>
  );
}
