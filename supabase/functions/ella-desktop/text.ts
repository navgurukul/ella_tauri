/**
 * Small text helpers, as Ella Mobile's `text.ts` has them.
 */

/** Trims White_Space from both ends. Every White_Space character is a single UTF-16 unit. */
export function trim(value: string): string {
  let start = 0;
  let end = value.length;
  while (start < end && isWhitespace(value.charCodeAt(start))) start++;
  while (end > start && isWhitespace(value.charCodeAt(end - 1))) end--;
  return value.slice(start, end);
}

/** The words between runs of White_Space. */
export function splitWhitespace(value: string): string[] {
  const words: string[] = [];
  let start = -1;
  for (let i = 0; i < value.length; i++) {
    if (isWhitespace(value.charCodeAt(i))) {
      if (start >= 0) words.push(value.slice(start, i));
      start = -1;
    } else if (start < 0) {
      start = i;
    }
  }
  if (start >= 0) words.push(value.slice(start));
  return words;
}

/**
 * The field `key` of an object, and nothing for anything else: not an
 * array's element, nor a string's length.
 */
export function field(value: Json, key: string): Json | undefined {
  if (value === null || typeof value !== "object" || Array.isArray(value)) {
    return undefined;
  }
  return Object.hasOwn(value, key) ? value[key] : undefined;
}

/** A JSON value. */
export type Json = null | boolean | number | string | Json[] | {
  [key: string]: Json;
};

/** Whether `code` is in Unicode's White_Space set. */
function isWhitespace(code: number): boolean {
  return (code >= 0x09 && code <= 0x0d) || code === 0x20 || code === 0x85 ||
    code === 0xa0 || code === 0x1680 || (code >= 0x2000 && code <= 0x200a) ||
    code === 0x2028 || code === 0x2029 || code === 0x202f || code === 0x205f ||
    code === 0x3000;
}
