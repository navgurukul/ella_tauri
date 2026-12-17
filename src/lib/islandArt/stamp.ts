// The postage stamp earned by crossing an island, as Mobile draws it
// (`island_stamp.dart`): perforated paper, the island's landmark as a
// portrait on its own ground, and the place it shows.
import { paintAndamanHatchlings } from "./andaman";
import { ArtCanvas, type Mark } from "./canvas";
import { SCENERY } from "./islands";
import type { Rect } from "./path";
import { LANDMARKS } from "./scenery";

/** The stamp's paper, in its own units. */
export const PAPER = { width: 44, height: 50 };

/** Where the portrait sits on the paper. */
export const PICTURE: Rect = { left: 5, top: 4.5, right: 39, bottom: 35.5 };

/** The place each island's stamp names (`IslandLandmark.place`). */
const PLACES: Record<string, string> = {
  "Sri Lanka": "Indian Ocean",
  Maldives: "Indian Ocean",
  Mauritius: "Indian Ocean",
  Madagascar: "Indian Ocean",
  Venice: "Italy",
  Greenland: "Arctic",
  "Great Britain": "UK",
  Iceland: "North Atlantic",
  Manhattan: "New York",
  Jamaica: "Caribbean",
  "Galápagos": "Ecuador",
  Hawaii: "USA",
  "New Zealand": "Pacific Ocean",
  Japan: "East Asia",
  Komodo: "Indonesia",
  Singapore: "Southeast Asia",
  Andaman: "India",
};

/** Where the island named `name` is, as its stamp says. */
export function placeOf(name: string): string | undefined {
  return PLACES[name];
}

/** The holes punched round the paper's edge: centres every 7 along each
 * side, on the paper's own edge. */
export function perforations(): Array<[number, number]> {
  const holes: Array<[number, number]> = [];
  for (let x = 5; x < PAPER.width; x += 7) holes.push([x, 1], [x, PAPER.height - 1]);
  for (let y = 5; y < PAPER.height - 1; y += 7) holes.push([1, y], [PAPER.width - 1, y]);
  return holes;
}

/** The island's landmark, painted in map units as the map paints it, for
 * the portrait; Andaman's hatchlings as Mobile paints them for one. */
export function portraitMarks(name: string): Mark[] {
  const landmark = LANDMARKS[name];
  const scenery = SCENERY[name];
  if (!landmark) return [];
  const canvas = new ArtCanvas();
  canvas.translate(landmark.bounds.left, landmark.bounds.top);
  if (name === "Andaman") paintAndamanHatchlings(canvas, 0, { portrait: true });
  else scenery?.landmark?.(canvas, landmark.bounds);
  return canvas.marks;
}

/** How the landmark's box is laid in the picture: as large as fits, about
 * the middles of both. */
export function portraitTransform(bounds: Rect): string {
  const width = bounds.right - bounds.left;
  const height = bounds.bottom - bounds.top;
  const scale = Math.min((PICTURE.right - PICTURE.left) / width, (PICTURE.bottom - PICTURE.top) / height);
  const cx = (PICTURE.left + PICTURE.right) / 2;
  const cy = (PICTURE.top + PICTURE.bottom) / 2;
  return `translate(${cx} ${cy}) scale(${scale}) translate(${-(bounds.left + width / 2)} ${-(bounds.top + height / 2)})`;
}
