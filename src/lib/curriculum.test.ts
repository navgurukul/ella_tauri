import { describe, expect, it } from "vitest";
import curriculum from "../../shared/curriculum.json";
import { canDo, levelsAt } from "./curriculum";

describe("A skill's I can line", () => {
  it("names a level by its name, never its code", () => {
    expect(canDo("I can use the grammar structures learned at B1 level accurately in familiar situations.")).toBe(
      "I can use the grammar structures learned in Speaking Freely accurately in familiar situations.",
    );
    expect(canDo("I can name colours and say numbers 1–10.")).toBe("I can name colours and say numbers 1–10.");
    expect(canDo("Better than A2")).toBe("Better than Finding My Voice");
    // Only a code standing alone.
    expect(canDo("Flat A2B and B2s")).toBe("Flat A2B and B2s");
    for (const level of curriculum.levels) {
      for (const step of level.steps) {
        for (const skill of step.skills) expect(canDo(skill.text)).not.toMatch(/\b[ABC][0-2]\b/);
      }
    }
  });

  it("is what the browser preview's ladder shows", () => {
    const lines = levelsAt({ level: "A2", step: 1 }).flatMap((level) =>
      level.steps.flatMap((step) => step.skills.map((skill) => skill.text)),
    );
    expect(lines).toContain("I can use all Almost Fluent grammar structures accurately with very few errors.");
    expect(lines.join("\n")).not.toMatch(/\b[ABC][0-2]\b/);
  });
});
