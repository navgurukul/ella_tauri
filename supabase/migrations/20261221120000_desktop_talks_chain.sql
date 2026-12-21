-- Word chain's talks that turned to support go for review too, as kind
-- 'chain' (`talks.ts`, KINDS). Until this runs, the proxy refuses them with
-- 400, and the laptop sets each such talk aside rather than holding up the
-- ones after it.

alter table ella_desktop.talks drop constraint if exists talks_kind_check;
alter table ella_desktop.talks add constraint talks_kind_check
  check (kind in ('talk', 'lesson', 'chore', 'word', 'placement', 'news', 'guess', 'chain'));
