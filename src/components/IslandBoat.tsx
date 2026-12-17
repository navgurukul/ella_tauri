// The boat moored off the learner's island (`IslandBoatPainter`): it drifts,
// bobs and tips a little with the swell, and its shadow on the water widens
// and narrows with it. For a learner who asks for less motion it stays put
// where the swell starts, as Mobile's map holds its clock at zero.
import { useEffect, useRef } from "react";
import { BOAT, SWELL_MS, WAKE, boatPose, mooringOf, swellPhase } from "../lib/islandArt/boats";

const [PX, PY] = BOAT.pivot;
/** The shadow's middle and its resting width. */
const SHADOW = { cx: 43, cy: 45, width: 56, height: 7 };

function rocking(phase: number): string {
  const { dx, dy, degrees } = boatPose(phase);
  return `translate(${PX + dx}px, ${PY + dy}px) rotate(${degrees}deg) translate(${-PX}px, ${-PY}px)`;
}

function spreading(phase: number): string {
  const { shadow } = boatPose(phase);
  return `translate(${SHADOW.cx}px, ${SHADOW.cy}px) scale(${shadow / SHADOW.width}, 1) translate(${-SHADOW.cx}px, ${-SHADOW.cy}px)`;
}

export function IslandBoat({ name, index }: { name: string; index: number }) {
  const mooring = mooringOf(name);
  const hull = useRef<SVGGElement>(null);
  const shade = useRef<SVGEllipseElement>(null);
  const start = swellPhase(0, index);
  useEffect(() => rock(hull.current, shade.current, start), [start, mooring !== null]);
  if (!mooring) return null;
  const [x, y] = mooring.at;
  return (
    <g className="island-boat" data-boat={name} transform={`translate(${x} ${y})`} aria-hidden="true">
      <ellipse
        ref={shade}
        cx={SHADOW.cx}
        cy={SHADOW.cy}
        rx={SHADOW.width / 2}
        ry={SHADOW.height / 2}
        fill="#79A8AA"
        fillOpacity={0x38 / 255}
        className="island-boat__shadow"
        style={{ transform: spreading(start) }}
      />
      <path d={WAKE} fill="#FFFFFF" fillOpacity={0xea / 255} />
      <g ref={hull} className="island-boat__hull" style={{ transform: rocking(start) }}>
        {mooring.parts.map(([color, d], k) => (
          <path key={k} d={d} fill={color} />
        ))}
      </g>
    </g>
  );
}

/** Rock the boat round one swell after another, from `start`. */
function rock(hull: SVGGElement | null, shade: SVGEllipseElement | null, start: number): (() => void) | undefined {
  if (!hull || typeof hull.animate !== "function") return undefined;
  if (window.matchMedia?.("(prefers-reduced-motion: reduce)").matches) return undefined;
  const steps = 48;
  const rocks: Keyframe[] = [];
  const spreads: Keyframe[] = [];
  for (let i = 0; i <= steps; i++) {
    const phase = start + (2 * Math.PI * i) / steps;
    rocks.push({ offset: i / steps, transform: rocking(phase) });
    spreads.push({ offset: i / steps, transform: spreading(phase) });
  }
  const timing: KeyframeAnimationOptions = { duration: SWELL_MS, iterations: Infinity, easing: "linear" };
  const moves = [hull.animate(rocks, timing)];
  if (shade && typeof shade.animate === "function") moves.push(shade.animate(spreads, timing));
  return () => moves.forEach((move) => move.cancel());
}
