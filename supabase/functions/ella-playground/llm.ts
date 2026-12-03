/**
 * Asking DeepSeek, as ella-desktop does for the app: the same model, with
 * thinking off. Not streamed: the page shows a reply once it is written.
 */

import type { LlmConfig } from "./config.ts";
import type { ChatMessage } from "./prompts.ts";

/** How one request is asked, as the app asks it (see `playground.ts`). */
export interface Ask {
  maxTokens: number;
  temperature: number;
  /** DeepSeek's JSON mode, which the app's judges are asked in. */
  json: boolean;
}

/** The model's answer to `messages`. */
export type Chat = (messages: ChatMessage[], ask: Ask) => Promise<string>;

/** A request the page made that the playground cannot answer, with the status to say so. */
export class PlaygroundError extends Error {
  constructor(readonly status: number, message: string) {
    super(message);
    this.name = "PlaygroundError";
  }
}

/** Longer than any reply or judge takes: the app gives its own far less. */
const TIMEOUT_MS = 60_000;

export function deepSeek(config: LlmConfig, fetcher: typeof fetch = fetch): Chat {
  return async (messages, ask) => {
    if (config.apiKey === "") {
      throw new PlaygroundError(503, "The playground has no DeepSeek key set on the server.");
    }
    let response: Response;
    try {
      response = await fetcher(`${config.baseUrl.replace(/\/+$/, "")}/chat/completions`, {
        method: "POST",
        headers: {
          "content-type": "application/json",
          authorization: `Bearer ${config.apiKey}`,
        },
        body: JSON.stringify({
          model: config.model,
          messages,
          max_tokens: ask.maxTokens,
          temperature: ask.temperature,
          thinking: { type: "disabled" },
          ...(ask.json ? { response_format: { type: "json_object" } } : {}),
          stream: false,
        }),
        signal: AbortSignal.timeout(TIMEOUT_MS),
      });
    } catch {
      throw new PlaygroundError(502, "DeepSeek did not answer. Try again.");
    }
    if (!response.ok) {
      await response.body?.cancel();
      throw new PlaygroundError(
        502,
        response.status === 429
          ? "DeepSeek is too busy right now. Try again in a moment."
          : `DeepSeek refused the request (${response.status}).`,
      );
    }
    const body = await response.json().catch(() => null);
    const content = body?.choices?.[0]?.message?.content;
    if (typeof content !== "string") {
      throw new PlaygroundError(502, "DeepSeek's answer could not be read.");
    }
    return content;
  };
}
