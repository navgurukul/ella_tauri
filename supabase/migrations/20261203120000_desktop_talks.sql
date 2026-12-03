-- Desktop talks, for reviewers to read in the prompt playground's Transcripts
-- tab and judge how Ella's conversations go.
--
-- A laptop sends each talk once it is over (`POST /v1/talks` on the proxy,
-- under its install token): what was said, line by line, and what the talk
-- was: its kind, topic, level, step and skill, the skills it grew, and the
-- learner's first name and age. Sending it again replaces it. Nothing else
-- about the learner is here, and no recording.
--
-- Kept for 90 days from the talk's end, then deleted: whenever a talk
-- arrives, and by the reader's queries, which never return an older one.
--
-- Like the rest of the schema, only the proxy writes it: row level security is
-- on with no policies. Reviewers read it through `ella_desktop_reader`, which
-- may read this table and nothing else, and cannot log in until someone sets
-- its password (see the README, "Prompt playground").

create table ella_desktop.talks (
  install_id uuid not null references ella_desktop.installs (id) on delete cascade,
  -- The laptop's own id for the talk: unique on that laptop.
  session_id text not null,
  kind text not null check (kind in ('talk', 'lesson', 'chore', 'word', 'placement')),
  topic_id text not null,
  topic_label text not null,
  -- The CEFR code the talk was pitched at, the learner's step in it, and the
  -- progress key of the skill it aimed at or taught.
  level text,
  step smallint,
  skill text,
  learner_name text,
  learner_age smallint,
  app_version text,
  started_at timestamptz not null,
  ended_at timestamptz not null,
  -- [{"speaker": "ella" | "learner", "content": "...", "turn": 0}, ...]
  lines jsonb not null,
  -- [{"label": "Past time words", "count": 2}, ...]; null when unscored.
  skills_grown jsonb,
  received_at timestamptz not null default now(),
  primary key (install_id, session_id)
);

create index talks_by_end on ella_desktop.talks (ended_at desc);

alter table ella_desktop.talks enable row level security;

-- How long a talk is kept, from its end.
create function ella_desktop.talk_retention() returns interval
language sql immutable
as $$ select interval '90 days' $$;

-- Keeps one talk from `p_install`, replacing the one it sent before under the
-- same id, unless the install has already sent `p_per_day` talks today. Says
-- whether it was kept. Talks past their time are deleted on the way.
create function ella_desktop.keep_talk(
  p_install uuid,
  p_per_day integer,
  p_talk jsonb
) returns boolean
language plpgsql
as $$
declare
  v_today integer;
begin
  select count(*) into v_today
    from ella_desktop.talks
   where install_id = p_install
     and received_at >= date_trunc('day', now() at time zone 'utc') at time zone 'utc'
     and session_id <> p_talk->>'session_id';
  if v_today >= p_per_day then
    return false;
  end if;

  insert into ella_desktop.talks as t (
    install_id, session_id, kind, topic_id, topic_label, level, step, skill,
    learner_name, learner_age, app_version, started_at, ended_at, lines, skills_grown
  )
  values (
    p_install,
    p_talk->>'session_id',
    p_talk->>'kind',
    p_talk->>'topic_id',
    p_talk->>'topic_label',
    p_talk->>'level',
    (p_talk->>'step')::smallint,
    p_talk->>'skill',
    p_talk->>'learner_name',
    (p_talk->>'learner_age')::smallint,
    p_talk->>'app_version',
    (p_talk->>'started_at')::timestamptz,
    (p_talk->>'ended_at')::timestamptz,
    p_talk->'lines',
    nullif(p_talk->'skills_grown', 'null'::jsonb)
  )
  on conflict (install_id, session_id) do update set
    kind = excluded.kind,
    topic_id = excluded.topic_id,
    topic_label = excluded.topic_label,
    level = excluded.level,
    step = excluded.step,
    skill = excluded.skill,
    learner_name = excluded.learner_name,
    learner_age = excluded.learner_age,
    app_version = excluded.app_version,
    started_at = excluded.started_at,
    ended_at = excluded.ended_at,
    lines = excluded.lines,
    skills_grown = excluded.skills_grown,
    received_at = now();

  delete from ella_desktop.talks where ended_at < now() - ella_desktop.talk_retention();
  return true;
end;
$$;

revoke all on table ella_desktop.talks from public;
revoke all on function ella_desktop.talk_retention() from public;
revoke all on function ella_desktop.keep_talk(uuid, integer, jsonb) from public;

-- The reviewers' login: this table and nothing else, read only. It is made
-- without a password, so it cannot log in until one is set by hand.
do $$
begin
  if not exists (select 1 from pg_roles where rolname = 'ella_desktop_reader') then
    create role ella_desktop_reader nologin;
  end if;
end;
$$;
alter role ella_desktop_reader set default_transaction_read_only = on;
grant usage on schema ella_desktop to ella_desktop_reader;
grant select on ella_desktop.talks to ella_desktop_reader;
grant execute on function ella_desktop.talk_retention() to ella_desktop_reader;
-- Row level security is on with no policies, so the reader reads through one
-- that lets it see the talks still within their time.
create policy talks_reader on ella_desktop.talks
  for select to ella_desktop_reader
  using (ended_at >= now() - ella_desktop.talk_retention());

do $$
begin
  if exists (select 1 from pg_roles where rolname = 'anon') then
    revoke all on table ella_desktop.talks from anon, authenticated;
    revoke all on function ella_desktop.keep_talk(uuid, integer, jsonb) from anon, authenticated;
  end if;
end;
$$;
