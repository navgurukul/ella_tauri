// The postage stamp earned by crossing an island (`IslandStamp`): white
// perforated paper with a soft shadow, the island's landmark as a portrait
// on the island's own ground, and under it the island and where it is.
import { useId, useMemo } from "react";
import { LANDMARKS } from "../lib/islandArt/scenery";
import { PAPER, PICTURE, perforations, placeOf, portraitMarks, portraitTransform } from "../lib/islandArt/stamp";
import type { IslandLook } from "../lib/islandLook";
import { IslandArt } from "./IslandArt";

const CAPTION = "#33463C";

export function IslandStamp({ look, height = 48 }: { look: IslandLook; height?: number }) {
  const id = useId().replace(/:/g, "");
  const marks = useMemo(() => portraitMarks(look.name), [look.name]);
  const holes = useMemo(perforations, []);
  const place = placeOf(look.name);
  const bounds = LANDMARKS[look.name]?.bounds;
  const width = (height * PAPER.width) / PAPER.height;
  return (
    <svg
      className="island-stamp"
      viewBox={`0 0 ${PAPER.width} ${PAPER.height}`}
      width={width}
      height={height}
      role="img"
      aria-label={place ? `Earned stamp, ${look.name}, ${place}` : "Earned stamp"}
    >
      <defs>
        <mask id={`${id}paper`} maskUnits="userSpaceOnUse" x={0} y={0} width={PAPER.width} height={PAPER.height}>
          <rect x={1} y={1} width={PAPER.width - 2} height={PAPER.height - 2} fill="#FFFFFF" />
          {holes.map(([x, y]) => (
            <circle key={`${x},${y}`} cx={x} cy={y} r={1.65} fill="#000000" />
          ))}
        </mask>
        <clipPath id={`${id}picture`}>
          <rect x={PICTURE.left} y={PICTURE.top} width={PICTURE.right - PICTURE.left} height={PICTURE.bottom - PICTURE.top} />
        </clipPath>
        <filter id={`${id}shadow`} x="-20%" y="-20%" width="140%" height="140%">
          <feDropShadow dx={0} dy={0.7} stdDeviation={0.7} floodColor="#423343" floodOpacity={0.5} />
        </filter>
      </defs>
      <g filter={`url(#${id}shadow)`}>
        <rect className="island-stamp__paper" x={0} y={0} width={PAPER.width} height={PAPER.height} fill="#FFFCF0" mask={`url(#${id}paper)`} />
      </g>
      <g clipPath={`url(#${id}picture)`}>
        <rect x={PICTURE.left} y={PICTURE.top} width={PICTURE.right - PICTURE.left} height={PICTURE.bottom - PICTURE.top} fill={look.tile} />
        {bounds && (
          <g className="island-stamp__portrait" transform={portraitTransform(bounds)}>
            <IslandArt marks={marks} />
          </g>
        )}
      </g>
      <text className="island-stamp__name" x={6} y={35.8} fontSize={5} fontWeight={800} fill={CAPTION} dominantBaseline="text-before-edge">
        {look.name}
      </text>
      {place && (
        <text
          className="island-stamp__place"
          x={6}
          y={41.6}
          fontSize={2.8}
          fontWeight={700}
          letterSpacing={0.6}
          fill={CAPTION}
          dominantBaseline="text-before-edge"
        >
          {place.toUpperCase()}
        </text>
      )}
    </svg>
  );
}
