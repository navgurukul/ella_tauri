import { memo, useId } from "react";
import { cssColor, type Clip, type Mark, type Paint, type Shader } from "../lib/islandArt/canvas";
import type { Matrix } from "../lib/islandArt/path";

/** The marks an island painter recorded, drawn as SVG inside the map's own
 * `<svg>`: each in its place, paint and clips, in the order drawn. */
export const IslandArt = memo(function IslandArt({ marks }: { marks: Mark[] }) {
  const id = useId().replace(/:/g, "");
  const clips = new Map<string, { key: string; clip: Clip }>();
  const shaders: Array<{ key: string; shader: Shader }> = [];
  const clipKey = (clip: Clip) => {
    const text = `${clip.d}|${clip.transform.join(",")}|${clip.evenOdd}`;
    let found = clips.get(text);
    if (!found) {
      found = { key: `${id}c${clips.size}`, clip };
      clips.set(text, found);
    }
    return found.key;
  };
  const drawn = marks.map((mark, index) => {
    let shaderKey: string | undefined;
    if (mark.paint.shader) {
      shaderKey = `${id}g${shaders.length}`;
      shaders.push({ key: shaderKey, shader: mark.paint.shader });
    }
    let element = (
      <path
        key={index}
        d={mark.d}
        transform={matrix(mark.transform)}
        {...paintProps(mark.paint, shaderKey)}
        fillRule={mark.evenOdd ? "evenodd" : undefined}
        opacity={mark.opacity}
      />
    );
    // Each clip in force wraps the mark in a group of its own, so they meet.
    for (let k = mark.clips.length - 1; k >= 0; k--) {
      element = (
        <g key={index} clipPath={`url(#${clipKey(mark.clips[k])})`}>
          {element}
        </g>
      );
    }
    return element;
  });
  return (
    <g className="island-art">
      <defs>
        {[...clips.values()].map(({ key, clip }) => (
          <clipPath key={key} id={key} clipPathUnits="userSpaceOnUse">
            <path d={clip.d} transform={matrix(clip.transform)} clipRule={clip.evenOdd ? "evenodd" : undefined} />
          </clipPath>
        ))}
        {shaders.map(({ key, shader }) => (
          <ShaderDef key={key} id={key} shader={shader} />
        ))}
      </defs>
      {drawn}
    </g>
  );
});

function ShaderDef({ id, shader }: { id: string; shader: Shader }) {
  const stops = shader.colors.map((color, i) => (
    <stop
      key={i}
      offset={shader.stops?.[i] ?? (shader.colors.length > 1 ? i / (shader.colors.length - 1) : 0)}
      stopColor={cssColor(color)}
    />
  ));
  if (shader.kind === "linear") {
    return (
      <linearGradient
        id={id}
        gradientUnits="userSpaceOnUse"
        x1={shader.from[0]}
        y1={shader.from[1]}
        x2={shader.to[0]}
        y2={shader.to[1]}
      >
        {stops}
      </linearGradient>
    );
  }
  return (
    <radialGradient id={id} gradientUnits="userSpaceOnUse" cx={shader.center[0]} cy={shader.center[1]} r={shader.radius}>
      {stops}
    </radialGradient>
  );
}

function paintProps(paint: Paint, shaderKey?: string) {
  const color = shaderKey ? `url(#${shaderKey})` : cssColor(paint.color ?? 0xff000000);
  if (paint.style === "stroke") {
    return {
      fill: "none",
      stroke: color,
      strokeWidth: paint.strokeWidth ?? 1,
      strokeLinecap: paint.strokeCap ?? "butt",
      strokeLinejoin: paint.strokeJoin ?? "miter",
    } as const;
  }
  return { fill: color } as const;
}

function matrix(m: Matrix): string | undefined {
  if (m[0] === 1 && m[1] === 0 && m[2] === 0 && m[3] === 1 && m[4] === 0 && m[5] === 0) return undefined;
  const n = (v: number) => Math.round(v * 10000) / 10000;
  return `matrix(${m.map(n).join(" ")})`;
}
