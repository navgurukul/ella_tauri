/**
 * The learner's avatar: one of the six that Ella Mobile has, drawn by
 * `LearnerAvatar.tsx` from mobile's own SVGs (`design_src/learner-avatars/`
 * in ella_mobile).
 *
 * The backend keeps it on the learner as `avatar_color` (`save_avatar_color`),
 * so it stays with them through log out and log in, and greets them on the
 * welcome back and the learner picker. Each avatar's body is in a colour no
 * other one has, and that colour is what is saved.
 *
 * Earlier versions gave each learner a colour for their own Ella instead,
 * from purple, pink, orange and green. Ella Mobile made the same change and
 * gave each learner the avatar of their colour (its `0018_avatars.sql`), and
 * here the colour saved already names that avatar, so an update moves
 * nothing. A learner who never picked one, or has a colour no avatar has, is
 * drawn as Purple Pebble, as mobile's default.
 *
 * Earlier still, the colour was kept in the webview's storage for the whole
 * device. The helpers at the bottom read that old value once, so it can be
 * moved onto the learner who picked it, and then forget it.
 */
import type { Learner } from "../types";

export type AvatarId = "purple-pebble" | "orange-capsule" | "blue-gem" | "pink-capsule" | "green-orb" | "teal-arch";

export interface Avatar {
  id: AvatarId;
  /** Its design's name, which screen readers say. */
  name: string;
  /** Its body's colour, which is how the learner's choice is saved. */
  color: string;
  /** The light wash of its colour behind it on the profile card and its
   * round tiles (mobile's `AvatarLook`). */
  tint: string;
}

/**
 * In Ella Mobile's order, which its profile shows three to a row. Mobile's
 * server stores them as beat, nook, dash, pixa, lumo and orbit: the names of
 * the set before these.
 */
export const AVATARS: readonly Avatar[] = [
  { id: "purple-pebble", name: "Purple Pebble", color: "#9347DD", tint: "#EFE6FB" },
  { id: "orange-capsule", name: "Orange Capsule", color: "#FF7A00", tint: "#FFF1E4" },
  { id: "blue-gem", name: "Blue Gem", color: "#5B7DEF", tint: "#E6ECFD" },
  { id: "pink-capsule", name: "Pink Capsule", color: "#FF3181", tint: "#FFE3EE" },
  { id: "green-orb", name: "Green Orb", color: "#68B506", tint: "#EDF6E1" },
  { id: "teal-arch", name: "Teal Arch", color: "#12A594", tint: "#DDF3F0" },
];

export const DEFAULT_AVATAR = AVATARS[0];

/** The avatar whose colour this is, whatever case it was stored in. */
function avatarOfColor(value: string | null | undefined): Avatar | undefined {
  if (!value) return undefined;
  return AVATARS.find((avatar) => avatar.color.toLowerCase() === value.toLowerCase());
}

/** The avatar to draw this learner as. */
export function avatarFor(learner: Pick<Learner, "avatar_color"> | null | undefined): Avatar {
  return avatarOfColor(learner?.avatar_color) ?? DEFAULT_AVATAR;
}

/** One of the six at random, for a learner who has never picked one: Ella
 * Mobile starts each new learner on a random one rather than everyone on the
 * same purple (its `0028_random_avatars.sql`). */
export function randomAvatar(random: () => number = Math.random): Avatar {
  const index = Math.min(AVATARS.length - 1, Math.floor(random() * AVATARS.length));
  return AVATARS[Math.max(0, index)];
}

const legacyStorageKey = "ella-avatar-color";

/** The device-wide colour an earlier version saved, if it is still there and
 * still names an avatar. Storage can be missing or refuse to be read; then
 * there is simply nothing to move. */
export function legacyAvatarColor(): string | undefined {
  try {
    return avatarOfColor(window.localStorage.getItem(legacyStorageKey))?.color;
  } catch {
    return undefined;
  }
}

/** Drops the device-wide colour once it has been moved onto a learner, so it
 * is never handed to anyone else. */
export function forgetLegacyAvatarColor(): void {
  try {
    window.localStorage.removeItem(legacyStorageKey);
  } catch {
    // Nothing to forget.
  }
}
