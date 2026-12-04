/**
 * Everything the function reads from the environment at startup.
 *
 *   PLAYGROUND_PASSCODE    The one passcode every request carries, shared by
 *                          everyone who uses the page. Empty: every request
 *                          but /healthz is refused.
 *   DEEPSEEK_API_KEY       The desktop project's DeepSeek key, the one
 *                          ella-desktop answers the app with.
 *   DEEPSEEK_BASE_URL      DeepSeek's OpenAI-compatible API base. Default
 *                          `https://api.deepseek.com`.
 *   DEEPSEEK_MODEL         Default `deepseek-flash`, ella-desktop's, so the
 *                          playground hears what the app does.
 *   PLAYGROUND_READER_PASSWORD  The password of `ella_desktop_reader`, the
 *                          read-only login reviewers' transcripts are read
 *                          through (supabase/migrations/20261203120000_desktop_talks.sql).
 *                          Empty: transcripts are not set up.
 *   ELLA_DB_URL            Where the database is, as ella-desktop has it; its
 *                          own login is never used here. Falls back to
 *                          SUPABASE_DB_URL, which Supabase sets.
 *   PLAYGROUND_PER_MINUTE  Requests one address may make in a minute. Default 40.
 *   PLAYGROUND_PORT        Only for `deno task serve`: the local port.
 *
 * A value is trimmed, and an empty one counts as unset.
 */

export interface Config {
  passcode: string;
  llm: LlmConfig;
  perMinute: number;
  /** The database's address, for the reader's login; never used as it is. */
  databaseUrl: string;
  readerPassword: string;
}

export interface LlmConfig {
  baseUrl: string;
  apiKey: string;
  model: string;
}

export const DEFAULT_PER_MINUTE = 40;

export type Env = (key: string) => string | undefined;

export function configFromEnv(env: Env = (key) => Deno.env.get(key)): Config {
  const read = (key: string, fallback: string) => {
    const value = (env(key) ?? "").trim();
    return value === "" ? fallback : value;
  };
  const perMinute = Number(read("PLAYGROUND_PER_MINUTE", ""));
  return {
    passcode: read("PLAYGROUND_PASSCODE", ""),
    llm: {
      baseUrl: read("DEEPSEEK_BASE_URL", "https://api.deepseek.com"),
      apiKey: read("DEEPSEEK_API_KEY", ""),
      model: read("DEEPSEEK_MODEL", "deepseek-flash"),
    },
    perMinute: Number.isInteger(perMinute) && perMinute > 0 ? perMinute : DEFAULT_PER_MINUTE,
    databaseUrl: read("ELLA_DB_URL", "") || read("SUPABASE_DB_URL", ""),
    readerPassword: read("PLAYGROUND_READER_PASSWORD", ""),
  };
}
