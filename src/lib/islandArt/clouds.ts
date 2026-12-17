// The clouds over an island not yet reached, as Mobile's map draws them
// (`IslandCloud` in `island_look.dart`, `_CloudPainter` in `island_map.dart`):
// each island's own, in its own places, which part to either side as the
// learner arrives.

export interface IslandCloud {
  left: number;
  top: number;
  scale?: number;
  shape?: number;
  flip?: boolean;
}

/** Each shape as its base, a long bar with round ends, and the round puffs
 * on it, in its own points. */
export const CLOUD_SHAPES: Array<{ base: [left: number, top: number, width: number, height: number]; puffs: Array<[x: number, y: number, r: number]> }> = [
  // The board's: the big puff in the middle, a smaller one either side.
  { base: [0, 36, 220, 48], puffs: [[106, 34, 34], [158, 46, 26], [60, 52, 20]] },
  // Tall: its biggest puff high, left of the middle.
  { base: [0, 40, 190, 46], puffs: [[62, 40, 28], [110, 28, 38], [152, 48, 22]] },
  // Long and low.
  { base: [0, 46, 250, 38], puffs: [[62, 48, 22], [122, 40, 28], [184, 50, 20]] },
  // Small and round.
  { base: [0, 42, 140, 42], puffs: [[46, 44, 24], [90, 38, 28]] },
];

/** Each island's clouds, by its name on the route. */
export const CLOUDS: Record<string, IslandCloud[]> = {
  "Sri Lanka": [
    { left: 94, top: 14 },
    { left: 138, top: 86, shape: 1 },
    { left: 18, top: 167, shape: 2 },
    { left: 164, top: 228 },
    { left: 33, top: 282 },
    { left: 105, top: 348, shape: 2 },
  ],
  "Maldives": [
    { left: 118, top: 14, shape: 1 },
    { left: 5, top: 69, shape: 2 },
    { left: 122, top: 137, flip: true },
    { left: 32, top: 219, shape: 1 },
    { left: 153, top: 290, shape: 2 },
    { left: 23, top: 357 },
  ],
  "Mauritius": [
    { left: 88, top: 3, shape: 1 },
    { left: 156, top: 83, scale: .92, shape: 3 },
    { left: 16, top: 135, flip: true },
    { left: 163, top: 222, shape: 1 },
    { left: 9, top: 292, shape: 2 },
    { left: 97, top: 351 },
  ],
  "Madagascar": [
    { left: 138, top: 5, shape: 2 },
    { left: 77, top: 69, flip: true },
    { left: 144, top: 145, shape: 1 },
    { left: 17, top: 205, shape: 2 },
    { left: 120, top: 278 },
    { left: 26, top: 340, shape: 1 },
  ],
  "Venice": [
    { left: 104, top: 0, shape: 1 },
    { left: 151, top: 74, shape: 2 },
    { left: 20, top: 143 },
    { left: 129, top: 217, flip: true },
    { left: 3, top: 288, shape: 1 },
    { left: 111, top: 344, shape: 3 },
  ],
  "Great Britain": [
    { left: 78, top: 3, shape: 2 },
    { left: 138, top: 67, shape: 1 },
    { left: 24, top: 137, flip: true },
    { left: 137, top: 204 },
    { left: 20, top: 281, shape: 3 },
    { left: 102, top: 348, shape: 1 },
  ],
  "Iceland": [
    { left: 126, top: 3, shape: 1 },
    { left: 18, top: 63, shape: 2 },
    { left: 151, top: 139, flip: true },
    { left: 46, top: 207 },
    { left: 141, top: 282, shape: 3 },
    { left: 21, top: 351, shape: 1 },
  ],
  "Greenland": [
    { left: 88, top: 7, shape: 1 },
    { left: 147, top: 76, shape: 3 },
    { left: 26, top: 139, flip: true },
    { left: 156, top: 206 },
    { left: 14, top: 276, shape: 2 },
    { left: 116, top: 356, shape: 1 },
  ],
  "Manhattan": [
    { left: 124, top: 5, shape: 1 },
    { left: 152, top: 78, shape: 2 },
    { left: 37, top: 131, flip: true },
    { left: 128, top: 209 },
    { left: 24, top: 284, shape: 3 },
    { left: 83, top: 350, shape: 2 },
  ],
  "Jamaica": [
    { left: 110, top: 4, shape: 2 },
    { left: 142, top: 71 },
    { left: 25, top: 139, flip: true },
    { left: 124, top: 210, shape: 1 },
    { left: 22, top: 286, shape: 3 },
    { left: 88, top: 351, shape: 2 },
  ],
  "Galápagos": [
    { left: 136, top: 7, shape: 2 },
    { left: 60, top: 69, flip: true },
    { left: 155, top: 136 },
    { left: 16, top: 213, shape: 1 },
    { left: 127, top: 278, shape: 3 },
    { left: 46, top: 356, shape: 2 },
  ],
  "Hawaii": [
    { left: 92, top: 6, shape: 1 },
    { left: 149, top: 68, flip: true },
    { left: 34, top: 137, shape: 3 },
    { left: 143, top: 207 },
    { left: 15, top: 277, shape: 2 },
    { left: 117, top: 347, shape: 3 },
  ],
  "New Zealand": [
    { left: 126, top: 1, shape: 2 },
    { left: 76, top: 67, flip: true },
    { left: 144, top: 124, shape: 3 },
    { left: 24, top: 197 },
    { left: 123, top: 268, shape: 1 },
    { left: 39, top: 345, shape: 2 },
  ],
  "Japan": [
    { left: 118, top: 3, shape: 3 },
    { left: 43, top: 63, flip: true },
    { left: 146, top: 124, shape: 2 },
    { left: 87, top: 189 },
    { left: 20, top: 260, shape: 1 },
    { left: 112, top: 347, flip: true },
  ],
  "Komodo": [
    { left: 92, top: 5, shape: 1 },
    { left: 138, top: 65, flip: true },
    { left: 22, top: 114, shape: 2 },
    { left: 95, top: 186, shape: 3 },
    { left: 128, top: 262 },
    { left: 57, top: 344, shape: 2 },
  ],
  "Singapore": [
    { left: 140, top: 6, shape: 2 },
    { left: 69, top: 63, shape: 3 },
    { left: 132, top: 126, flip: true },
    { left: 27, top: 207, shape: 1 },
    { left: 100, top: 281, shape: 2 },
    { left: 57, top: 356, flip: true },
  ],
  "Andaman": [
    { left: 140, top: 12, shape: 2 },
    { left: 57, top: 68, shape: 3 },
    { left: 122, top: 137, flip: true },
    { left: 15, top: 219, shape: 1 },
    { left: 103, top: 288, shape: 2 },
    { left: 44, top: 364, flip: true },
  ],
};

/** How wide `cloud` is on the map. */
export function cloudWidth(cloud: IslandCloud): number {
  return CLOUD_SHAPES[cloud.shape ?? 0].base[2] * (cloud.scale ?? 1);
}

/** Which way `cloud` parts: to the side of the map it sits on. */
export function partsLeft(cloud: IslandCloud, middle: number): boolean {
  return cloud.left + cloudWidth(cloud) / 2 < middle;
}

/** When cloud `k` of `count` starts to part, in seconds after the first:
 * each a little after the one before, every one gone as the parting ends. */
export function partingLag(k: number, count: number): number {
  return count < 2 ? 0 : (0.3 * k) / (count - 1);
}
