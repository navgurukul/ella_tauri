-- News talk's story for each day, made once from that day's news for every
-- laptop (`supabase/functions/ella-desktop/daily_news.ts`): the headline, help
-- with it, and a telling for each level, as JSON. Ella Mobile's `daily_news`.
--
-- `story` is null while it is being made, since `claimed_at`; a day whose
-- making failed keeps `failed_at`, so it is tried again only a while later,
-- and laptops are told a recent day's story meanwhile.
--
-- Like the rest of the schema, only the proxy reads or writes it: row level
-- security is on with no policies.

create table ella_desktop.daily_news (
  day date primary key,
  story text,
  claimed_at timestamptz not null default now(),
  failed_at timestamptz
);

alter table ella_desktop.daily_news enable row level security;

revoke all on table ella_desktop.daily_news from public;

do $$
begin
  if exists (select 1 from pg_roles where rolname = 'anon') then
    revoke all on table ella_desktop.daily_news from anon, authenticated;
  end if;
end;
$$;
