import { useId } from "react";
import type { CSSProperties } from "react";
import type { Avatar, AvatarId } from "../lib/avatar";

/**
 * The learner's avatar, drawn as Ella Mobile draws it
 * (`app/lib/widgets/learner_avatar.dart` in ella_mobile): each of the six from
 * its SVG's own paths, at that SVG's own size, so they keep their sizes
 * against each other.
 *
 * Mobile's avatar hops hello, breathes and blinks. Here it holds still, as
 * Ella does (see the note at the top of styles.css): on a laptop whose CPU
 * also runs the model, nothing on screen moves on its own. That is how mobile
 * draws it with reduced motion on.
 */

/** One avatar as its SVG draws it, in the SVG's own units: a body in its
 * colour, mostly with a darker sweep across its lower right kept inside the
 * body, and a black face. */
interface Art {
  /** Its SVG's `viewBox`, without the 2-unit margin round it. */
  width: number;
  height: number;
  body: string;
  shade?: { d: string; color: string };
  /** The centres of its dot eyes, 12 across. */
  eyes?: ReadonlyArray<readonly [number, number]>;
  /** Closed eyes, drawn as lines, on one with no dot eyes. */
  lids?: string;
  mouth: string;
  /** How wide the mouth's line is; a mouth without one is filled. */
  mouthLine?: number;
  /** The lowest y of the mouth path's points, control points included, as
   * Flutter's `Path.getBounds` gives it: where `AvatarRising` cuts the body
   * off. */
  mouthBottom: number;
}

const ART: Record<AvatarId, Art> = {
  "purple-pebble": {
    width: 136,
    height: 128,
    body:
      "M23 128 C4 128 -4 113 3 95 C9 72 30 31 47 13 C61 -1 75 -4 90 5 " +
      "C109 18 119 47 132 97 C138 113 130 128 111 128 Z",
    shade: { d: "M136 76 C121 102 93 125 45 128 H144 V65 Z", color: "#7E3CBE" },
    lids: "M44 50 C45 60 58 60 60 50 M72 50 C73 60 86 60 88 50",
    mouth:
      "M82 74 C87 73 88 69 89 67 C92 61 99 64 98 70 C97 80 87 87 79 86 " +
      "C71 86 70 80 74 77 C76 75 79 75 82 74 Z",
    mouthBottom: 87,
  },
  "orange-capsule": {
    width: 86,
    height: 163,
    body: "M43 0 A43 43 0 0 1 86 43 V145 A18 18 0 0 1 68 163 H18 A18 18 0 0 1 0 145 V43 A43 43 0 0 1 43 0 Z",
    shade: { d: "M86 77 C83 113 69 150 17 163 H86 Z", color: "#E96C04" },
    eyes: [
      [36, 41],
      [61, 41],
    ],
    // A circle of 7.5 about (33, 60).
    mouth: "M25.5 60 A7.5 7.5 0 1 0 40.5 60 A7.5 7.5 0 1 0 25.5 60 Z",
    mouthBottom: 67.5,
  },
  "blue-gem": {
    width: 130,
    height: 130,
    body: "M52 7 Q65 -6 78 7 L123 52 Q136 65 123 78 L78 123 Q65 136 52 123 L7 78 Q-6 65 7 52 Z",
    shade: { d: "M122 45 C114 84 79 115 31 130 H140 V40 Z", color: "#5674DB" },
    eyes: [
      [50, 56],
      [80, 56],
    ],
    mouth: "M55 75 C58 87 72 87 75 75",
    mouthLine: 4.5,
    mouthBottom: 87,
  },
  "pink-capsule": {
    width: 130,
    height: 86,
    // The SVG's `<rect width="130" height="86" rx="43">`.
    body: "M43 0 H87 A43 43 0 0 1 87 86 H43 A43 43 0 0 1 43 0 Z",
    eyes: [
      [39, 33],
      [64, 33],
    ],
    mouth: "M44 46 C47 57 56 57 60 46",
    mouthLine: 4,
    mouthBottom: 57,
  },
  "green-orb": {
    width: 96,
    height: 96,
    // The SVG's `<circle cx="48" cy="48" r="48">`.
    body: "M48 0 A48 48 0 1 1 48 96 A48 48 0 1 1 48 0 Z",
    shade: { d: "M96 43 C89 68 69 88 29 96 H104 V32 Z", color: "#61A709" },
    eyes: [
      [27, 52],
      [52, 52],
    ],
    mouth:
      "M50.2 79.9 C48.3 74.7 54.1 71.4 58.4 73.4 C62.6 75.3 66.7 73.8 68.7 69.6 " +
      "C70.7 65.4 76.6 65.6 77.4 71.1 C78.7 77.7 71.1 82.8 67 84.3 C60.8 86.5 52.4 86.1 50.2 79.9 Z",
    mouthBottom: 86.5,
  },
  "teal-arch": {
    width: 96,
    height: 135,
    body: "M48 0 A48 48 0 0 1 96 48 V123 A12 12 0 0 1 84 135 H12 A12 12 0 0 1 0 123 V48 A48 48 0 0 1 48 0 Z",
    shade: { d: "M96 62 C93 93 83 119 45 135 H108 V57 Z", color: "#149889" },
    eyes: [
      [22, 29],
      [48, 29],
    ],
    mouth: "M24 44 H54 V46 A15 15 0 0 1 24 46 Z",
    mouthLine: 4.5,
    mouthBottom: 61,
  },
};

const FACE = "#000000";

/** A round-capped black line, as the faces' strokes are. */
function line(width: number) {
  return {
    fill: "none",
    stroke: FACE,
    strokeWidth: width,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
  };
}

/** The avatar itself, in its own units, for an `<svg>` to frame. */
function Drawing({ avatar }: { avatar: Avatar }) {
  const art = ART[avatar.id];
  const clip = useId();
  return (
    <>
      {art.shade && (
        <defs>
          <clipPath id={clip}>
            <path d={art.body} />
          </clipPath>
        </defs>
      )}
      <path d={art.body} fill={avatar.color} />
      {art.shade && <path d={art.shade.d} fill={art.shade.color} clipPath={`url(#${clip})`} />}
      {art.eyes?.map(([cx, cy]) => <circle key={cx} cx={cx} cy={cy} r={6} fill={FACE} />)}
      {art.lids && <path d={art.lids} {...line(4)} />}
      {art.mouthLine ? <path d={art.mouth} {...line(art.mouthLine)} /> : <path d={art.mouth} fill={FACE} />}
    </>
  );
}

/**
 * The learner's avatar standing on Profile's card and their level's page.
 *
 * Its box is mobile's 152×108 layout box, in `--unit` pixels a unit, and the
 * avatar stands centred on its floor. The taller ones rise above it, and
 * nothing here clips them. The stylesheet places the box and sets the unit.
 */
export function LearnerAvatar({ avatar, className = "" }: { avatar: Avatar; className?: string }) {
  const art = ART[avatar.id];
  return (
    <span className={`learner-avatar ${className}`.trim()} data-avatar={avatar.id} aria-hidden="true">
      <svg
        className="learner-avatar__art"
        viewBox={`0 0 ${art.width} ${art.height}`}
        style={{ "--art-w": art.width, "--art-h": art.height } as CSSProperties}
      >
        <Drawing avatar={avatar} />
      </svg>
    </span>
  );
}

/** The whole avatar centred in a square, with room round it so a round tile
 * does not cut off its corners: the avatar picker's tiles. */
export function AvatarThumb({ avatar, size }: { avatar: Avatar; size: number }) {
  const art = ART[avatar.id];
  const side = Math.max(art.width, art.height) * 1.12;
  return (
    <svg
      className="avatar-thumb"
      data-avatar={avatar.id}
      width={size}
      height={size}
      viewBox={`${(art.width - side) / 2} ${(art.height - side) / 2} ${side} ${side}`}
      aria-hidden="true"
    >
      <Drawing avatar={avatar} />
    </svg>
  );
}

/** How much of `AvatarRising`'s square is over the avatar's head. */
const OVER_HEAD = 1 / 5;
/** How far under the avatar's mouth its square ends, in the avatar's units. */
const UNDER_MOUTH = 20;
/** The least of the avatar's foot that its square cuts off. */
const LEAST_CUT = 4;

/**
 * The avatar rising out of the foot of a round tile in its wash: a little
 * room over its head, its face in the tile, and the rest of it cut off by the
 * tile's edge. One whose face sits low, as the orb's does, loses only its
 * foot. The learner in the sidebar, on the welcome back and on the learner
 * picker; mobile's stop on the island map.
 */
export function AvatarRising({ avatar, size }: { avatar: Avatar; size: number }) {
  const [x, y, side] = risingBox(avatar);
  return (
    <span
      className="avatar-rising"
      data-avatar={avatar.id}
      style={{ width: size, height: size, background: avatar.tint }}
      aria-hidden="true"
    >
      <svg width={size} height={size} viewBox={`${x} ${y} ${side} ${side}`}>
        <Drawing avatar={avatar} />
      </svg>
    </span>
  );
}

/** The square of the avatar's drawing that `AvatarRising` shows: its left,
 * its top and its side, in the avatar's units. */
function risingBox(avatar: Avatar): [number, number, number] {
  const art = ART[avatar.id];
  const cut = Math.min(art.mouthBottom + UNDER_MOUTH, art.height - LEAST_CUT);
  const side = cut / (1 - OVER_HEAD);
  return [(art.width - side) / 2, -side * OVER_HEAD, side];
}

/**
 * `AvatarRising` inside a drawing: the avatar rising out of the foot of a
 * round tile in its wash, `r` round, centred on `cx`, `cy`. The learner's
 * button on the island map (mobile's `IslandStopButton`).
 */
export function AvatarRisingIn({ avatar, cx, cy, r }: { avatar: Avatar; cx: number; cy: number; r: number }) {
  const clip = `avatar-rising-${useId().replace(/[^a-zA-Z0-9_-]/g, "")}`;
  const [x, y, side] = risingBox(avatar);
  return (
    <g className="avatar-rising-in" data-avatar={avatar.id} aria-hidden="true">
      <clipPath id={clip}>
        <circle cx={cx} cy={cy} r={r} />
      </clipPath>
      <g clipPath={`url(#${clip})`}>
        <circle cx={cx} cy={cy} r={r} fill={avatar.tint} />
        <svg x={cx - r} y={cy - r} width={2 * r} height={2 * r} viewBox={`${x} ${y} ${side} ${side}`}>
          <Drawing avatar={avatar} />
        </svg>
      </g>
    </g>
  );
}
