/**
 * The Galápagos' scenery, from Ella Mobile's `galapagos_scenery.dart`, shape
 * for shape. Map points, as its shoreline.
 */

import type { ArtPath } from "./path";
import type { ArtCanvas } from "./canvas";
import type { IslandScenery } from "./scenery";

/** Dark volcanic ledges with a thin break of Pacific surf. */
export function paintGalapagosShallows(canvas: ArtCanvas, shore: ArtPath): void {
  for (const [width, color] of [
    [24.0, 0x817bbab7],
    [13.0, 0xb78ccfc4],
    [4.5, 0xedf0f6e4],
  ]) {
    canvas.drawPath(shore.shift([0, 1]), { style: "stroke", strokeJoin: "round", strokeWidth: width, color });
  }
  canvas.drawShape(
    0xb1f1fcf4,
    "M239 39 Q247 39 256 34 Q249 42 239 42Z " +
      "M310 90 Q307 101 317 105 Q306 104 306 96Z " +
      "M54 205 Q45 210 45 220 Q41 209 54 205Z " +
      "M313 264 Q316 252 325 249 Q318 255 316 264Z " +
      "M328 290 Q336 287 343 288 Q337 290 328 291Z " +
      "M264 395 Q269 389 270 383 Q272 390 264 395Z " +
      "M115 418 Q119 424 120 431 Q114 427 112 422Z",
  );
}

export function paintGalapagosLand(canvas: ArtCanvas): void {
  // Broken lava ledges run around the dry highlands and through the islets.
  canvas.drawShape(
    0xff74696e,
    "M132 25 Q140 48 116 71 Q97 96 104 114 Q93 124 78 124 " +
      "Q65 122 66 136 Q74 143 81 152 Q91 161 82 179 " +
      "Q83 194 88 201 Q99 214 77 226 Q74 237 90 244 " +
      "Q104 254 102 273 Q96 286 75 284 L51 317 L27 262 L35 108Z " +
      "M230 4 Q248 17 242 42 Q248 56 265 37 L378 62 L369 427 " +
      "L294 454 L209 456 Q234 439 232 421 Q234 407 245 395 " +
      "Q244 375 234 367 Q228 349 246 334 Q258 323 256 307 " +
      "Q254 288 273 275 Q286 264 275 251 Q265 237 289 224 " +
      "Q308 214 300 199 Q288 184 297 165 Q309 149 305 138 " +
      "Q300 135 278 119 Q258 103 269 88 Q282 71 264 71 " +
      "Q241 83 222 68 Q208 58 221 41 Q225 28 214 12Z " +
      "M60 306 Q91 309 105 332 Q98 347 113 358 Q124 370 115 385 " +
      "Q119 394 134 404 Q145 416 144 427 Q165 425 179 436 " +
      "Q191 443 208 437 L213 465 L75 446Z",
  );
  canvas.drawShape(
    0xff958078,
    "M67 117 Q72 122 82 121 Q96 117 100 105 L104 110 " +
      "Q93 132 78 129 L71 132Z " +
      "M58 219 Q70 213 78 208 L80 212 Q75 221 62 227Z " +
      "M291 120 Q304 132 315 134 Q328 138 327 147 Q317 142 309 143 " +
      "Q298 137 291 120Z " +
      "M310 201 Q323 213 316 225 Q306 234 295 236 " +
      "Q308 225 311 217Z " +
      "M266 299 Q273 313 268 324 L256 336 Q262 324 266 299Z " +
      "M135 408 Q143 411 147 426 Q159 428 172 433 " +
      "Q159 428 139 434 Q135 424 135 408Z " +
      "M334 268 Q340 258 348 260 L353 267 L343 271 L331 275Z " +
      "M289 384 Q298 377 304 378 L311 385 L300 389 L286 390Z",
  );
  // Patches of scrub interrupt old lava flows without obscuring the trail.
  canvas.drawShape(
    0xffc1a17d,
    "M166 42 Q187 32 207 42 Q214 49 208 68 Q204 84 225 93 " +
      "Q243 102 251 121 Q260 136 289 145 Q297 155 286 169 " +
      "Q270 186 277 202 Q288 221 262 229 Q239 240 250 265 " +
      "Q263 285 242 299 Q218 315 233 340 Q240 351 224 366 " +
      "Q211 380 221 397 Q226 409 214 423 Q194 439 179 421 " +
      "Q155 408 150 393 Q145 382 147 368 Q147 351 127 344 " +
      "Q111 335 115 321 Q123 301 107 289 Q110 271 125 263 " +
      "Q144 246 132 230 Q120 214 128 199 Q140 179 122 168 " +
      "Q109 157 120 142 Q133 127 132 112 Q131 99 150 88 " +
      "Q164 80 153 68 Q149 54 166 42Z",
  );
  canvas.drawShape(
    0xff9da575,
    "M156 87 Q181 74 201 90 Q213 100 207 116 Q200 133 217 143 " +
      "Q236 151 224 169 Q218 182 237 190 Q262 202 251 216 " +
      "Q238 239 211 231 Q190 226 181 246 Q174 261 151 255 " +
      "Q131 248 143 225 Q151 209 141 193 Q134 181 148 166 " +
      "Q158 155 149 143 Q134 129 147 113Z " +
      "M143 270 Q163 268 173 284 Q182 295 204 293 " +
      "Q223 291 226 310 Q229 325 218 337 Q208 352 212 369 " +
      "Q217 387 204 400 Q193 412 180 399 Q167 388 176 375 " +
      "Q183 360 166 353 Q148 349 146 332 Q148 317 131 307 " +
      "Q116 296 132 280Z",
  );
  // Caldera rims, their dark bowls, and short, eroded channels.
  canvas.drawShape(
    0xff85746f,
    "M161 46 Q169 32 184 29 Q200 28 214 38 L220 55 " +
      "Q211 69 192 74 Q174 75 160 64 Q151 58 161 46Z " +
      "M223 249 Q230 232 250 231 Q271 228 284 242 Q291 254 281 268 " +
      "Q266 281 244 275 Q218 268 223 249Z " +
      "M124 359 Q136 350 152 357 Q167 364 163 378 " +
      "Q162 391 144 393 Q126 390 120 376 Q117 366 124 359Z",
  );
  canvas.drawShape(
    0xff685f65,
    "M164 50 Q177 37 189 37 Q207 37 214 50 Q204 60 189 61 " +
      "Q173 61 164 50Z " +
      "M226 251 Q240 237 257 238 Q273 239 282 249 " +
      "Q270 262 256 263 Q241 264 226 251Z " +
      "M124 367 Q137 358 151 364 Q160 367 161 376 " +
      "Q150 382 139 380 Q128 379 124 367Z",
  );
  canvas.drawShape(
    0xffd1ad85,
    "M161 48 Q174 35 189 35 Q206 34 214 45 Q198 39 189 41 " +
      "Q176 41 161 48Z M160 64 L178 71 L168 80 L164 73Z " +
      "M228 249 Q238 236 254 234 L270 238 Q251 237 240 247Z " +
      "M244 272 Q256 270 273 264 L264 276 L261 284 L252 279Z " +
      "M122 365 Q134 354 150 360 L156 365 Q141 359 122 365Z " +
      "M145 390 L160 386 L157 397 L149 397Z",
  );
  for (const [x, y, size] of [
    [140.0, 111.0, 0.58],
    [85.0, 174.0, 0.46],
    [166.0, 179.0, 0.38],
    [142.0, 252.0, 0.55],
    [99.0, 296.0, 0.73],
    [244.0, 314.0, 0.58],
    [213.0, 365.0, 0.52],
    [174.0, 416.0, 0.49],
  ]) {
    canvas.save();
    canvas.translate(x, y);
    canvas.scale(size);
    pricklyPear(canvas);
    canvas.restore();
  }
  canvas.drawShape(
    0xff79766c,
    "M124 65 L132 61 L137 65 L131 69 L124 67Z " +
      "M246 107 L254 105 L261 111 L257 116 L246 114Z " +
      "M91 215 L94 208 L101 208 L104 215 L97 219Z " +
      "M151 275 L157 272 L164 276 L159 280 L153 279Z " +
      "M211 280 L217 277 L221 282 L216 286 L210 285Z " +
      "M236 367 L241 360 L248 365 L244 369Z " +
      "M108 389 L113 385 L119 389 L117 393Z " +
      "M204 417 L210 413 L215 416 L212 420 L205 420Z",
  );
}

/** The same saddleback tortoise is drawn on the trail and the earned stamp. */
export function paintGalapagosTortoise(canvas: ArtCanvas): void {
  canvas.drawShape(
    0xff9da575,
    "M3 74 Q12 66 28 68 L88 64 Q111 65 129 73 " + "Q132 83 122 89 Q103 96 77 96 L25 92 Q7 90 3 83Z",
  );
  canvas.drawShape(
    0xffa1af79,
    "M4 80 Q25 82 49 83 Q68 84 87 81 Q104 77 125 79 " + "Q115 88 88 91 Q60 95 36 90 Q18 90 4 80Z",
  );
  canvas.save();
  canvas.translate(118, 78);
  canvas.scale(0.78);
  pricklyPear(canvas);
  canvas.restore();
  canvas.drawShape(
    0xff7c845f,
    "M14 71 Q25 66 53 68 Q71 69 94 77 Q99 82 92 86 " + "Q76 91 35 89 Q15 89 10 83Z",
  );
  // Far legs and tail, with the near legs supporting the heavy shell.
  canvas.drawShape(
    0xff525447,
    "M21 57 Q18 69 9 68 Q7 73 16 75 Q24 75 29 69Z " +
      "M36 60 L43 64 L40 77 Q37 81 29 80 L27 77 L29 65Z " +
      "M69 62 L83 66 L88 79 Q85 83 77 80 L71 72Z",
  );
  canvas.drawShape(
    0xff7b8160,
    "M28 59 Q43 56 48 66 Q46 71 46 77 L50 82 " +
      "Q46 87 37 84 Q29 83 30 77 L30 70Z " +
      "M65 62 Q77 56 84 60 Q90 65 86 73 L84 80 L90 83 " +
      "Q88 88 77 87 Q71 87 69 82 L72 71Z",
  );
  // Raised front of the shell leaves room for the extended neck.
  canvas.drawShape(
    0xff656e51,
    "M76 57 Q82 38 88 25 Q91 17 97 12 Q102 8 110 12 " +
      "L115 16 Q117 20 113 23 L104 24 Q99 24 97 31 " +
      "Q95 43 91 53 Q88 62 82 67 L73 68Z",
  );
  canvas.drawShape(
    0xff929474,
    "M82 53 Q85 40 91 25 Q95 14 102 13 Q108 11 112 16 " + "L113 19 Q107 17 102 20 Q97 20 94 29 L87 49Z",
  );
  canvas.drawShape(
    0xff453f36,
    "M16 57 Q17 43 26 34 Q36 24 53 24 Q69 23 81 34 " +
      "Q92 41 91 53 Q85 50 80 54 Q76 59 79 64 " +
      "Q66 76 50 74 Q30 73 20 65 Q15 62 16 57Z",
  );
  canvas.drawShape(
    0xff8e6b48,
    "M19 54 Q22 40 33 33 Q44 26 55 27 Q71 26 82 39 " +
      "Q88 44 87 49 Q78 49 73 56 L72 63 " +
      "Q58 70 47 68 Q30 67 21 60Z",
  );
  canvas.drawShape(
    0xffb18b59,
    "M33 35 L43 29 L56 29 L65 38 L60 47 L44 49 L34 43Z " +
      "M25 42 L31 37 L31 44 L40 51 L36 60 L26 57 L21 53Z " +
      "M45 52 L60 50 L70 57 L68 62 Q55 67 46 65 L39 61Z " +
      "M60 30 Q74 32 83 42 L77 48 L68 51 L64 46 L70 37Z",
  );
  canvas.drawShape(
    0xffc3a375,
    "M40 35 L51 32 L59 37 L54 35 L44 37Z " +
      "M22 54 L27 57 L37 59 L36 63 L25 60Z " +
      "M41 64 Q55 69 69 63 L68 67 Q55 72 42 68Z",
  );
  canvas.drawShape(
    0xff464d3c,
    "M105 16 Q108 14 109 17 Q108 20 105 18Z " +
      "M109 21 L115 19 L114 21 L109 22Z " +
      "M93 29 L96 27 L96 30 L93 32Z M88 39 L92 36 L91 39 L88 41Z " +
      "M32 75 L35 72 L38 74 L36 77Z M76 74 L80 71 L81 74 L78 76Z",
  );
  canvas.drawShape(
    0xffd5c29a,
    "M40 83 L42 80 L44 81 L44 84Z M46 84 L47 81 L50 82 L49 85Z " +
      "M80 86 L82 83 L84 84 L84 87Z M86 86 L88 83 L90 84 L89 87Z",
  );
}

function pricklyPear(canvas: ArtCanvas): void {
  canvas.drawShape(0xff76755b, "M-10 0 Q-3 -5 7 -3 L13 0 Q6 3 -7 2Z " + "M-3 0 L-2 -14 L2 -15 L4 0Z");
  canvas.drawShape(
    0xff587552,
    "M-1 -11 Q-11 -7 -15 -15 Q-18 -26 -12 -27 " +
      "Q-7 -28 -4 -20 L-3 -33 Q-3 -41 3 -40 Q9 -39 8 -30 " +
      "L7 -24 Q13 -33 19 -30 Q24 -25 17 -18 L7 -13 " +
      "Q6 -6 -1 -11Z",
  );
  canvas.drawShape(
    0xff94a674,
    "M-13 -25 Q-8 -26 -7 -17 Q-11 -17 -13 -25Z " +
      "M0 -35 Q2 -40 5 -36 Q7 -30 3 -25 Q0 -26 0 -35Z " +
      "M10 -23 Q13 -30 18 -28 Q16 -24 10 -23Z",
  );
  canvas.drawShape(0xffce9a7e, "M-15 -25 Q-20 -29 -16 -32 Q-12 -32 -12 -27Z " + "M16 -30 Q17 -36 20 -35 Q24 -33 20 -29Z");
}

export const galapagosScenery: IslandScenery = {
  shallows: paintGalapagosShallows,
  ground: paintGalapagosLand,
  landmark: (canvas) => paintGalapagosTortoise(canvas),
};
