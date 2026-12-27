/**
 * The learner's own stop on the island map, from Ella Mobile's
 * `island_stop.dart` and the map's `_GoMarker` (option 1a on the "Ella
 * Island Checkpoints" board): a chunky round button on the trail, on a lip,
 * with the learner's avatar in it; a ring round it that fills in the
 * island's colour as they have the stop's talks; and Ella's face on a badge
 * for the lesson that comes after them. Once her lesson is ready Ella stands
 * on the stop herself, happy, with no button round her, and hops three
 * times. Once the path is walked the learner waits on its last stop: their
 * button, its ring full, a tick on its badge. Beside it, a tag says what is
 * next, and the stop starts it. Once the learner has a pet, it stands on a
 * stone on their stop in their button's place (Mobile's #349), Ella still
 * taking the stop once her lesson is ready.
 *
 * The stops ahead and those cleared are drawn with the trail
 * (`islandArt/trailStone.ts`). Lengths are the map's own points, from the
 * stop's middle.
 */
import { useEffect, useId, useMemo, useRef, type KeyboardEvent } from "react";
import { MAP, type IslandLook } from "../lib/islandLook";
import { ArtCanvas } from "../lib/islandArt/canvas";
import { StopButton, TrailStonePaint, type StopState } from "../lib/islandArt/trailStone";
import type { Avatar } from "../lib/avatar";
import type { HomePet } from "../types";
import { IslandArt } from "./IslandArt";
import { AvatarRisingIn } from "./LearnerAvatar";
import { PetFigure } from "./Pets";

const INK = "#262626";
const WHITE = "#FFFFFF";

/** The learner's button on the map (`StopButtonSize.map`): 68 across, on a
 * lip 6 deep, with a white rim of 1 round its ring of talks, 5 wide, and a
 * badge on its lower right. */
const BUTTON = { radius: 34, lip: 6, rim: 1, ring: 5, badge: 12, badgeAt: [26, 25] as const };
const RING = BUTTON.radius - BUTTON.rim;
const WINDOW = RING - BUTTON.ring - 2;

/** The room the tag is centred in, on an island whose trail is fitted to
 * its stops (all of them, on the laptop), and how far it keeps from the
 * map's edges. */
const TAG_SPACE = 124;
const TAG_EDGE = 4;

/** The learner's pet on their stop (`IslandStopButton`'s friend): as wide
 * as the button, in its place, on a walked stone stretched under its feet,
 * the stone's middle `stoneBelow` under the stop's. */
const FRIEND = { size: 2 * BUTTON.radius, stoneBelow: 30, stretch: [2.3, 1.15] as const, turn: -0.06 };

/** Whether the learner's pet stands on their stop in `state`: not once
 * Ella's lesson is ready, when she does; nor on Andaman's last stop while
 * it waits, as on Mobile, where their button stays. */
export function petStands(pet: StopPet | null | undefined, state: MyStopState, look: IslandLook): boolean {
  if (!pet || state === "ready") return false;
  return look.name !== "Andaman" || state === "current";
}

/** The still moment before Ella's hops, and the hops, in milliseconds. */
const HOP_WAIT = 400;
const HOP = 1500;

export type MyStopState = Extract<StopState, "current" | "ready" | "waiting">;

/** The learner's pet as their stop draws it: which, how grown, and what it
 * wears. */
export type StopPet = Pick<HomePet, "animal" | "stage" | "wears">;

/** What the tag on the learner's stop says, and what the stop does. A
 * stop waiting on the island's goals plays the island's game once it is
 * all that is left (`game`, what playing it says: "Play Guess it"), else
 * starts Ella's lesson when one is `ready`, as the map's own button does,
 * and says so. While a `step` comes before her lesson (Mobile's
 * `stepNext`), the stop is still the learner's and its tag names the step,
 * "Quick practice", in place of the count of talks, which is none. */
export function goLabel(
  state: MyStopState,
  talksLeft: number | undefined,
  ready = false,
  game: string | null = null,
  step?: string,
): { tag: string | null; label: string } {
  if (state === "ready") return { tag: "Start the lesson", label: "Start the lesson with Ella" };
  if (state === "waiting" && game) return { tag: game, label: game };
  if (step && (state === "current" || ready)) return { tag: step, label: `Start ${step.toLowerCase()}` };
  if (state === "waiting") return ready ? { tag: "Start the lesson", label: "Start the lesson" } : { tag: "Start talking", label: "Start talking" };
  // With no count sent there is nothing to count down: `part` 0 alone would
  // read as two talks to go.
  const tag = talksLeft === undefined ? null : `${talksLeft} more ${talksLeft === 1 ? "talk" : "talks"}`;
  return { tag, label: "Start a talk" };
}

/** Where the tag on stop `k` goes, from the stop at `x`: where the island
 * puts it, moved out till it clears the button, and kept on the map
 * (`IslandMapLayout.tagOffset`). Without the island's own, above the stop
 * where the next stop is just below it, else below. A waiting stop's tag
 * with a lesson `ready` says what Ella's does, so it is as wide; so is one
 * naming the `step` before her lesson, "Quick practice" (Mobile's
 * `tagSize`). */
export function tagOffset(
  look: IslandLook,
  stops: Array<[number, number]>,
  k: number,
  state: StopState,
  ready = false,
  step = false,
): [number, number] {
  const [x, y] = stops[k];
  const wide = state === "ready" || (state === "waiting" && ready) || (step && state !== "ahead" && state !== "cleared");
  let offset: [number, number];
  if (look.tagOffsets.length === stops.length) {
    offset = look.tagOffsets[k];
  } else {
    const next = stops[k + 1];
    const width = wide ? 124 : 96;
    const above =
      next === undefined ||
      (Math.abs(next[0] - x) < width / 2 + 32 && next[1] > y + 8 && next[1] < y + 96);
    offset = [0, above ? -54 : 52];
  }
  return StopButton.clearTag(
    offset,
    state,
    wide ? [StopButton.tagSize("ready")[0], StopButton.tagSize(state)[1]] : StopButton.tagSize(state),
    TAG_EDGE + TAG_SPACE / 2 - x,
    MAP.width - TAG_EDGE - TAG_SPACE / 2 - x,
  );
}

/** Where Ella is at `g`, from 0 to 1 through her hops: how far off the
 * ground, in shares of `StopButton.lift` (the first hop, `peak`, the
 * highest), and how much she flattens as she crouches and lands
 * (`IslandStopButton.bounce`). */
export function ellaBounce(g: number): { rise: number; squash: number } {
  const arc = (from: number, to: number, height: number) => {
    if (g <= from || g >= to) return 0;
    const t = (g - from) / (to - from);
    return height * 4 * t * (1 - t);
  };
  const press = (from: number, to: number, depth: number) => {
    if (g <= from || g >= to) return 0;
    const swell = Math.sin((Math.PI * (g - from)) / (to - from));
    return depth * swell * swell;
  };
  return {
    rise: arc(0.08, 0.36, StopButton.peak) + arc(0.42, 0.66, 0.2) + arc(0.71, 0.88, 0.11),
    squash: press(0, 0.1, 0.1) + press(0.34, 0.44, 0.12) + press(0.64, 0.73, 0.1) + press(0.86, 1, 0.06),
  };
}

/** An id fit for `url(#…)`. */
function useSvgId(prefix: string): string {
  return `${prefix}-${useId().replace(/[^a-zA-Z0-9_-]/g, "")}`;
}

/**
 * The learner's stop at `at`, with its tag: their button, or Ella herself
 * once her lesson is ready. Pressing it starts what the tag says.
 */
export function IslandGoStop({
  at,
  state,
  share,
  look,
  avatar,
  pet = null,
  tag,
  tagAt,
  label,
  busy,
  onGo,
}: {
  at: [number, number];
  state: MyStopState;
  /** How much of the ring is filled, from 0 to 1. */
  share: number;
  look: IslandLook;
  avatar: Avatar;
  /** The learner's pet, as it is and what it wears, once they have one. */
  pet?: StopPet | null;
  tag: string | null;
  /** The tag's middle, from the stop. */
  tagAt: [number, number];
  label: string;
  busy: boolean;
  onGo: () => void;
}) {
  const [x, y] = at;
  const go = () => {
    if (!busy) onGo();
  };
  const onKey = (event: KeyboardEvent<SVGGElement>) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      go();
    }
  };
  const pill = state === "waiting" ? "is-waiting" : state === "ready" ? "is-ready" : "";
  return (
    <g className={`island-stop is-${state}`} data-state={state}>
      <g
        className="island-go"
        role="button"
        tabIndex={0}
        aria-label={label}
        aria-disabled={busy || undefined}
        onClick={go}
        onKeyDown={onKey}
      >
        {/* What takes the press: the button's box, Ella's hops and all. */}
        <circle cx={x} cy={y} r={BUTTON.radius + 6} className="island-go__hit" />
        <circle cx={x} cy={y} r={BUTTON.radius + 5} className="island-go__focus" />
        {state === "ready" ? (
          <IslandElla at={at} />
        ) : pet && petStands(pet, state, look) ? (
          <StopFriend at={at} look={look} pet={pet} />
        ) : (
          <StopFace at={at} color={look.color} share={state === "waiting" ? 1 : share} avatar={avatar} tick={state === "waiting"} />
        )}
      </g>
      {tag && (
        <foreignObject
          x={x + tagAt[0] - TAG_SPACE / 2}
          y={y + tagAt[1] - 12}
          width={TAG_SPACE}
          height={24}
          className="island-tag"
          aria-hidden="true"
        >
          <div className="island-tag__room">
            <span className={`island-tag__pill ${pill}`.trim()} style={state === "waiting" ? { background: look.deep } : undefined}>
              {tag}
            </span>
          </div>
        </foreignObject>
      )}
    </g>
  );
}

/** The learner's pet standing on their stop, on a stone of the trail's
 * walked stretch, in the island's colours. */
function StopFriend({
  at: [x, y],
  look,
  pet,
}: {
  at: [number, number];
  look: IslandLook;
  pet: StopPet;
}) {
  const stone = useMemo(() => {
    const canvas = new ArtCanvas();
    canvas.translate(x, y + FRIEND.stoneBelow);
    canvas.scale(FRIEND.stretch[0], FRIEND.stretch[1]);
    TrailStonePaint.walked(look.color, look.deep).draw(canvas, [0, 0], FRIEND.turn, 0);
    return canvas.marks;
  }, [x, y, look.color, look.deep]);
  const half = FRIEND.size / 2;
  return (
    <g className="island-go__friend" data-animal={pet.animal} data-stage={pet.stage}>
      <IslandArt marks={stone} />
      <PetFigure
        animal={pet.animal}
        stage={pet.stage}
        wears={pet.wears}
        crop="fit"
        at={{ x: x - half, y: y - half, size: FRIEND.size }}
      />
    </g>
  );
}

/** The button's lip and face, its ring of talks, the learner's avatar in
 * its window, and its badge: Ella's face, or once the path is walked a tick. */
function StopFace({
  at: [x, y],
  color,
  share,
  avatar,
  tick,
}: {
  at: [number, number];
  color: string;
  share: number;
  avatar: Avatar;
  tick: boolean;
}) {
  const ring = RING - BUTTON.ring / 2;
  const around = 2 * Math.PI * ring;
  const filled = Math.min(1, Math.max(0, share));
  const [bx, by] = [x + BUTTON.badgeAt[0], y + BUTTON.badgeAt[1]];
  const disc = BUTTON.badge * 0.8;
  return (
    <g className="island-go__face">
      <circle cx={x} cy={y + BUTTON.lip} r={BUTTON.radius} fill={INK} fillOpacity={0.2} />
      <circle cx={x} cy={y} r={BUTTON.radius} fill={WHITE} />
      <circle cx={x} cy={y} r={ring} fill="none" stroke={INK} strokeOpacity={0.12} strokeWidth={BUTTON.ring} />
      {/* A ring of no length would still draw its round end as a dot. */}
      {filled > 0 && (
        <circle
          cx={x}
          cy={y}
          r={ring}
          fill="none"
          stroke={color}
          strokeWidth={BUTTON.ring}
          strokeLinecap={filled < 1 ? "round" : "butt"}
          strokeDasharray={`${around * filled} ${around}`}
          transform={`rotate(-90 ${x} ${y})`}
          className="island-go__ring"
        />
      )}
      <AvatarRisingIn avatar={avatar} cx={x} cy={y} r={WINDOW} />
      <circle cx={bx} cy={by} r={BUTTON.badge} fill={WHITE} />
      {tick ? (
        <g className="island-go__tick">
          <circle cx={bx} cy={by} r={disc} fill={color} />
          <path
            d={StopButton.tick.toSvg()}
            transform={`translate(${bx} ${by}) scale(${disc / 27})`}
            fill="none"
            stroke={WHITE}
            strokeWidth={6}
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </g>
      ) : (
        <EllaFace cx={bx} cy={by} r={disc} />
      )}
    </g>
  );
}

/**
 * Ella's face on a round lilac tile, `r` round, centred on `cx`, `cy`: the
 * badge for the lesson the stop's talks lead to (`ella_face.dart`, from
 * `MentorArt.dc.html`, which draws her head in a 240x190 box and shows it
 * through an 84pt disc at half size).
 */
export function EllaFace({ cx, cy, r }: { cx: number; cy: number; r: number }) {
  const clip = useSvgId("ella-face");
  const size = 2 * r;
  return (
    <g className="ella-face">
      <clipPath id={clip}>
        <circle cx={cx} cy={cy} r={r} />
      </clipPath>
      <g clipPath={`url(#${clip})`}>
        <circle cx={cx} cy={cy} r={r} fill={MAP.ellaTile} />
        <g transform={`translate(${cx - r} ${cy - r}) scale(${size / 84}) translate(-18 0) scale(0.5)`}>
          <rect x={-6.5} y={-12.5} width={13} height={25} rx={6.5} ry={6.5} fill={MAP.ella} transform="translate(97.5 47.5) rotate(-14)" />
          <rect x={-6.5} y={-11.5} width={13} height={23} rx={6.5} ry={6.5} fill={MAP.ella} transform="translate(136.5 48.5) rotate(12)" />
          {/* Her dome: `border-radius: 50% 50% 0 0 / 42% 42% 0 0`. */}
          <path d="M12 202 L12 113.84 A108 63.84 0 0 1 228 113.84 L228 202 Z" fill={MAP.ella} />
          <circle cx={100} cy={78} r={5} fill={INK} />
          <circle cx={135} cy={78} r={5} fill={INK} />
          <circle cx={99} cy={77} r={2} fill={WHITE} />
          <circle cx={134} cy={77} r={2} fill={WHITE} />
          {/* Her smile: a box with no top border and round bottom corners. */}
          <path d="M109.25 90 A6.75 6.75 0 0 0 116 96.75 L118 96.75 A6.75 6.75 0 0 0 124.75 90" fill="none" stroke={INK} strokeWidth={2.5} />
        </g>
      </g>
    </g>
  );
}

/* Ella as her character guide draws her, happy (`moods/happy.svg`), in its
 * 420 x 420 drawing: the box her outline fills, the middle of her round
 * body, which all of her leans about, and how far she leans. */
const ELLA_ART = { left: 46, top: 50.2, right: 374, bottom: 376.1 };
const ELLA_MIDDLE: [number, number] = [210, 220];
const ELLA_TILT = 3;
const EYE =
  "M-16 0C-16 -10.494 -8.837 -19 0 -19C8.837 -19 16 -10.494 16 0C16 10.494 8.837 19 0 19C-8.837 19 -16 10.494 -16 0Z";
const SPARKLE =
  "M-1.25 -9.4Q0 -12.6 1.25 -9.4C2.75 -4.4 4.65 -2.85 8.5 -1.4Q12 0 8.5 1.4C4.65 2.85 2.75 4.4 1.25 9.4Q0 12.6 -1.25 9.4C-2.75 4.4 -4.65 2.85 -8.5 1.4Q-12 0 -8.5 -1.4C-4.65 -2.85 -2.75 -4.4 -1.25 -9.4Z";
const SMILE = "M-24 -6.115C-22.8 6.334 -11.4 12.558 0 12.558C11.4 12.558 22.8 6.334 24 -6.115";

/** An ear: a pill `radius` round, its ends' middles `length` apart, turned
 * `degrees` about the middle of its round foot, `root`. */
function Ear({ root: [rx, ry], radius, length, degrees }: { root: [number, number]; radius: number; length: number; degrees: number }) {
  return (
    <rect
      x={rx - radius}
      y={ry - length - radius}
      width={2 * radius}
      height={length + 2 * radius}
      rx={radius}
      ry={radius}
      fill={MAP.ella}
      transform={`rotate(${degrees} ${rx} ${ry})`}
    />
  );
}

/**
 * Ella standing on the stop at `at`, her body's middle on it, as wide as the
 * learner's button (`IslandElla`, `StopButton.ella`). As she comes to stand
 * there she hops three times, with her shadow under her (`IslandStopButton`),
 * unless the learner has asked for less motion.
 */
function IslandElla({ at: [x, y] }: { at: [number, number] }) {
  const width = StopButton.ella;
  const scale = width / (ELLA_ART.right - ELLA_ART.left);
  const left = x - (ELLA_MIDDLE[0] - ELLA_ART.left) * scale;
  const top = y - (ELLA_MIDDLE[1] - ELLA_ART.top) * scale;
  const foot: [number, number] = [x, top + (ELLA_ART.bottom - ELLA_ART.top) * scale];
  const body = useRef<SVGGElement>(null);
  const shadow = useRef<SVGEllipseElement>(null);
  useEffect(() => hop(body.current, shadow.current), [foot[0], foot[1]]);
  const [mx, my] = ELLA_MIDDLE;
  return (
    <g className="island-ella">
      <ellipse
        ref={shadow}
        cx={foot[0]}
        cy={foot[1] - 2}
        rx={(width * 0.7) / 2}
        ry={4.5}
        fill="#2D2931"
        fillOpacity={0.2}
        opacity={0}
        className="island-ella__shadow"
        style={{ transformOrigin: `${foot[0]}px ${foot[1] - 2}px` }}
      />
      <g ref={body} className="island-ella__body" style={{ transformOrigin: `${foot[0]}px ${foot[1]}px` }}>
        <g transform={`translate(${left} ${top}) scale(${scale}) translate(${-ELLA_ART.left} ${-ELLA_ART.top})`}>
          <g transform={`rotate(${ELLA_TILT} ${mx} ${my})`}>
            <ellipse cx={mx} cy={my} rx={164} ry={156} fill={MAP.ella} />
            <Ear root={[278, 106]} radius={22} length={38} degrees={7} />
            <Ear root={[311, 119]} radius={21} length={37} degrees={38} />
            {[160, 260].map((ex) => (
              <g key={ex} transform={`translate(${ex} 189) rotate(6)`}>
                <path d={EYE} fill={INK} stroke={INK} strokeWidth={10} strokeLinejoin="round" />
                <path d={SPARKLE} fill={WHITE} transform="translate(-6.3 -4.56) scale(0.882)" />
              </g>
            ))}
            <ellipse cx={125} cy={225} rx={13} ry={7.02} fill="#FF3181" />
            <ellipse cx={295} cy={225} rx={13} ry={7.02} fill="#FF3181" />
            <path d={SMILE} transform="translate(210 231)" fill="none" stroke={INK} strokeWidth={8.5} strokeLinecap="round" strokeLinejoin="round" />
          </g>
        </g>
      </g>
    </g>
  );
}

/** Plays Ella's three hops on `body`, and her shadow on the ground under
 * her: a still moment, then off her feet and squashing on them as she
 * crouches and lands. Nothing moves where motion is turned down, or where
 * the page cannot animate. Returns what stops it. */
function hop(body: SVGGElement | null, shadow: SVGEllipseElement | null): (() => void) | undefined {
  if (!body || typeof body.animate !== "function") return undefined;
  if (window.matchMedia?.("(prefers-reduced-motion: reduce)").matches) return undefined;
  const total = HOP_WAIT + HOP;
  const steps = 60;
  const lifts: Keyframe[] = [];
  const shades: Keyframe[] = [];
  for (let i = 0; i <= steps; i++) {
    const offset = i / steps;
    const g = Math.max(0, (offset * total - HOP_WAIT) / HOP);
    const { rise, squash } = ellaBounce(g);
    const up = rise * StopButton.lift;
    lifts.push({ offset, transform: `translate(0px, ${-up}px) scale(${1 + squash * 0.5}, ${1 - squash * 0.8})` });
    const high = up / (StopButton.peak * StopButton.lift);
    shades.push({ offset, opacity: up > 0 ? Math.min(1, up / 4) : 0, transform: `scale(${(0.7 - 0.25 * high) / 0.7}, 1)` });
  }
  const moves = [body.animate(lifts, { duration: total, easing: "linear" })];
  if (shadow && typeof shadow.animate === "function") moves.push(shadow.animate(shades, { duration: total, easing: "linear" }));
  return () => moves.forEach((move) => move.cancel());
}
