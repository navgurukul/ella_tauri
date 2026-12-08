import { describe, expect, it } from "vitest";
import { AVATARS, DEFAULT_AVATAR, avatarFor, randomAvatar } from "./avatar";

describe("the learner's avatar", () => {
  it("is one of Ella Mobile's six, each in a colour of its own", () => {
    expect(AVATARS.map((avatar) => avatar.name)).toEqual([
      "Purple Pebble",
      "Orange Capsule",
      "Blue Gem",
      "Pink Capsule",
      "Green Orb",
      "Teal Arch",
    ]);
    expect(new Set(AVATARS.map((avatar) => avatar.color.toLowerCase())).size).toBe(AVATARS.length);
  });

  it("draws a learner who picked one of the old colours as the avatar of that colour", () => {
    // Purple, pink, orange and green: the colours learners gave their own Ella.
    expect(avatarFor({ avatar_color: "#9347DD" }).name).toBe("Purple Pebble");
    expect(avatarFor({ avatar_color: "#FF3181" }).name).toBe("Pink Capsule");
    expect(avatarFor({ avatar_color: "#ff7a00" }).name).toBe("Orange Capsule");
    expect(avatarFor({ avatar_color: "#68B506" }).name).toBe("Green Orb");
    expect(avatarFor({ avatar_color: "#5B7DEF" }).name).toBe("Blue Gem");
    expect(avatarFor({ avatar_color: "#12A594" }).name).toBe("Teal Arch");
  });

  it("is Purple Pebble, as on Ella Mobile, for anybody without one of the six", () => {
    expect(avatarFor(null)).toBe(DEFAULT_AVATAR);
    expect(avatarFor({ avatar_color: null })).toBe(DEFAULT_AVATAR);
    expect(avatarFor({ avatar_color: "#7C5CFF" })).toBe(DEFAULT_AVATAR);
    expect(DEFAULT_AVATAR.name).toBe("Purple Pebble");
  });

  it("is picked at random from all six, and only from them", () => {
    expect(randomAvatar(() => 0)).toBe(AVATARS[0]);
    expect(randomAvatar(() => 0.5)).toBe(AVATARS[3]);
    expect(randomAvatar(() => 0.9999)).toBe(AVATARS[5]);
    expect(randomAvatar(() => 1)).toBe(AVATARS[5]);
  });
});
