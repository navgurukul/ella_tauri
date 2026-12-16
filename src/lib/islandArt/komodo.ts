/**
 * Komodo's scenery, from Ella Mobile's `komodo_scenery.dart`, shape for
 * shape. Map points, as its shoreline.
 */

import type { ArtPath } from "./path";
import type { ArtCanvas } from "./canvas";
import type { IslandScenery } from "./scenery";

export function paintKomodoShallows(canvas: ArtCanvas, shore: ArtPath): void {
  for (const [width, color] of [
    [26.0, 0x6080c9c0],
    [15.0, 0xbd93d5c4],
    [5.0, 0xeaf3e9ca],
  ]) {
    canvas.drawPath(shore, { style: "stroke", strokeJoin: "round", strokeWidth: width, color });
  }
  // Reef shelves in the protected bays and a few strokes of foam offshore.
  canvas.drawShape(
    0x8889bfab,
    "M242 251 Q261 236 278 236 Q272 249 281 258 " +
      "Q291 267 305 264 L317 267 Q305 277 292 267 " +
      "Q274 259 262 267 Q250 272 242 264Z " +
      "M74 270 Q78 280 96 290 Q105 301 99 306 " +
      "Q94 297 78 290 Q67 284 74 270Z " +
      "M316 366 Q321 351 332 348 Q338 349 337 353 " +
      "Q327 359 324 371 Q321 376 316 366Z",
  );
  canvas.drawShape(
    0xd3f5f4dc,
    "M50 206 Q58 212 72 214 Q63 216 55 212Z " +
      "M326 83 Q336 85 344 92 Q335 89 326 88Z " +
      "M338 268 Q350 266 358 259 Q354 269 338 268Z " +
      "M138 450 Q148 453 153 449 Q150 455 138 450Z " +
      "M276 422 Q286 415 290 405 Q291 414 276 422Z",
  );
}

export function paintKomodoLand(canvas: ArtCanvas): void {
  // Dry grass is bright on the shoulders and darker in the gullies.
  canvas.drawShape(
    0xffc3ac69,
    "M190 17 Q212 10 230 32 Q229 54 255 68 " +
      "Q271 77 285 78 Q300 81 294 101 Q296 112 321 118 " +
      "Q340 128 333 151 Q331 164 342 185 Q350 195 332 202 " +
      "Q312 208 291 206 Q281 204 266 217 Q254 229 232 226 " +
      "Q214 227 204 245 Q197 260 207 279 Q216 297 239 298 " +
      "Q254 299 271 290 Q299 284 310 306 Q314 318 299 332 " +
      "Q288 346 282 360 Q275 372 252 371 Q232 380 240 401 " +
      "Q243 418 222 431 Q200 444 182 429 Q166 414 167 399 " +
      "Q167 389 185 379 Q197 367 186 346 Q179 323 152 322 " +
      "Q139 327 133 315 Q140 292 115 281 Q96 272 96 256 " +
      "Q96 247 108 239 Q122 229 110 217 Q94 213 88 198 " +
      "Q87 180 73 173 Q61 165 67 151 Q72 139 87 129 " +
      "Q100 122 92 108 Q88 97 104 90 Q117 87 120 68 " +
      "Q122 54 136 50 Q156 46 165 35Z",
  );
  canvas.drawShape(
    0xff83936a,
    "M174 29 Q190 17 204 26 Q222 40 213 57 " +
      "Q201 76 180 73 Q164 70 162 59 Q159 47 174 29Z " +
      "M92 106 Q110 101 123 106 Q136 115 129 130 " +
      "Q124 147 132 160 Q141 176 122 189 Q106 199 96 183 " +
      "Q97 167 81 158 Q75 147 92 137 Q102 123 92 106Z " +
      "M143 208 Q160 189 177 194 Q197 202 189 223 " +
      "Q182 238 183 256 Q179 279 159 273 Q140 270 137 252 " +
      "Q143 240 135 226 Q134 215 143 208Z " +
      "M214 317 Q235 305 260 311 Q273 317 272 331 " +
      "Q269 346 251 350 Q231 352 217 366 Q206 365 201 352 " +
      "Q197 337 214 317Z " +
      "M171 406 Q176 386 193 385 Q211 381 228 399 " +
      "Q237 417 215 429 Q194 437 182 425Z",
  );
  canvas.drawShape(
    0xffe0b971,
    "M191 84 Q221 64 249 77 Q266 89 272 105 " +
      "Q250 121 221 117 Q199 118 188 107 Q182 98 191 84Z " +
      "M146 171 Q180 164 201 181 Q220 195 210 218 " +
      "Q207 204 188 194 Q167 183 145 194 Q131 191 146 171Z " +
      "M105 254 Q118 243 128 253 Q135 268 146 278 " +
      "Q132 281 116 272Z " +
      "M225 269 Q237 291 262 285 Q282 279 299 294 " +
      "Q306 302 306 314 Q294 304 273 303 Q245 314 223 300Z",
  );
  canvas.drawShape(
    0xffaf8c58,
    "M183 76 Q199 69 216 72 Q192 84 193 100 " +
      "Q195 113 180 126 Q171 133 155 136 " +
      "Q174 123 174 101 Q171 88 183 76Z " +
      "M138 187 Q162 172 180 180 Q151 188 146 207 " +
      "Q144 218 151 226 Q133 220 131 204Z " +
      "M186 272 Q197 266 202 282 Q207 296 221 307 " +
      "Q199 307 187 291Z " +
      "M278 303 Q298 308 301 322 Q289 334 278 346 " +
      "Q286 325 278 303Z " +
      "M238 383 Q253 394 249 411 Q241 426 224 432 " +
      "Q239 417 233 406Z",
  );
  // Pink sand in the bay, with a finer pale line where the tide reaches it.
  canvas.drawShape(
    0xffe6a28b,
    "M228 247 Q239 234 254 235 Q268 235 280 225 " +
      "Q299 209 323 215 Q306 220 293 224 Q280 234 272 242 " +
      "Q259 248 247 247 Q238 247 228 259Z " +
      "M258 374 Q271 369 279 359 Q286 354 297 350 " +
      "Q292 373 266 383 Q259 384 254 391Z",
  );
  canvas.drawShape(
    0xffffcbb0,
    "M228 250 Q241 241 253 241 Q270 239 284 228 " +
      "Q296 219 312 217 Q294 224 281 235 " +
      "Q268 248 247 246 Q236 247 229 255Z " +
      "M262 378 Q283 371 293 356 Q291 373 261 382Z",
  );
  canvas.drawShape(
    0xff9e9c65,
    "M294 242 Q301 232 313 234 Q323 236 321 243 " +
      "Q314 253 300 251 Q292 252 294 242Z " +
      "M44 260 Q50 253 61 255 Q68 263 60 267 " +
      "Q47 271 44 260Z M97 375 Q103 363 116 365 " +
      "Q127 371 118 378 Q101 385 97 375Z",
  );
  for (const [x, y, scale] of [
    [119.0, 94.0, 0.77],
    [214.0, 84.0, 1.02],
    [112.0, 249.0, 0.78],
    [189.0, 233.0, 0.88],
    [305.0, 315.0, 0.86],
    [239.0, 375.0, 0.76],
  ]) {
    canvas.save();
    canvas.translate(x, y);
    canvas.scale(scale);
    lontarPalm(canvas);
    canvas.restore();
  }
}

function lontarPalm(canvas: ArtCanvas): void {
  canvas.drawShape(0xff788762, "M-12 2 Q-1 -1 10 2 Q13 5 2 6 Q-9 7 -12 2Z");
  canvas.drawShape(0xff806950, "M-3 4 Q-2 -7 0 -17 L4 -17 Q1 -7 2 4Z");
  canvas.drawShape(
    0xff587753,
    "M2 -16 Q-5 -16 -15 -22 Q-17 -26 -11 -25 " +
      "Q-15 -32 -8 -31 Q-9 -36 -4 -34 Q0 -32 1 -28 " +
      "Q2 -37 7 -34 Q11 -34 9 -29 Q15 -32 17 -27 " +
      "L13 -23 Q19 -23 16 -20 Q9 -17 2 -16Z",
  );
  canvas.drawShape(0xff9da166, "M1 -18 L-10 -29 Q-4 -29 1 -23 L5 -31 " + "L6 -29 L4 -22 L14 -26 Q11 -22 1 -18Z");
}

/** The same Komodo dragon appears on the map and the earned stamp. */
export function paintKomodoDragon(canvas: ArtCanvas): void {
  // A sunlit rock shelf, with a shallow shadow beneath the lizard.
  canvas.drawShape(
    0xffac815a,
    "M3 71 Q17 65 32 66 Q51 58 73 65 Q91 60 112 65 " +
      "Q130 64 140 74 Q145 83 130 88 Q106 94 79 92 " +
      "Q57 95 37 91 Q15 91 4 83 Q0 77 3 71Z",
  );
  canvas.drawShape(
    0xffdbb479,
    "M6 72 Q20 66 36 69 Q55 62 71 69 Q91 65 115 68 " +
      "Q133 68 139 76 Q134 83 116 87 Q91 90 73 88 " +
      "Q55 92 33 87 Q14 88 6 80Z",
  );
  canvas.drawShape(
    0xffb89a67,
    "M15 77 Q32 73 44 76 Q57 80 76 76 Q99 70 121 77 " + "Q129 85 105 86 Q70 94 42 86 Q20 87 15 77Z",
  );
  // Far legs, under the belly and neck.
  canvas.drawShape(
    0xff525b43,
    "M44 58 Q44 48 52 45 L66 48 Q68 56 62 61 " +
      "L53 63 L55 72 L63 73 Q68 77 61 79 L53 78 " +
      "L47 80 L44 76 L45 72Z " +
      "M91 50 L104 44 Q111 48 110 54 L103 59 L103 68 " +
      "L110 71 Q114 74 110 77 L101 74 L95 77 L93 72 " +
      "L97 62Z",
  );
  // Low belly, long tapering tail and a broad monitor-lizard head.
  canvas.drawShape(
    0xff4c5540,
    "M1 36 Q2 26 13 20 Q20 15 31 17 Q18 20 12 29 " +
      "Q6 39 16 45 Q24 49 36 44 Q47 33 62 33 " +
      "Q76 31 88 34 Q100 34 108 24 Q114 16 124 17 " +
      "Q132 18 139 23 Q145 28 141 35 Q138 40 127 41 " +
      "L117 41 Q111 46 106 53 Q98 65 83 68 " +
      "Q64 73 48 64 Q41 60 33 59 Q21 61 12 56 " +
      "Q2 51 1 43Z",
  );
  canvas.drawShape(
    0xff737c54,
    "M5 37 Q8 31 12 26 Q6 39 15 48 " +
      "Q25 54 39 47 Q50 35 65 36 Q78 34 90 38 " +
      "Q102 37 110 27 Q116 18 126 20 Q137 20 140 29 " +
      "Q139 35 129 37 L115 37 Q109 42 103 51 " +
      "Q96 61 81 64 Q65 68 52 61 Q43 55 33 55 " +
      "Q15 59 8 49 Q4 45 5 37Z",
  );
  canvas.drawShape(
    0xff99a16b,
    "M12 47 Q24 53 39 46 Q48 36 61 36 Q80 34 91 39 " +
      "Q77 39 67 46 Q56 53 43 53 Q27 58 12 47Z " +
      "M93 39 Q105 34 112 26 Q119 17 131 22 L138 26 " +
      "Q128 25 122 30 Q113 33 108 41 Q102 45 93 46Z",
  );
  canvas.drawShape(
    0xffa6a071,
    "M52 58 Q67 62 79 58 Q94 55 103 48 Q100 59 86 63 " + "Q68 70 52 58Z M118 35 L138 31 Q137 37 127 38 " + "L115 38Z",
  );
  // The nearer foreleg and hind leg spread into broad, clawed feet.
  canvas.drawShape(
    0xff4c5540,
    "M51 49 Q59 45 64 51 Q72 59 64 66 L55 72 " +
      "Q52 77 60 77 L66 79 L65 84 L58 83 L53 86 " +
      "L48 82 L44 83 Q39 80 43 73 L49 63 Q45 57 51 49Z " +
      "M89 52 Q97 47 102 53 Q109 59 103 66 L96 72 " +
      "L99 77 L109 77 L114 81 L109 84 L104 81 " +
      "L101 85 L95 82 L89 84 L86 79 L87 72 L92 64 " +
      "Q86 62 89 52Z",
  );
  canvas.drawShape(
    0xff879160,
    "M51 53 Q57 47 61 53 Q68 58 61 64 L51 73 " +
      "L51 79 L46 81 Q40 79 46 72 L53 63 Q50 60 51 53Z " +
      "M92 53 Q99 51 101 57 Q104 62 98 67 L92 73 " +
      "L94 79 L89 81 L88 76 L92 67 Q94 64 92 53Z",
  );
  canvas.drawShape(0xffffda7d, "M138 33 L141 34 L144 32 L143 35 L144 37 " + "L141 36 L138 36Z");
  canvas.drawShape(
    0xff333c34,
    "M117 26 Q121 23 125 26 Q124 30 120 30 Q117 30 117 26Z " +
      "M134 26 Q137 25 138 27 Q137 29 134 28Z " +
      "M122 34 Q133 35 141 31 L140 34 Q130 37 122 35Z",
  );
  canvas.drawShape(0xfff7cb79, "M119 26.5 Q121 24.5 123 26.5 Q122 28.5 120 28Z");
  canvas.drawShape(
    0xff60704f,
    "M25 50 L29 48 L32 50 L30 53Z M39 45 L43 42 L46 44 L44 47Z " +
      "M49 39 L54 37 L58 39 L55 42Z M60 43 L65 41 L69 43 L67 47Z " +
      "M71 37 L76 37 L79 40 L75 42Z M79 47 L83 45 L88 47 L85 51Z " +
      "M92 42 L96 40 L99 42 L97 46Z M104 34 L107 31 L111 33 L108 36Z",
  );
}

export const komodoScenery: IslandScenery = {
  shallows: paintKomodoShallows,
  ground: paintKomodoLand,
  landmark: (canvas) => paintKomodoDragon(canvas),
};
