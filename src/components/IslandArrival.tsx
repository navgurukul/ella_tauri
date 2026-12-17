// The crossing onto a new island, as the laptop's map plays it: one island
// at a time where Mobile's map scrolls a stack of them (`island_crossing.dart`).
// On the island left behind, every stop ticked, its stamp lands; then the
// map slides on to the new island, whose clouds part, and the learner's
// button pops up on its first stop.
import type { CSSProperties } from "react";
import { CLOUDS, CLOUD_SHAPES, partingLag, partsLeft, type IslandCloud } from "../lib/islandArt/clouds";
import { MAP } from "../lib/islandLook";

/** When each part plays, in seconds from the start: Mobile's own where it
 * has one (`IslandCrossingTimeline`). */
export const ARRIVAL = {
  /** The stamp landing on the island left behind, once its stops are up. */
  stampLands: 0.7,
  stampOver: 0.4,
  /** The map sliding on to the new island. */
  slide: 1.6,
  slideOver: 1.0,
  /** The header changing islands, just after the slide sets off. */
  header: 1.7,
  /** The new island's clouds parting, each 0.9 s, one a little after another. */
  clouds: 1.75,
  cloudOver: 0.9,
  /** The learner's button popping up on its first stop. */
  marker: 2.8,
  markerOver: 0.35,
  /** All of it. */
  end: 3.3,
};

/** The clouds over the island named `name`, parting to the side each sits
 * on, as Mobile's `_CloudPainter` parts them: a soft shadow under each. */
export function IslandClouds({ name }: { name: string }) {
  const clouds = CLOUDS[name] ?? [];
  return (
    <g className="island-clouds" aria-hidden="true">
      {clouds.map((cloud, k) => {
        const delay = ARRIVAL.clouds + partingLag(k, clouds.length);
        return (
          <g
            key={k}
            className={`island-cloud ${partsLeft(cloud, MAP.width / 2) ? "parts-left" : "parts-right"}`}
            style={{ animationDelay: `${delay}s`, animationDuration: `${ARRIVAL.cloudOver}s` } as CSSProperties}
          >
            <CloudShape cloud={cloud} dy={6} fill="rgba(38, 38, 38, 0.05)" />
            <CloudShape cloud={cloud} dy={0} fill="#FFFFFF" />
          </g>
        );
      })}
    </g>
  );
}

function CloudShape({ cloud, dy, fill }: { cloud: IslandCloud; dy: number; fill: string }) {
  const { base, puffs } = CLOUD_SHAPES[cloud.shape ?? 0];
  const scale = cloud.scale ?? 1;
  const [left, top, width, height] = base;
  const place = cloud.flip
    ? `translate(${cloud.left + width * scale} ${cloud.top + dy}) scale(${-scale} ${scale})`
    : `translate(${cloud.left} ${cloud.top + dy}) scale(${scale})`;
  return (
    <g transform={place} fill={fill}>
      <rect x={left} y={top} width={width} height={height} rx={height / 2} />
      {puffs.map(([x, y, r]) => (
        <circle key={`${x},${y}`} cx={x} cy={y} r={r} />
      ))}
    </g>
  );
}

/** Whether the learner has asked for less motion: then nothing plays. */
export function stillMotion(): boolean {
  return typeof window !== "undefined" && Boolean(window.matchMedia?.("(prefers-reduced-motion: reduce)").matches);
}
