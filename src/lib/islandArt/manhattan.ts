/**
 * Manhattan's scenery, from Ella Mobile's `manhattan_scenery.dart`, shape
 * for shape. Map points, as its shoreline.
 */

import { ArtPath, rect } from "./path";
import { type ArtCanvas, type Color, lerpColor } from "./canvas";
import type { IslandScenery } from "./scenery";

/** The two rivers widen into the harbor around the city. */
export function paintManhattanHarbor(canvas: ArtCanvas, shore: ArtPath): void {
  for (const [width, color] of [
    [22.0, 0xffaad2db],
    [9.0, 0xffb9dee2],
    [3.0, 0xffdaece7],
  ]) {
    canvas.drawPath(shore, { style: "stroke", strokeJoin: "round", strokeWidth: width, color });
  }
  canvas.drawShape(
    0xffa3cfd8,
    "M81 139 Q92 110 112 95 Q119 91 122 94 Q102 116 97 140 " +
      "Q87 162 89 184 Q82 178 81 139Z " +
      "M72 291 Q78 277 83 269 Q90 286 78 306 Q67 322 70 343 " +
      "Q64 351 62 338 Q59 316 72 291Z " +
      "M293 377 Q309 372 320 356 Q330 344 341 341 Q336 355 328 364 " +
      "Q315 379 293 377Z",
  );
  canvas.drawShape(
    0xccf4fbf3,
    "M132 119 Q144 117 148 111 Q153 107 158 108 Q153 110 150 114 Q144 122 132 119Z " +
      "M79 165 Q86 162 96 164 Q104 166 109 163 Q104 169 96 167 Q87 165 79 165Z " +
      "M347 149 Q355 151 362 145 Q367 142 374 144 Q367 145 364 149 Q355 155 347 149Z " +
      "M46 314 Q53 317 60 312 Q63 310 71 312 Q65 312 62 315 Q55 321 46 314Z " +
      "M288 411 Q299 412 304 405 Q307 401 315 403 Q310 404 307 408 Q299 415 288 411Z " +
      "M85 399 Q92 404 98 401 Q104 400 110 403 Q103 402 98 405 Q91 407 85 399Z",
  );
}

/** Street blocks and the long green rectangle of Central Park. */
export function paintManhattanLand(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xffdfc3a8,
    "M215 18 Q236 16 251 28 Q274 32 274 49 Q273 70 289 89 " +
      "Q301 106 298 120 Q298 143 312 155 Q325 173 311 194 " +
      "Q293 209 294 224 Q295 240 306 254 Q316 266 300 277 " +
      "Q280 287 278 305 Q287 326 270 339 Q260 349 254 368 " +
      "Q249 382 237 391 Q225 400 225 417 Q216 435 202 432 " +
      "Q181 432 164 418 Q154 413 146 414 Q136 403 134 392 " +
      "Q123 380 115 367 Q109 353 116 341 Q118 324 111 314 " +
      "Q108 303 119 289 Q132 277 131 267 Q134 262 142 258 " +
      "Q156 250 151 229 Q145 216 151 199 Q154 180 153 174 " +
      "Q150 166 162 153 Q171 138 169 118 Q168 110 179 102 " +
      "Q190 88 183 73 Q181 56 195 47 Q204 36 205 27Z",
  );
  canvas.drawShape(
    0xfff1dfc0,
    "M172 107 L277 61 L280 66 L169 115Z M173 126 L291 77 L294 82 L171 135Z " +
      "M163 152 L303 99 L307 105 L160 162Z M145 182 L316 128 L322 134 L145 191Z " +
      "M143 215 L320 155 L323 161 L144 224Z M149 245 L311 189 L309 198 L146 253Z " +
      "M122 277 L294 222 L297 230 L116 288Z M111 307 L309 248 L313 253 L107 318Z " +
      "M113 339 L297 273 L295 281 L108 348Z M117 367 L281 311 L280 319 L124 374Z " +
      "M131 393 L264 347 L258 358 L136 402Z M151 414 L246 382 L244 391 L159 421Z",
  );
  canvas.drawShape(
    0xfff1dfc0,
    "M222 18 Q221 50 238 80 Q251 104 243 150 Q239 176 250 210 " +
      "Q264 243 241 279 Q232 296 236 309 Q246 346 221 391 " +
      "L215 406 L207 407 Q227 367 226 341 Q225 327 223 318 " +
      "Q216 296 233 269 Q247 245 239 214 Q227 176 234 147 " +
      "Q241 105 229 81 Q212 48 215 18Z",
  );
  canvas.drawShape(
    0xffc69e8b,
    "M140 304 L157 298 L165 313 L145 321Z " +
      "M127 345 L140 340 L146 351 L135 356Z " +
      "M157 361 L175 355 L181 369 L165 376Z " +
      "M285 237 L301 232 L306 242 L293 248Z " +
      "M271 90 L290 83 L294 93 L276 103Z " +
      "M177 114 L192 109 L196 119 L180 126Z",
  );

  // The meadow, reservoir and paths sit inside the surrounding street grid.
  canvas.drawShape(0xff8ba889, "M162 170 L219 152 L247 227 L187 251Z");
  canvas.drawShape(0xffaec195, "M168 171 L216 156 L241 224 L192 244Z");
  canvas.drawShape(
    0xffd9d5ab,
    "M187 239 Q188 224 203 211 Q217 200 220 178 L223 184 " +
      "Q222 201 206 216 Q195 228 195 241Z " +
      "M182 214 Q191 205 204 204 Q216 204 229 200 L231 203 " +
      "Q219 209 205 207 Q193 209 184 219Z",
  );
  canvas.drawShape(
    0xff79aab5,
    "M178 177 L193 171 Q204 167 208 174 Q212 181 202 187 " + "L197 196 Q188 201 185 195 L179 190Z",
  );
  canvas.drawShape(0xffb1d1c9, "M183 178 L195 173 Q202 170 205 175 Q198 173 193 179 " + "Q186 186 184 187Z");
  canvas.drawShape(
    0xff7e9f7e,
    "M171 172 Q175 168 179 171 Q183 177 175 181 Q171 180 171 172Z " +
      "M206 160 Q217 155 218 164 Q220 171 213 174 Q207 172 206 160Z " +
      "M189 225 Q184 219 188 215 Q198 212 201 219 Q198 227 189 225Z " +
      "M223 211 Q230 204 234 211 Q238 220 231 222 Q225 223 223 211Z",
  );
}

/** Small blocks, Midtown's stepped tower and a taller downtown cluster. */
export function paintManhattanBuildings(canvas: ArtCanvas): void {
  const brick = 0xffc38377;
  const sandstone = 0xffd0af8c;
  const glass = 0xff8facb4;
  const slate = 0xff9299af;
  for (const [x, y, scale, height, wall] of [
    [202.0, 109.0, 0.7, 23.0, brick],
    [225.0, 101.0, 0.72, 20.0, sandstone],
    [256.0, 86.0, 0.82, 26.0, slate],
    [275.0, 96.0, 0.7, 24.0, glass],
    [164.0, 142.0, 0.62, 26.0, sandstone],
    [177.0, 147.0, 0.65, 22.0, brick],
    [292.0, 186.0, 0.81, 23.0, sandstone],
    [309.0, 185.0, 0.67, 24.0, brick],
    [276.0, 286.0, 0.79, 25.0, slate],
    [294.0, 298.0, 0.82, 36.0, glass],
    [251.0, 310.0, 0.75, 37.0, brick],
    [266.0, 318.0, 0.73, 24.0, slate],
    [120.0, 302.0, 0.64, 24.0, brick],
    [117.0, 371.0, 0.69, 28.0, sandstone],
    [135.0, 380.0, 0.69, 22.0, brick],
    [231.0, 370.0, 0.83, 26.0, glass],
    [248.0, 360.0, 0.73, 34.0, slate],
    [222.0, 386.0, 0.7, 23.0, sandstone],
  ]) {
    building(canvas, x, y, scale, height, wall);
  }

  // Empire State Building's stepped crown and spire.
  canvas.drawShape(0x30765d66, "M257 300 L277 291 L294 299 L279 310Z");
  canvas.drawShape(
    0xffaf8d7d,
    "M258 299 L258 272 L262 269 L262 259 L267 256 L267 247 L268 241 " +
      "L270 241 L272 250 L274 250 L274 257 L280 260 L280 270 L284 273 " +
      "L284 297 L271 304Z",
  );
  canvas.drawShape(
    0xffe2c7a1,
    "M258 299 L258 272 L262 269 L262 259 L267 256 L267 247 L269 247 " + "L269 257 L273 260 L273 270 L272 303Z",
  );
  canvas.drawShape(
    0xff867f85,
    "M268 241 L268 235 L269 235 L270 242Z M261 278 L263 278 L263 296 L261 295Z " +
      "M266 275 L268 275 L268 299 L266 298Z M276 277 L278 276 L278 298 L276 299Z",
  );
}

function building(canvas: ArtCanvas, x: number, y: number, scale: number, height: number, wall: Color): void {
  canvas.save();
  canvas.translate(x, y);
  canvas.scale(scale);
  canvas.drawShape(0x30765d66, "M-12 -1 L6 -7 L21 -3 L20 2 L-1 8Z");
  const face = new ArtPath()
    .moveTo(-10, -height)
    .lineTo(2, 1 - height)
    .lineTo(2, 2)
    .lineTo(-10, -2)
    .close();
  const side = new ArtPath()
    .moveTo(2, 1 - height)
    .lineTo(14, -4 - height)
    .lineTo(14, -3)
    .lineTo(2, 2)
    .close();
  canvas.drawPath(face, { color: wall });
  canvas.drawPath(side, { color: lerpColor(wall, 0xff5d5c70, 0.24) });
  canvas.translate(0, -height);
  canvas.drawShape(0xffe4d4c0, "M-10 0 L2 -6 L14 -4 L2 1Z");
  canvas.translate(0, height);
  const ink = { color: 0xbdf4e4c9 };
  for (let row = 7.0; row < height - 4; row += 6) {
    canvas.drawRect(rect.ltwh(-7, -row - 1.5, 2, 3), ink);
    canvas.drawRect(rect.ltwh(-2, -row, 2, 3), ink);
    canvas.drawRect(rect.ltwh(6, -row - 1, 2, 3), ink);
    canvas.drawRect(rect.ltwh(10, -row - 2.5, 2, 3), ink);
  }
  canvas.restore();
}

/** The torch, copper folds and stone pedestal, on Liberty Island offshore. */
export function paintManhattanLiberty(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xff9bc8d5,
    "M3 73 Q17 62 39 62 Q60 57 82 65 Q98 70 96 77 " + "Q90 88 64 88 Q31 94 11 84 Q4 81 3 73Z",
  );
  canvas.drawShape(
    0xffc9bea4,
    "M10 77 L21 69 L35 69 L38 64 L55 66 L67 62 L73 69 " + "L88 72 L84 80 L67 85 L49 84 L34 87 L14 83Z",
  );
  canvas.drawShape(
    0xff8ea98c,
    "M16 77 L24 72 L37 73 L40 68 L55 70 L66 66 L73 74 " + "L81 74 L77 80 L59 82 L45 81 L34 84 L18 80Z",
  );
  canvas.drawShape(0xffb0907d, "M30 75 L32 70 L37 69 L40 56 L60 55 L63 69 L68 71 " + "L68 76 L48 82Z");
  canvas.drawShape(
    0xffddc5a5,
    "M31 73 L36 71 L41 56 L54 58 L54 73 L47 78Z " +
      "M37 55 L59 53 L63 57 L61 60 L37 59Z " +
      "M30 74 L47 78 L67 73 L69 76 L48 81 L30 78Z",
  );
  canvas.drawShape(0xff987c71, "M45 73 L45 64 Q47 61 49 64 L49 73Z M55 71 L55 61 L57 61 L58 70Z");
  canvas.drawShape(
    0xff589186,
    "M39 55 Q43 47 44 41 Q45 35 41 31 Q37 31 34 27 " +
      "L28 18 L27 13 L30 12 L33 17 L39 23 Q42 26 47 25 " +
      "L56 25 Q62 28 65 36 L62 44 L58 45 L64 54 Q52 59 39 55Z",
  );
  canvas.drawShape(
    0xff8cc0a6,
    "M29 13 L31 18 L37 24 Q42 27 49 29 Q47 34 45 34 " +
      "Q42 30 38 30 L33 24 L28 16Z " +
      "M46 38 Q48 33 53 29 L56 31 Q56 38 53 42 Q52 48 56 55 " +
      "L50 56 L49 49 L45 55 L41 54Z",
  );
  canvas.drawShape(
    0xff7bae9b,
    "M47 22 Q47 16 52 14 Q57 14 60 19 L58 25 Q56 30 52 29 Q47 27 47 22Z " + "M55 36 L57 30 L64 30 L67 34 L61 43 L55 42Z",
  );
  canvas.drawShape(
    0xff528c82,
    "M45 19 L43 14 L49 16 L47 10 L52 15 L53 9 L56 15 " +
      "L60 11 L59 17 L64 15 L60 21 Q53 18 45 21Z " +
      "M59 31 L65 28 L69 31 L64 39 L59 37Z",
  );
  canvas.drawShape(0xff577f7c, "M26 17 L24 10 L28 9 L31 15Z M22 10 L22 8 L29 7 L30 10Z");
  canvas.drawShape(0xffefb36e, "M23 8 Q19 6 23 2 L26 0 Q25 4 28 5 L27 8Z");
  canvas.drawShape(
    0xcdeef7f1,
    "M5 79 Q11 82 19 82 Q24 81 28 83 Q17 87 5 79Z " + "M70 85 Q85 84 91 79 Q96 76 98 77 Q95 79 92 82 Q82 89 70 85Z",
  );
}

export const manhattanScenery: IslandScenery = {
  shallows: paintManhattanHarbor,
  ground: paintManhattanLand,
  bank: paintManhattanBuildings,
  landmark: (canvas) => paintManhattanLiberty(canvas),
};
