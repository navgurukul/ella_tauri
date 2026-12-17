// The boat moored off the learner's island, as Mobile's map draws it
// (`IslandBoatPainter` in `island_water.dart`): each island's own boat,
// parted into its colours, rocking on the swell that moves its shore.

/** A boat's box, in map units, and the point it rocks about. */
export const BOAT = { width: 84, height: 51, pivot: [43, 44] as const };

/** How long one swell takes to pass, as Mobile's shore and boats share it. */
export const SWELL_MS = 9200;

type Part = [color: string, d: string];

const BOATS: Record<string, Part[]> = {
  outrigger: [
    ["#8C685D", "M39 4 L41 4 L45 38 L42 39Z"],
    ["#FECD92", "M39 5 Q25 20 12 33 Q27 27 41 30 Q44 18 39 5Z"],
    ["#E69D79", "M39 5 Q39 20 41 30 L36 29 Q36 18 39 5Z"],
    ["#FFE6B1", "M43 12 Q56 21 65 29 Q53 27 45 33Z"],
    ["#956D83", "M7 33 Q30 43 69 29 Q77 26 80 22 Q77 35 58 40 Q28 47 14 41Z"],
    ["#CE9CA1", "M7 32 Q30 41 69 28 L79 23 Q68 34 47 38 Q21 43 7 32Z"],
    ["#846554", "M24 38 L27 38 L34 45 L31 45Z M47 36 L50 35 L57 42 L54 43Z"],
    ["#C29468", "M24 44 Q42 47 61 40 Q63 41 60 43 Q43 50 27 47Z"],
  ],
  hawaiiCanoe: [
    ["#725249", "M34 5 L36 5 L44 38 L41 39Z"],
    ["#F9DFA3", "M35 5 Q27 16 17 33 Q30 29 43 32 Q44 18 35 5Z"],
    ["#E3A263", "M35 5 Q35 19 39 30 L43 32 Q44 18 35 5Z"],
    ["#80584A", "M9 34 Q35 42 66 31 Q75 28 78 23 Q76 35 59 41 Q27 49 14 41Z"],
    ["#C88053", "M9 34 Q39 42 72 29 L77 25 Q71 34 48 39 Q25 44 9 34Z"],
    ["#765D4E", "M27 40 L30 39 L37 46 L34 47Z M49 37 L52 36 L59 43 L56 44Z"],
    ["#A96A49", "M24 44 Q40 48 65 41 L63 44 Q41 51 28 47Z"],
  ],
  dhoni: [
    ["#775A65", "M40 5 L42 5 L45 36 L42 37Z"],
    ["#FFE7B6", "M42 4 Q29 12 14 34 Q29 26 52 30 Q48 16 42 4Z"],
    ["#E2BA96", "M42 4 Q40 17 48 29 L52 30 Q48 16 42 4Z"],
    ["#518D8D", "M7 33 Q28 40 53 34 Q70 30 77 17 Q81 28 73 35 Q62 44 35 47 Q15 47 7 33Z"],
    ["#32676C", "M11 38 Q34 44 63 35 Q74 31 77 25 Q77 34 66 40 Q54 46 35 47 Q18 47 11 38Z"],
    ["#D69285", "M8 34 Q27 41 53 34 Q72 29 77 20 Q75 31 55 38 Q26 45 10 37Z"],
    ["#F6D8A7", "M20 37 L22 38 L19 39 L16 38Z M29 38 L33 38 L31 40 L27 39Z M40 37 L44 36 L42 39 L38 39Z"],
  ],
  mauritiusPirogue: [
    ["#836963", "M35 6 L38 5 L44 38 L41 39Z"],
    ["#F8DFAB", "M37 6 Q24 14 15 34 Q28 29 53 30 Q47 18 37 6Z"],
    ["#D89379", "M37 6 Q44 22 53 30 L46 30 Q42 19 37 6Z M19 30 Q24 21 28 19 Q34 20 45 19 L47 23 Q36 26 19 30Z"],
    ["#557A78", "M6 34 Q24 42 53 34 Q69 29 79 24 Q77 34 65 40 Q42 49 20 45 Q11 42 6 34Z"],
    ["#7E555C", "M11 40 Q35 46 65 34 L78 27 Q74 38 57 43 Q29 51 11 40Z"],
    ["#E1A079", "M7 34 Q25 40 51 33 Q66 29 78 24 L76 28 Q66 34 53 37 Q24 44 8 37Z"],
  ],
  madagascarPirogue: [
    ["#805F52", "M29 41 L32 9 L35 9 L32 41Z"],
    ["#FFE4AD", "M19 18 Q36 14 57 3 Q55 16 64 31 Q43 27 17 34 Q23 26 19 18Z"],
    ["#D88964", "M19 18 Q36 14 57 3 L57 7 Q38 18 20 21Z M18 30 Q44 23 62 27 L64 31 Q43 27 17 34Z"],
    ["#835947", "M6 33 Q37 40 68 33 L79 29 Q73 40 60 43 Q26 48 11 40Z"],
    ["#DDA373", "M6 33 Q38 39 68 33 L79 29 L75 34 Q43 44 11 37Z M28 40 L34 46 L37 46 L31 39Z M54 39 L60 44 L63 43 L57 38Z"],
    ["#635754", "M20 45 Q41 48 65 42 L69 41 Q66 47 55 49 Q35 53 20 45Z"],
  ],
  veniceGondola: [
    ["#394454", "M5 30 Q18 38 32 39 Q56 43 73 31 Q78 27 79 19 L84 18 Q82 29 78 34 Q67 45 50 47 Q27 50 14 42Z"],
    ["#605960", "M7 32 Q39 52 70 36 Q77 32 83 21 Q79 32 74 37 Q45 54 15 41Z"],
    ["#AF665F", "M31 41 L34 34 L46 34 L51 39 L46 43Z M28 42 L48 41 L47 44 L33 45Z"],
    ["#E6D5AD", "M79 19 L80 14 L85 13 L86 15 L83 16 L83 19Z M22 42 Q34 46 48 43 L47 45 Q31 49 22 44Z"],
  ],
  britainFerry: [
    ["#B85F59", "M34 22 L35 9 L43 9 L45 22Z"],
    ["#4F5B62", "M35 9 L43 9 L43 12 L35 12Z"],
    ["#FAE5BD", "M18 33 L21 22 L28 20 L51 18 L56 21 L57 26 L67 25 L73 31 L68 36Z"],
    ["#607781", "M23 24 L29 23 L29 28 L22 29Z M33 23 L39 22 L39 27 L33 28Z M43 22 L49 21 L51 26 L43 27Z M60 28 L67 27 L70 30 L60 31Z"],
    ["#3E5B63", "M7 33 Q32 38 57 33 Q72 32 80 27 Q78 37 67 42 Q45 50 17 43Z"],
    ["#C06D5A", "M11 38 Q45 45 77 34 L74 37 Q44 49 14 41Z"],
  ],
  icelandBoat: [
    ["#5B626D", "M39 26 L40 8 L42 8 L42 26Z M35 13 L49 12 L49 14 L35 15Z"],
    ["#F1D7A4", "M24 33 L29 20 L51 18 L57 23 L60 33 L49 37Z"],
    ["#667E8B", "M30 24 L37 23 L37 29 L28 30Z M41 23 L49 22 L51 28 L41 29Z"],
    ["#576A7D", "M7 33 Q29 38 55 34 Q70 31 80 26 Q78 37 66 42 Q38 50 18 44Z"],
    ["#C18170", "M8 34 Q37 43 76 31 L75 35 Q38 47 12 38Z"],
  ],
  greenlandBoat: [
    ["#67717D", "M40 25 L40 11 L42 10 L43 24Z"],
    ["#F7E9CC", "M23 34 L27 20 L48 18 L55 21 L59 33 L47 39Z"],
    ["#819BA9", "M28 24 L34 23 L34 30 L27 31Z M37 23 L46 22 L49 28 L37 29Z M49 22 L53 23 L55 29 L52 29Z"],
    ["#AE625F", "M6 33 Q25 37 52 34 Q68 32 79 27 Q77 37 67 41 Q42 49 18 43Z"],
    ["#774E62", "M11 38 Q34 44 62 37 L77 32 Q72 41 61 43 Q31 50 15 42Z"],
    ["#E3B58C", "M7 34 Q34 40 74 30 L76 32 Q35 44 9 37Z"],
  ],
  statenIslandFerry: [
    ["#6D6868", "M42 20 L43 10 L47 10 L47 20Z"],
    ["#E0A56D", "M17 26 L23 20 L31 19 L34 16 L53 16 L57 20 L66 20 L72 26 L75 36 L10 38Z"],
    ["#627D89", "M23 25 L66 24 L69 28 L21 30Z M21 33 L70 31 L72 35 L19 37Z"],
    ["#F4C996", "M29 25 L31 25 L31 29 L29 29Z M39 25 L41 25 L41 29 L39 29Z M49 24 L51 24 L51 28 L49 28Z M59 24 L61 24 L61 28 L59 28Z M30 32 L32 32 L32 37 L30 37Z M41 32 L43 32 L43 36 L41 36Z M53 31 L55 31 L55 35 L53 35Z M63 31 L65 31 L65 35 L63 35Z"],
    ["#5F687A", "M6 36 Q38 41 78 32 Q77 40 66 44 Q37 52 15 43Z"],
    ["#C87954", "M6 35 Q38 40 79 31 L76 36 Q44 45 10 39Z"],
  ],
  sundarbansSkiff: [
    ["#51483A", "M4 27 Q19 37 43 33 Q65 30 80 19 Q76 33 65 39 Q38 51 17 44 Q9 40 4 27 Z"],
    ["#B28153", "M5 28 Q31 42 75 23 Q64 35 40 39 Q17 43 5 28 Z"],
    ["#63523E", "M14 32 Q37 37 68 27 Q50 39 26 38 Z"],
    ["#56746B", "M40 33 Q42 22 50 23 Q56 18 63 23 L67 28 Q60 34 44 36 Z"],
    ["#ADC3A3", "M43 31 L49 24 L52 24 L46 32 Z M51 32 L57 22 L59 23 L54 32 Z M46 26 L61 29 L60 30 L45 28 Z M51 23 L64 25 L64 27 L50 24 Z"],
    ["#865F3D", "M18 22 L19 20 L51 39 L54 39 L60 45 Q60 47 56 46 L50 42 L49 40 Z"],
  ],
};

/** The two white trails of its wake, which stay put as the boat rocks. */
export const WAKE = "M5 44 Q15 48 29 48 Q14 50 5 44 Z M45 49 Q64 48 78 41 Q67 49 45 49 Z";

/** Each island's boat, and where its box sits on the island (Mobile's
 * `IslandCanvas`). The islands Mobile gives none have no entry; those it
 * gives no boat of their own have the skiff it falls back to on the route
 * past its fourth island. */
const MOORINGS: Record<string, { boat: keyof typeof BOATS; at: [number, number] }> = {
  "Sri Lanka": { boat: "outrigger", at: [272, 39] },
  Maldives: { boat: "dhoni", at: [290, 192] },
  Mauritius: { boat: "mauritiusPirogue", at: [289, 334] },
  Madagascar: { boat: "madagascarPirogue", at: [281, 344] },
  Venice: { boat: "veniceGondola", at: [286, 228] },
  "Great Britain": { boat: "britainFerry", at: [282, 364] },
  Iceland: { boat: "icelandBoat", at: [290, 345] },
  Greenland: { boat: "greenlandBoat", at: [285, 345] },
  Manhattan: { boat: "statenIslandFerry", at: [273, 345] },
  Jamaica: { boat: "sundarbansSkiff", at: [292, 321] },
  "Galápagos": { boat: "sundarbansSkiff", at: [18, 357] },
  Hawaii: { boat: "hawaiiCanoe", at: [285, 344] },
  Japan: { boat: "sundarbansSkiff", at: [288, 371] },
  Komodo: { boat: "sundarbansSkiff", at: [41, 397] },
  Singapore: { boat: "sundarbansSkiff", at: [279, 388] },
};

/** The boat moored off the island named `name`, if it has one. */
export function mooringOf(name: string): { parts: Part[]; at: [number, number] } | null {
  const mooring = MOORINGS[name];
  return mooring ? { parts: BOATS[mooring.boat], at: mooring.at } : null;
}

/** Where the swell is for the island at `index` on the route, `ms` into it
 * (`islandWaterPhase`): neighbouring islands are a little out of step. */
export function swellPhase(ms: number, index: number): number {
  return (2 * Math.PI * (((ms % SWELL_MS) + SWELL_MS) % SWELL_MS)) / SWELL_MS + 1.7 * index;
}

/** How the boat sits at `phase`: drifting across and bobbing with the
 * swell, tipping with it, and the width of the shadow it casts. */
export function boatPose(phase: number): { dx: number; dy: number; degrees: number; shadow: number } {
  const swell = Math.sin(phase);
  return { dx: 1.5 * swell, dy: Math.cos(phase), degrees: (0.036 * swell * 180) / Math.PI, shadow: 56 + 2 * swell };
}
