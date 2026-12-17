/**
 * Greenland's scenery, from Ella Mobile's `greenland_scenery.dart`, shape
 * for shape. Map points, as its shoreline.
 */

import type { ArtPath } from "./path";
import type { ArtCanvas } from "./canvas";
import type { IslandScenery } from "./scenery";

/** Deep-blue water reaches the glacier at the head of the western fjord. */
export function paintGreenlandSea(canvas: ArtCanvas, shore: ArtPath): void {
  for (const [width, color] of [
    [20.0, 0xffa9ccdf],
    [8.0, 0xffb9d9e5],
    [3.0, 0xffd1e7ec],
  ]) {
    canvas.drawPath(shore, { style: "stroke", strokeJoin: "round", strokeWidth: width, color });
  }
  canvas.drawShape(
    0xffa4cadb,
    "M23 207 Q32 197 62 204 Q96 207 112 191 Q134 179 150 185 " +
      "Q164 190 161 205 Q155 220 129 225 Q112 225 96 232 " +
      "Q79 241 58 234 Q41 226 23 207Z",
  );
  canvas.drawShape(
    0xc7eff8fb,
    "M41 155 Q50 157 58 153 Q63 149 68 152 Q62 151 57 157 Q48 161 41 155Z " +
      "M20 226 Q28 231 36 228 Q42 225 48 228 Q42 228 37 231 Q28 234 20 226Z " +
      "M344 184 Q352 185 359 180 Q364 178 369 179 Q365 180 361 184 Q353 188 344 184Z " +
      "M303 362 Q312 363 317 358 Q322 355 329 357 Q322 358 319 361 Q312 366 303 362Z " +
      "M206 451 Q214 449 220 445 Q226 442 233 443 Q227 444 222 448 Q216 452 206 451Z",
  );
  // Low pieces of drift ice.
  canvas.drawShape(
    0xff8dbacd,
    "M37 110 L42 103 L54 100 L63 104 L61 112 L51 116Z " +
      "M20 303 L28 297 L39 297 L41 304 L32 309Z " +
      "M348 257 L357 249 L370 251 L374 258 L360 263Z " +
      "M255 423 L262 415 L272 416 L279 423 L272 429 L259 429Z",
  );
  canvas.drawShape(
    0xfff3f8f5,
    "M37 108 L42 101 L54 98 L63 102 L55 108 L45 111Z " +
      "M20 301 L28 295 L39 295 L40 301 L30 305Z " +
      "M348 254 L357 247 L370 249 L374 255 L361 258Z " +
      "M255 421 L262 413 L272 414 L279 421 L267 425Z",
  );
}

/** A sheet of pale ice spreads out from its rocky, ice-free coast. */
export function paintGreenlandLand(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xffb6b2b9,
    "M178 17 Q210 6 237 23 Q262 23 266 41 Q271 54 285 62 " +
      "Q294 70 292 81 Q298 98 309 103 Q325 117 316 134 " +
      "Q312 146 325 154 Q332 161 316 170 Q302 180 307 192 " +
      "Q311 201 324 208 Q335 222 319 231 Q303 240 305 250 " +
      "Q304 262 315 273 Q320 288 300 296 Q283 301 282 320 " +
      "Q281 333 288 341 Q279 362 252 375 Q236 386 231 400 " +
      "Q223 422 199 432 Q184 438 168 424 Q159 416 143 416 " +
      "Q130 418 122 404 Q114 392 100 389 Q85 386 86 371 " +
      "Q83 352 61 340 Q50 333 55 318 Q69 303 72 291 " +
      "Q72 281 66 268 Q63 255 81 248 Q102 241 124 233 " +
      "Q150 226 162 207 Q171 190 151 170 Q132 162 107 177 " +
      "Q80 189 74 175 Q72 163 87 153 Q102 142 101 126 " +
      "Q101 117 117 112 Q133 104 133 89 Q133 75 149 67 " +
      "Q166 57 166 36 Q168 22 178 17Z",
  );
  canvas.drawShape(
    0xff9f9da9,
    "M92 154 L106 134 L123 128 L128 119 L151 118 " +
      "Q143 134 131 138 Q111 145 103 165 L87 173Z " +
      "M67 268 Q73 255 94 250 Q112 249 133 236 Q125 251 114 259 " +
      "Q108 269 96 270 Q78 267 72 277Z " +
      "M77 346 Q86 334 105 337 Q124 340 134 333 Q129 352 113 355 " +
      "Q100 356 88 362Z " +
      "M220 386 Q230 374 246 371 Q258 363 266 357 " +
      "Q263 372 247 382 Q235 386 231 397Z",
  );
  canvas.drawShape(
    0xffe8eff0,
    "M188 27 Q202 16 220 24 Q239 30 251 34 " +
      "Q257 42 262 56 Q269 67 283 73 Q292 83 281 93 " +
      "Q273 103 283 115 Q301 127 300 141 Q299 150 291 154 " +
      "Q278 160 281 174 Q281 187 296 202 Q306 213 296 224 " +
      "Q283 238 290 251 Q305 274 287 284 Q273 293 265 314 " +
      "Q259 327 245 329 Q229 332 222 348 Q215 363 201 362 " +
      "Q185 359 182 344 Q178 328 188 316 Q199 304 191 290 " +
      "Q183 280 185 260 Q186 237 174 223 Q169 217 159 220 " +
      "Q175 197 161 179 Q155 174 152 168 Q146 156 159 144 " +
      "Q171 133 168 120 Q164 105 175 89 Q184 78 181 65 " +
      "Q174 49 188 27Z",
  );
  canvas.drawShape(
    0xffcadfe7,
    "M210 28 Q224 30 236 40 Q251 52 248 66 Q245 83 262 96 " +
      "Q285 110 279 132 Q273 148 255 157 Q232 167 220 155 " +
      "Q239 153 253 135 Q263 117 244 104 Q223 90 227 69 " +
      "Q229 46 210 28Z " +
      "M255 230 Q259 247 248 260 Q234 275 240 295 Q245 315 222 328 " +
      "Q244 330 255 316 Q263 302 258 295 Q249 282 260 267 Q272 252 255 230Z",
  );
  canvas.drawShape(
    0xfff7f9f4,
    "M190 35 Q203 25 217 34 Q224 44 223 54 Q212 43 199 49 " +
      "Q191 51 186 59 Q184 46 190 35Z " +
      "M251 72 Q266 78 275 89 Q269 94 273 105 Q263 98 258 92 Q254 86 251 72Z " +
      "M213 105 Q214 120 207 132 Q201 141 199 151 Q186 144 192 132 Q199 121 213 105Z " +
      "M267 174 Q279 187 285 200 Q277 208 269 205 Q264 195 267 174Z " +
      "M210 259 Q213 274 229 279 Q228 289 233 300 Q212 294 206 277Z " +
      "M201 315 Q197 329 201 338 Q205 345 214 348 Q205 357 196 348 Q187 334 201 315Z",
  );
  canvas.drawShape(
    0xffa7c4d2,
    "M196 170 Q206 184 221 191 Q242 199 247 222 " +
      "Q249 238 237 251 Q227 263 235 279 Q214 273 203 256 " +
      "Q189 239 190 218 Q190 204 179 191 Q189 184 196 170Z",
  );
  canvas.drawShape(
    0xffbdd5de,
    "M221 197 Q242 208 243 222 Q243 238 232 250 " +
      "Q225 260 228 270 Q221 264 223 255 Q226 247 232 240 " +
      "Q243 219 221 197Z",
  );
  // Broken seams across the glacier where it spills into the fjord.
  canvas.drawShape(
    0xff8eaec3,
    "M193 170 Q181 179 179 189 Q176 201 161 213 L150 213 " + "L153 199 L149 186 Q154 175 163 169 Q174 162 193 170Z",
  );
  canvas.drawShape(
    0xffd3e9ef,
    "M193 170 Q181 175 174 189 Q168 200 155 206 L156 196 " + "L150 186 Q154 177 165 171 Q176 165 193 170Z",
  );
  canvas.drawShape(
    0xfff2f7f5,
    "M156 183 L162 175 L167 177 L162 184 L158 194Z " + "M168 187 L176 175 L181 174 L176 181 L171 191Z",
  );
}

/** Small, bright wooden houses on the rocky shore, clear of the trail. */
export function paintGreenlandSettlement(canvas: ArtCanvas): void {
  for (const [x, y, scale, wall] of [
    [83.0, 271.0, 0.9, 0xffc6746a],
    [107.0, 263.0, 0.75, 0xffdaaa6b],
    [97.0, 293.0, 0.87, 0xff6e9fac],
    [273.0, 341.0, 0.86, 0xffcb8270],
    [252.0, 354.0, 0.73, 0xffdbac71],
  ]) {
    canvas.save();
    canvas.translate(x, y);
    canvas.scale(scale);
    canvas.drawShape(0x40827c8f, "M-13 0 L7 -4 L20 -2 L15 4 L-7 6Z");
    canvas.drawShape(wall, "M-11 -11 L-4 -22 L6 -17 L14 -16 L14 -2 L5 3 L-11 1Z");
    canvas.drawShape(0x2c604d60, "M5 -13 L14 -16 L14 -2 L5 3Z");
    canvas.drawShape(0xff5b6576, "M-13 -10 L-5 -23 L5 -27 L16 -16 L5 -11 L-4 -19Z");
    canvas.drawShape(
      0xffe9f0eb,
      "M-7 -8 L-3 -8 L-3 -3 L-7 -3Z M0 -7 L3 -7 L3 -2 L0 -2Z " + "M8 -9 L11 -10 L11 -5 L8 -4Z M-4 1 L-4 -2 L0 -2 L0 2Z",
    );
    canvas.restore();
  }
}

/** Blue facets and floating ice at the mouth of Ilulissat Icefjord. */
export function paintGreenlandIcebergs(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xff9ac4d5,
    "M1 61 Q13 55 31 56 Q48 61 62 56 Q83 51 101 58 " + "Q111 64 106 72 Q100 82 75 83 Q55 87 33 83 Q6 83 1 74Z",
  );
  canvas.drawShape(
    0xff80aebf,
    "M8 60 L19 47 L25 47 L33 38 L39 49 L48 57 L42 65 " +
      "Q27 72 8 60Z M74 62 L81 52 L85 50 L92 38 " +
      "L98 46 L100 55 L107 63 Q95 70 74 62Z",
  );
  canvas.drawShape(
    0xffc2dee7,
    "M8 60 L19 47 L25 47 L33 38 L32 52 L28 63 Q16 66 8 60Z " + "M74 62 L85 50 L92 38 L94 48 L86 62Z",
  );
  canvas.drawShape(
    0xfff1f7f6,
    "M28 63 L37 48 L42 33 L52 21 L57 9 L63 14 L72 12 " + "L78 32 L87 46 L89 58 L96 65 Q83 73 66 75 Q43 75 28 63Z",
  );
  canvas.drawShape(
    0xffb7d8e4,
    "M57 9 L63 14 L72 12 L78 32 L87 46 L89 58 L96 65 " + "Q83 73 66 75 L61 70 L67 58 L62 48 L67 35 L61 27Z",
  );
  canvas.drawShape(0xff95bfcf, "M71 29 L76 28 L82 40 L78 48 L86 61 L74 67 " + "L67 59 L72 50 L69 42Z");
  canvas.drawShape(
    0xffc9e5eb,
    "M53 27 L57 18 L60 29 L58 38 L54 44 L50 45Z " + "M39 54 L44 44 L49 42 L46 53 L43 57Z",
  );
  canvas.drawShape(
    0xd3f2f8f6,
    "M6 72 Q22 77 34 73 Q40 72 48 74 Q40 74 34 77 Q17 80 6 72Z " +
      "M52 78 Q70 81 85 75 Q93 72 102 73 Q94 74 88 78 Q73 85 52 78Z " +
      "M12 66 L17 62 L24 63 L27 67 L18 68Z M95 67 L101 63 L108 65 L107 69Z",
  );
}

export const greenlandScenery: IslandScenery = {
  shallows: paintGreenlandSea,
  ground: paintGreenlandLand,
  bank: paintGreenlandSettlement,
  landmark: (canvas) => paintGreenlandIcebergs(canvas),
};
