import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { IslandBoat } from "./IslandBoat";
import { BOAT, SWELL_MS, boatPose, mooringOf, swellPhase } from "../lib/islandArt/boats";
import { LOOKS, MAP } from "../lib/islandLook";

function boatOn(name: string, index = 0) {
  const { container } = render(
    <svg>
      <IslandBoat name={name} index={index} />
    </svg>,
  );
  return container.querySelector(".island-boat");
}

describe("IslandBoat", () => {
  it("moors the island's own boat where Mobile does", () => {
    const boat = boatOn("Maldives", 1);
    expect(boat).not.toBeNull();
    expect(boat?.getAttribute("transform")).toBe("translate(290 192)");
    // The dhoni's seven parts, under its shadow and wake.
    expect(boat?.querySelectorAll(".island-boat__hull path")).toHaveLength(7);
    expect(boat?.querySelector(".island-boat__shadow")).not.toBeNull();
  });

  it("leaves New Zealand and Andaman without a boat, as Mobile does", () => {
    expect(boatOn("New Zealand")).toBeNull();
    expect(boatOn("Andaman")).toBeNull();
  });

  it("gives every other island a boat in the water beside it, on the map", () => {
    for (const look of LOOKS) {
      const mooring = mooringOf(look.name);
      if (look.name === "New Zealand" || look.name === "Andaman") continue;
      expect(mooring, look.name).not.toBeNull();
      const [x, y] = mooring!.at;
      expect(x, look.name).toBeGreaterThanOrEqual(0);
      expect(x + BOAT.width, look.name).toBeLessThanOrEqual(MAP.width);
      expect(y, look.name).toBeGreaterThanOrEqual(0);
      expect(y + BOAT.height, look.name).toBeLessThanOrEqual(look.height);
      expect(mooring!.parts.length, look.name).toBeGreaterThan(3);
    }
  });

  it("rocks with the swell, a little out of step from island to island", () => {
    expect(swellPhase(0, 0)).toBe(0);
    expect(swellPhase(SWELL_MS / 4, 0)).toBeCloseTo(Math.PI / 2);
    expect(swellPhase(SWELL_MS + 1, 2)).toBeCloseTo(swellPhase(1, 2));
    expect(swellPhase(0, 1)).toBeCloseTo(1.7);
    const crest = boatPose(Math.PI / 2);
    expect(crest.dx).toBeCloseTo(1.5);
    expect(crest.dy).toBeCloseTo(0);
    expect(crest.degrees).toBeCloseTo((0.036 * 180) / Math.PI);
    expect(crest.shadow).toBeCloseTo(58);
  });
});
