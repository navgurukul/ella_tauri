/**
 * "Taru grew!" (#349): the learner's pet growing bigger, Ella Mobile's
 * `pet_grew.dart`, over the whole window. Played on the way out of the
 * recap of a talk that made the pet a new stage, and on coming back to a
 * friend that grew while it was away.
 *
 * The lights go down to a night of the pet's own colour, "Taru is growing…"
 * shows, light gathers in it till it glows gold, and it flickers between its
 * old size and its new one, faster and faster, shaking; then it springs up
 * bigger, the light bursts out of it over its world again, to confetti, and
 * the words come. It is itself all through, in its own colours and face.
 * Reduced motion shows how it ends, without the confetti.
 */
import { useEffect, useRef, useState } from "react";
import type { CSSProperties } from "react";
import { createPortal } from "react-dom";
import type { PetAnimal, PetStage } from "../types";
import { PET_NAME, PET_TINT, PET_WORD, PetFigure } from "./Pets";
import type { PetFace } from "./Pets";

/** A growing to celebrate: a talk's, or a friend's while it was away. */
export interface Growing {
  animal: PetAnimal;
  stage: PetStage;
  was: PetStage;
  /** How many times it grew while away; absent for a talk's growing. */
  away?: number;
}

/** When it pops up, when it hops before the lights go down, and the moment
 * it grows, bursting out bigger, from when it opens, in milliseconds. */
const IN_MS = 150;
const READY_MS = 650;
export const PEAK_MS = 2100;
/** Each time it shows its other size as it nears growing. */
const FLICKER_MS = [1600, 1760, 1880, 1970, 2030, 2070, 2095];
/** When it looks proud of itself, and then excited again, as it hops. */
const PROUD_UNTIL_MS = PEAK_MS + 900;
/** When Continue comes, the words in before it. */
export const CONTINUE_MS = PEAK_MS + 1100;

/** Its colour, which its friend card's wash is a pale one of (Mobile's `accent`). */
const ACCENT: Record<PetAnimal, string> = {
  lemur: "#12a594",
  polarbear: "#5b7def",
  dodo: "#ff7a00",
  leopard: "#68b506",
  tortoise: "#4e8a3a",
  devil: "#ff3181",
};

const STAGE_WORD: Record<PetStage, string> = { baby: "Baby", young: "Young", grown: "Grown" };

export function growingTitle(growing: Growing): string {
  const name = PET_NAME[growing.animal] ?? "Your friend";
  if (growing.away) return `${name} grew while you were away!`;
  return growing.stage === "grown" ? `${name} is all grown up!` : `${name} grew!`;
}

export function growingLine(growing: Growing): string {
  const name = PET_NAME[growing.animal] ?? "your friend";
  return growing.away
    ? "Every step you finish helps all your friends grow."
    : `You finished a step, so ${name} grew.`;
}

function stillMotion(): boolean {
  return typeof window !== "undefined" && window.matchMedia?.("(prefers-reduced-motion: reduce)").matches === true;
}

/** One burst of confetti, the same every time: each piece's way out, turn,
 * colour and size. */
const CONFETTI = (() => {
  let seed = 19;
  const next = () => {
    seed = (seed * 16807) % 2147483647;
    return seed / 2147483647;
  };
  const colours = ["#ffc233", "#ff3181", "#5b7def", "#12a594", "#ff7a00", "#9b5de5"];
  return Array.from({ length: 36 }, (_, index) => {
    const angle = -Math.PI / 2 + (next() - 0.5) * Math.PI * 1.3;
    const reach = 180 + next() * 260;
    return {
      x: Math.round(Math.cos(angle) * reach),
      y: Math.round(Math.sin(angle) * reach),
      fall: Math.round(220 + next() * 220),
      turn: Math.round((next() - 0.5) * 900),
      colour: colours[index % colours.length],
      wide: next() > 0.5,
      delay: Math.round(next() * 120),
    };
  });
})();

/**
 * The celebration of `growing`, over the whole window: the pet, wearing
 * `wears`, as it grows. Continue, once, closes it.
 */
export function PetGrew({
  growing,
  wears,
  onDone,
}: {
  growing: Growing;
  wears?: Record<string, string>;
  onDone: () => void;
}) {
  const [still] = useState(stillMotion);
  // How it is drawn now: as it was, until it grows, but for each flicker.
  const [bigger, setBigger] = useState(still);
  const [face, setFace] = useState<PetFace>(still ? "excited" : "happy");
  const [grown, setGrown] = useState(still);
  const [canGo, setCanGo] = useState(still);
  const stage = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const left = useRef(false);
  const done = useRef(onDone);
  done.current = onDone;

  // Over the whole window, as the chest's celebration is: the app behind it
  // inert, and focus back to what had it once it goes.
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
    if (still) return undefined;
    const timers = [
      window.setTimeout(() => setFace("excited"), READY_MS),
      ...FLICKER_MS.map((at) => window.setTimeout(() => setBigger((shown) => !shown), at)),
      window.setTimeout(() => {
        setBigger(true);
        setGrown(true);
        setFace("proud");
      }, PEAK_MS),
      window.setTimeout(() => setFace("excited"), PROUD_UNTIL_MS),
      window.setTimeout(() => setCanGo(true), CONTINUE_MS),
    ];
    return () => timers.forEach((timer) => window.clearTimeout(timer));
  }, [still]);

  useEffect(() => {
    if (canGo) button.current?.focus();
  }, [canGo]);

  const leave = () => {
    if (left.current) return;
    left.current = true;
    done.current();
  };

  const name = PET_NAME[growing.animal] ?? "Your friend";
  const title = growingTitle(growing);
  const look = {
    "--pet-tint": PET_TINT[growing.animal],
    "--pet-accent": ACCENT[growing.animal],
    "--peak": `${PEAK_MS}ms`,
  } as CSSProperties;
  return createPortal(
    <div
      ref={stage}
      tabIndex={-1}
      className={`pet-grew${grown ? " is-grown" : ""}${still ? " is-still" : ""}`}
      style={look}
      role="dialog"
      aria-modal="true"
      aria-label={title}
      data-testid="pet-grew"
    >
      <div className="pet-grew__night" aria-hidden="true" />
      <div className="pet-grew__rays" aria-hidden="true" />
      <div className="pet-grew__burst" aria-hidden="true" />
      <div className="pet-grew__middle">
        <div className="pet-grew__glow" aria-hidden="true" />
        <div className="pet-grew__pop">
          <div className="pet-grew__hop">
            <div className="pet-grew__shake">
              <PetFigure
                animal={growing.animal}
                stage={bigger ? growing.stage : growing.was}
                crop="whole"
                wears={wears}
                face={face}
                className="pet-grew__pet"
              />
            </div>
          </div>
        </div>
        {!still && (
          <div className="pet-grew__confetti" aria-hidden="true">
            {CONFETTI.map((piece, index) => (
              <span
                key={index}
                className={piece.wide ? "is-wide" : undefined}
                style={
                  {
                    "--x": `${piece.x}px`,
                    "--y": `${piece.y}px`,
                    "--fall": `${piece.fall}px`,
                    "--turn": `${piece.turn}deg`,
                    "--c": piece.colour,
                    "--d": `${piece.delay}ms`,
                  } as CSSProperties
                }
              />
            ))}
          </div>
        )}
      </div>
      <p className="display pet-grew__teaser" aria-hidden="true">
        {name} is growing…
      </p>
      <div className="pet-grew__words">
        <h2 className="display pet-grew__title">{title}</h2>
        <p className="display pet-grew__stage" data-testid="pet-grew-stage">
          {STAGE_WORD[growing.stage]} {PET_WORD[growing.animal]}
        </p>
        <p className="pet-grew__line">{growingLine(growing)}</p>
        <button
          ref={button}
          className="btn btn--violet pet-grew__continue"
          onClick={leave}
          tabIndex={canGo ? 0 : -1}
          aria-hidden={canGo ? undefined : true}
        >
          Continue
        </button>
      </div>
    </div>,
    document.body,
  );
}

/** Whether `growing` made the pet a new stage, the only growing to celebrate. */
export function grewUp(growing: Pick<Growing, "stage" | "was">): boolean {
  return growing.stage !== growing.was;
}
