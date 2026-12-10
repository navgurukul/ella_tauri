/**
 * Google Analytics for Ella Desktop (`POST /v1/analytics`): a laptop's
 * events, checked and passed to GA4's Measurement Protocol under the
 * function's own API secret, so no laptop holds it. The property is the one
 * Ella Mobile reports to, through a web data stream of its own: the events
 * and user properties carry the same names as Ella Mobile's
 * (`ella_mobile/app/lib/analytics/`), and `platform` is `desktop`.
 *
 * Only names and short values pass. Nothing a learner said, and no name.
 */

import { ApiError } from "./errors.ts";

export interface AnalyticsConfig {
  /** The web data stream's measurement id, `G-…`; empty when not set. */
  measurementId: string;
  /** The stream's Measurement Protocol API secret; empty when not set. */
  apiSecret: string;
  /** Where events go; GA4's own collect endpoint but in tests. */
  endpoint: string;
}

export const GA_ENDPOINT = "https://www.google-analytics.com/mp/collect";

/** GA4 takes at most 25 events in one request. */
export const MAX_EVENTS = 25;
const MAX_PARAMS = 25;
const MAX_PROPERTIES = 25;
const MAX_VALUE_CHARS = 100;
const MAX_PROPERTY_CHARS = 36;
/** GA4 drops events more than 72 hours old; a little less, to be safe. */
const MAX_AGE_MS = 71 * 60 * 60 * 1000;
/** A laptop clock a little ahead is let through, as now. */
const MAX_AHEAD_MS = 10 * 60 * 1000;

const NAME = /^[a-z][a-z0-9_]*$/;
const RESERVED = ["firebase_", "google_", "ga_"];
/** GA4's `client_id`: random digits and the first launch's seconds. */
const CLIENT_ID = /^[0-9]{6,20}\.[0-9]{6,12}$/;

export interface AnalyticsEvent {
  name: string;
  params: Record<string, string | number>;
  timestamp_micros: number;
}

export interface AnalyticsBatch {
  client_id: string;
  user_properties: Record<string, string>;
  events: AnalyticsEvent[];
}

const bad = (message: string) => new ApiError("bad_request", message);

function isName(name: unknown, longest: number): name is string {
  return (
    typeof name === "string" &&
    name.length <= longest &&
    NAME.test(name) &&
    !RESERVED.some((prefix) => name.startsWith(prefix))
  );
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/**
 * A laptop's batch, checked. A whole batch is refused for a broken shape; an
 * event too old for GA4 to take is left out, as is a parameter or property
 * that is not a name and a short text or a finite number.
 */
export function readAnalytics(body: unknown, now = Date.now()): AnalyticsBatch {
  if (!isObject(body)) throw bad("the body must be a JSON object");
  const clientId = body.client_id;
  if (typeof clientId !== "string" || !CLIENT_ID.test(clientId)) {
    throw bad("client_id must be GA4's <digits>.<seconds>");
  }
  if (!Array.isArray(body.events) || body.events.length === 0) {
    throw bad("events must be a non-empty array");
  }
  if (body.events.length > MAX_EVENTS) throw bad(`at most ${MAX_EVENTS} events at once`);

  const events: AnalyticsEvent[] = [];
  for (const event of body.events) {
    if (!isObject(event) || !isName(event.name, 40)) throw bad("an event needs a valid name");
    const at = event.at;
    if (typeof at !== "number" || !Number.isFinite(at)) throw bad("an event needs `at`, epoch ms");
    if (at < now - MAX_AGE_MS) continue;
    const params: Record<string, string | number> = {};
    if (event.params !== undefined) {
      if (!isObject(event.params)) throw bad("an event's params must be an object");
      for (const [key, value] of Object.entries(event.params).slice(0, MAX_PARAMS)) {
        if (!isName(key, 40)) continue;
        if (typeof value === "number" && Number.isFinite(value)) params[key] = value;
        else if (typeof value === "string") params[key] = value.slice(0, MAX_VALUE_CHARS);
      }
    }
    events.push({
      name: event.name,
      params,
      timestamp_micros: Math.round(Math.min(at, now + MAX_AHEAD_MS)) * 1000,
    });
  }

  const userProperties: Record<string, string> = {};
  if (body.user_properties !== undefined) {
    if (!isObject(body.user_properties)) throw bad("user_properties must be an object");
    for (const [key, value] of Object.entries(body.user_properties).slice(0, MAX_PROPERTIES)) {
      if (isName(key, 24) && typeof value === "string" && value !== "") {
        userProperties[key] = value.slice(0, MAX_PROPERTY_CHARS);
      }
    }
  }
  return { client_id: clientId, user_properties: userProperties, events };
}

/** The Measurement Protocol body for `batch`. */
export function measurementBody(batch: AnalyticsBatch): Record<string, unknown> {
  const userProperties = Object.fromEntries(
    Object.entries(batch.user_properties).map(([key, value]) => [key, { value }]),
  );
  return {
    client_id: batch.client_id,
    non_personalized_ads: true,
    user_properties: userProperties,
    events: batch.events.map(({ name, params, timestamp_micros }) => ({
      name,
      params,
      timestamp_micros,
    })),
  };
}

/** Sends `batch` to GA4. Throws when GA4 could not be reached or refused it. */
export async function forward(
  batch: AnalyticsBatch,
  config: AnalyticsConfig,
  fetcher: typeof fetch,
): Promise<void> {
  const url = new URL(config.endpoint);
  url.searchParams.set("measurement_id", config.measurementId);
  url.searchParams.set("api_secret", config.apiSecret);
  let response: Response;
  try {
    response = await fetcher(url.toString(), {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(measurementBody(batch)),
      signal: AbortSignal.timeout(10_000),
    });
  } catch {
    throw new ApiError("upstream", "Google Analytics could not be reached");
  }
  await response.body?.cancel();
  if (!response.ok) {
    throw new ApiError("upstream", `Google Analytics answered ${response.status}`);
  }
}
