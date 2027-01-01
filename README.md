# Ella desktop

A usable Ella vertical slice built with Tauri 2, React/TypeScript, Rust,
SQLite, and local AI engines. In local mode, the primary speech recognizer is
Canary-180M-Flash Q8_0 running in-process through `transcribe.cpp`; Whisper small
remains an HTTP fallback.

Canary is batch speech recognition, not true streaming. Ella runs a lightweight
stop-time VAD and optimizes the interval from microphone stop to final transcript.

## Prerequisites

- Node.js/npm, stable Rust, CMake, and the normal Tauri 2 platform prerequisites.
- Local llama.cpp and Piper assets under an engine root.
- The Canary and Whisper model files installed by the checked-in manifest.
- On the Windows x86-64 build host, Visual Studio C++ Build Tools and a Vulkan
  SDK providing `glslc`; on target machines, a current GPU driver for optional
  Vulkan acceleration. The packaged native runtime tries the Vulkan module
  automatically and retains the CPU module when Vulkan is unavailable.

The default development engine root is `engines/` in this repository — a symlink
or a staged copy of a built engine tree (`bin/`, `models/`, `piper-venv/`). Set
`ELLA_ENGINE_ROOT` to use another location. If you already have the tree that
`ella_flutter` builds, point at it once:

```bash
ln -s /path/to/ella_flutter/ella_app/build/engines engines
```

## Install and validate the STT models

From the repository root:

```bash
npm install
npm run models:install
npm run models:validate
```

`models:install` downloads the pinned Canary Q8_0 GGUF plus Whisper small from
`tooling/models.json`; `models:validate` checks the files' sizes and Canary SHA-256.
Native startup additionally checks the GGUF header, architecture, English/16 kHz
capabilities, and session creation. Failures name the bad file and print a repair
command. The model can also be checked without starting Ella:

```bash
cargo run --release --manifest-path src-tauri/Cargo.toml --bin stt-benchmark -- \
  --audio bench/fixtures/jfk.wav --duration-ms 4214 --iterations 1 --warmup 0
```

## User interface

The UI implements the **Ella Desktop** design (Claude Design project
`d4c02bb0-7d53-42ff-8c5b-ea4750e899ee`, file `Ella Desktop.dc.html`). The
design's window chrome — title bar and traffic lights — is left to the OS.

- Tokens, type and geometry live in [`src/styles.css`](src/styles.css).
  Fonts are bundled under `public/assets/fonts` because the Tauri CSP is
  `font-src 'self'` — nothing is fetched from Google Fonts at runtime.
- Ella herself is drawn in CSS, not illustrated: see
  [`src/components/EllaMascot.tsx`](src/components/EllaMascot.tsx). The design
  draws her afresh for each placement, so each placement is a variant whose face
  is a block of custom properties on `.ella--{variant}`. She holds still, and
  so do the talk partners and every screen: each pose is a class the
  stylesheet draws, changed only when what she is doing changes. On the talk
  stage her ears lift while she listens, her eyes close into lines while she
  thinks, and her mouth opens into the design's "o" while she talks; a
  partner glances up to think and opens their mouth to talk. Nothing runs on
  a clock: see [Latency on laptops](#latency-on-laptops).
- Onboarding is the five-step flow — welcome, name, age, mic check, placement
  chat — in
  [`src/components/OnboardingFlow.tsx`](src/components/OnboardingFlow.tsx). The
  mic check and the placement chat open the real microphone. The profile can run
  the mic check again. The placement chat finds the learner's level: see
  [Levels](#levels-the-placement-chat-and-moving-on).
- Then the sidebar screens: **Home**, **Talk partners** and the **Profile**
  (from the name at the foot of the sidebar, which stays lit on the profile and
  the level map behind it), plus the conversation, its recap, and **Levels and
  badges**. A conversation and its recap hide the sidebar and fill the window;
  Space works the microphone.
- **Home** offers Ella Mobile's topics, from
  [`shared/topics.json`](shared/topics.json): the design's eleven and twelve for
  each level, of which a learner is offered those written for their level
  (`topics::offered`, which the browser preview mirrors in
  [`src/lib/topics.ts`](src/lib/topics.ts)). Today's talk leads, with four more
  under it. As on the phone, the order turns one place a day, so Home holds
  still through a day, and a topic just talked about drops to the back; the
  recap's "Tomorrow" is the talk Home will lead with then. A learner too young
  for the interview or the bargaining talk meets them last. "View all" opens
  **All topics**: every talk at their level, as a bento of Home's own cards,
  drawn at random but the same for the same list. A badge or a talk partner can
  open any topic, whatever level it is written for. Each topic also carries what
  the language model is told about it: the scene Ella plays, and the topic's
  name in her instructions where its title is the learner's ("family" for "My
  family"). The desktop's own seven topics from before keep their ids and their
  measured scenes.
- Talk partners are real where the backend is: Bippo's and Grumble's goals start
  the chores in `chores()` through `start_chore`, which plays the character and
  keeps the score. Dr Wobble's goal opens the doctor topic, and Zig's debate has
  no chore yet, so it shows as coming soon. Goals a learner is too young for are
  left out, mirroring `catalog_for`. The four partners are drawn in CSS, as the
  design draws them, and the recap and a badge's sheet reuse the same drawings.
- The **profile** is the design's: the learner's avatar standing on the card,
  their age and the day they joined; the day streak, talks done and time spoken; the settings; MY LEVEL
  with a track of all six levels; and the badges, those earned latest first and
  three to earn next. "Where to earn more" and MY LEVEL open **Levels and
  badges**: the path of levels with the anytime badges beneath it, and the
  picked one's page — its goal, its five steps and where each of their skills
  stands, and the badges filed under it. Where the design writes a CEFR code
  ("A2", "to B1"), the window writes the level's number, as Ella Mobile does.
- **Badges** are read off the learner's history, in
  [`src/lib/presentation.ts`](src/lib/presentation.ts) (`learnerBadges`): Hello,
  Ella (a placement chat finished), First talk, Bargainer (the stall price talked
  down, or the free bargaining talk finished), Deposit back (Grumble's refund
  goal met), the 3-, 7- and 30-day streaks, and 50 talks. Each is dated by the
  talk that first earned it, and a scene's badge counts the goes at it. A badge
  opens a sheet saying how it is going, what earns it and where; its mic opens
  that partner's scenes on Talk partners, or starts the talk that earns it.
  Only what can be counted is shown, as on Ella Mobile. The design's "Sold!",
  "Clear patient" and "Take a stand" are left out until something judges the
  pen's rubric, Dr Wobble has a scene with a goal, and Zig has a scene at all;
  its level-4 and mystery badges stand for scenes nobody has made yet. A scene
  can be played at any level, so nothing is locked: a badge sits at the level
  the design files it under, and a scene the learner is too young for leaves its
  badge out.
- Each learner on the laptop keeps their talks, progress and avatar in a SQLite
  database of their own (`profiles.rs`); the first keeps the `ella.sqlite3`
  every earlier release used. The profile edits them through `save_learner`.
  The avatar is one of Ella Mobile's six (Purple Pebble, Orange Capsule, Blue
  Gem, Pink Capsule, Green Orb and Teal Arch, drawn still from mobile's SVGs in
  `LearnerAvatar.tsx`), saved by its body's colour through
  `save_avatar_color`. A learner who chose purple, pink, orange or green for
  their own Ella before is the avatar of that colour, and one who never chose
  is given one at random, as on mobile. "Log out" (`log_out`) only signs out
  and deletes nothing. "Log in" (`log_in`) then greets a laptop's one learner
  by name and avatar, or opens "Who's talking today?" on a laptop with several
  (`switch_profile`), and brings back every talk, the streak and the badges; on
  a laptop nobody has used yet it asks for a name and goes straight in.
  "Let's start" after a log out, and "Add a learner", add somebody new
  (`new_profile`) and leave everyone saved as they were.
- Each learner has a **PIN**, four numbers chosen twice after their age
  (`set_pin`, [`pin.rs`](src-tauri/src/pin.rs)). Log in and the learner picker
  sign nobody in without it: the backend checks it against the salted hash in
  the learner's own file, before that file is opened, and after five wrong
  PINs in a row that learner waits 30 seconds. The name step cannot sign a
  learner with a PIN back in either. A learner from before PINs chooses one the
  next time they are in; Settings' "Change PIN" asks for the old one first; and
  a laptop with several learners opens on the picker with nobody signed in
  (`sign_out_on_shared_laptop`), while one with a single learner opens straight
  in. It keeps learners out of each other's talks in the app; the database
  files themselves are not encrypted.
- **Ella, as mentor**, shows a lesson she has ready, online or offline, in two
  places, as on Ella Mobile: Home's Today's talk becomes Today's lesson, on the skill it teaches
  with what she can honestly say about it, and the "Your mentor" card on Talk
  partners offers "Start the lesson" where it said "Nothing to fix yet". Once
  the learner has gone past a waiting lesson in a talk, every way into another
  talk (Home's topics, View all, a partner's goal, a badge, the recap's Try
  again) first shows "Let's have a chat first": Talk with Ella opens the
  lesson, Continue with the topic or partner they picked opens that, and
  closing it opens neither. See [Ella's lessons](#ellas-lessons).
- The design shows framing the Rust backend does not model yet — the badges'
  names and colours, the cast's names. All of it is resolved in
  [`src/lib/presentation.ts`](src/lib/presentation.ts), which derives what it can
  from `AppSnapshot` and marks the rest `PLACEHOLDER`. The streak, the week
  strip, talks, answers and time spoken, and every badge all come from
  `AppSnapshot.progress`, which the backend sums over the learner's whole
  history: its days, and every finished talk in the order they ended with the
  day each ended and whether it met a ledger goal. A day counts once the
  learner has answered on it. The home screen's weekly talk count includes
  every talk with an answer, on the day of its first answer; the profile's
  talks done and the badges count only talks finished with at least one
  answer. Time spoken is the length of each spoken answer, kept with it
  (`messages.spoken_ms`): the speech the VAD kept, or the whole recording of a
  streamed turn. Typed answers, and every answer from before Ella kept the
  length, have none, so until one is measured the profile shows "—" and Home
  shows answers spoken rather than a time nobody measured. When the backend
  grows a field, delete the constant and read the snapshot instead.

The intended window is 1440x900; the layout holds down to the 1240x740 minimum,
with the tallest mascots scaling down on short windows.

## Levels, the placement chat and moving on

The same curriculum and rules as Ella Mobile, run on the laptop. Learners never
see a CEFR code: the window shows a level's name ("Finding My Voice") and its
number on the ladder, 1 to 6.

- **The curriculum** is Ella Docs' six levels, A0 to C1, of five steps each —
  117 skills, word for word, with Ella Mobile's short labels. It lives in
  [`shared/curriculum.json`](shared/curriculum.json), which the backend
  ([`curriculum.rs`](src-tauri/crates/ella-prompts/src/curriculum.rs)) and the browser preview
  ([`src/lib/curriculum.ts`](src/lib/curriculum.ts)) both read. Everyone
  starts at Step 1 of A2 until a placement says otherwise.
- **The placement chat** replaces the one-question first talk. Ella climbs from
  easy questions (themselves) to harder ones (the past, an opinion and why,
  something imagined), and the chat ends by `progress::placement_ends`, as on
  the phone: never before the fifth answer, from the fifth when the model is
  ready and highly confident, from the ninth when it is fairly confident, and
  at the twelfth regardless. Its last turn is a goodbye and closes the session;
  the level is read while Ella says it, and the learner starts at Step 1 of it.
  A chat ended before it heard five answers — Skip, or End talk on one left
  open and picked up again from Home — places nobody. A learner who never had
  one — everybody upgrading from 0.1.7 — is offered it on the level map, even
  after moving on through talks. Once a learner stands anywhere above the
  start, a placement only ever moves them up.
- **Every talk quietly aims at one skill** of the learner's step, picked when it
  starts by the phone's priority (need, uncertainty, review due, curriculum
  order, variety, and a cooldown for the latest aims) and kept on the session.
  The cloud's model hears it as the phone's does, on the replies after the
  learner's second answer and every third from there ([Over the
  internet](#over-the-internet)). The laptop's model never does. Told it,
  Ella's 3B model asked about the skill instead of the topic: aimed at
  collocations ("make a decision, pay attention, take a risk"), the job
  interviewer brought those words into 14 of 15 questions, and aimed at the
  present perfect it said the skill's example, "I've lived here for 3 years",
  as its own. Without the aim, none of the same 30 replies did (see
  `ella_system_prompt`). The prompts pitch Ella's words at the learner's level
  instead of the old fixed A1, and a talk keeps the level it began at, so its
  instructions stay in llama.cpp's cached prefix even when another talk's
  assessment moves the learner on meanwhile. A free talk's instructions are
  the same for every talk on the topic at that level and can be kept on disk
  between talks: see [Latency on laptops](#latency-on-laptops).
- **Ending a talk scores it** (`assess_session`) on the skills of the step and
  the next. A demonstration the judge is at least 0.70 sure of raises that
  skill's mastery; a skill is owned at 0.75, shown in two talks on two topics.
  A step is done when its vocabulary and fluency skills are owned and its
  grammar skills have started to show; then the learner moves to the next step,
  or after Step 5 to Step 1 of the next level. If every skill left has missed
  twice running, the next step's skills join in. See
  [`progress.rs`](src-tauri/src/progress.rs).
- **Ella has a lesson ready** when a skill is stuck, or every two successful
  talks: see [Ella's lessons](#ellas-lessons).
- **A level's page** shows where each skill stands, as Ella Mobile's does (the
  final design, 2a, of "Ella Level Skills Options"). On the learner's own
  level, the steps behind them are short rows that open on their skills, and
  the steps ahead short rows that say when they open. The step they are on is
  a card of its skills, each with two circles, the talks it showed in, and
  where it stands (`progress::standing`): Done; Almost there, shown in a talk
  but not yet as passing asks; Practising, aimed at by a talk the learner spoke
  in; or Not started. The first circle fills once a skill shows in a talk, the
  second once it passes, and a hint says what it needs next. Other levels are
  rows too, done ones opening on their skills. Ella Mobile's card for the skill
  Ella is teaching is not here yet: her lessons are offered on Home and Talk
  partners.
- **The recap** (the Ella Desktop Recap design) follows every talk across the
  whole window: Ella cheering, or for a chore the talk partner with whether the
  goal was met, its badge and their last line; then Ella's notes — what went
  well, one fix the learner can hear said right, and the skills that grew — the
  streak with today counted, and tomorrow's topic. "Step complete!" or "Level
  up!" shows under the headline when a talk moved them on. It opens at once
  with what went well, read off the learner's words as the talk closed; the
  skills that grew, and any step or level finished, fill in once the model has
  scored the talk, and the fix once it has looked for one (see
  [Latency on laptops](#latency-on-laptops)). The app owns that
  question, so leaving early loses nothing: Home catches up, and a step or
  level finished meanwhile is celebrated in a toast. Home and the profile carry
  a MY LEVEL card, and both open the level map, as the recap's footer does.
  Meeting a ledger chore's goal earns its badge: Bargainer for the stall price,
  Deposit back for the refund.
- **Ella's notes** ([`notes.rs`](src-tauri/src/notes.rs)) need three answers
  and twelve words; a shorter talk says so at once. What went well is read off
  the learner's own words by rules (reasons given, the past told, questions
  asked, politeness, full sentences), so it holds with or without a model. The
  fix is the model's correction of the answers, compared word by word with what
  was said, so the phrase quoted is always the learner's own. A change that
  only writes the same words another way is not a fix: "every day" for
  "everyday", "favorite" for "favourite", "there" for "their", "two" for "to"
  or "25", "I am" for "I'm". The answers were heard, not written, so their
  spelling is the speech recognizer's, and such a fix showed the learner their
  own words twice. It is kept with
  the assessment; a correction that cannot be read leaves the notes without a
  fix rather than failing the talk, and "Nothing to fix" is only said when a
  model looked. A ledger chore's recap is read off its ledger (`ChoreRecap`),
  which is also what earns the Bargainer badge now: the stall price talked
  down, or the free bargaining talk finished. Deposit back is earned the same
  way, by Grumble's refund goal met.

Assessments are worked out once and kept on the talk (`sessions.assessment`):
the scores in one transaction with the skills and the level they change, then
the one fix, which counts towards nothing, filled in, so asking again is
instant and counts nothing twice. A model whose answer cannot be read is an
error the summary offers to retry, never a talk that silently counts for
nothing. Without a model (demo mode, the browser preview) the placement runs to
five answers and places at A2, and talks are kept unscored.

**Asking a 3B model to judge.** The phone asks a much larger model, and three
of its prompts had to change to work with Qwen2.5-3B. Each was measured against
the model on sample transcripts, and the prompts' doc comments keep the numbers:

- *Has the placement heard enough?* This is asked after each exchange from the
  fourth, on its own thread while the reply is played. The next answer reads
  the verdict, so it judges the answers before that one. The phone's model
  judges the latest answer too, but only because it writes the verdict in the
  same reply; here that would put a model call in front of every turn. The chat
  still ends between the fifth answer and the twelfth, and the level is read
  off all of them. It is sent as an aside
  after the chat under the chat's own system prompt, so llama.cpp answers it
  from the slot's cached prefix: about 100 prompt tokens and half a second on
  an M-series Mac, where a prompt of its own would evaluate the whole chat
  again, and the next turn's cache would go with it.
- *Which level?* The phone's reply template shows `"level":"A2"`, and the 3B
  model copied it: every sample came back A2, from single words to fluent. With
  a placeholder in the template, and only the learner's answers to read, the
  samples came back A1, A2, B2, B2 — in order, and at most one level out. The
  phone's "when the sample is very short, do not guess high" is enforced by
  counting instead (`progress::level_ceiling`). Answers averaging under three
  words stay at A0, under five at A1, and under seven at A2.
- *Which skills did the talk show?* Asked for scores alone, the model marked
  six skills of eight at 0.9 for a talk of "yes", "samosa" and "good. I like".
  So it now has to quote the learner's own words for every skill it claims, and
  a claim counts only if they really said it, with one skill per quote. For
  that talk it now claims nothing.
- *What is the one fix?* Asked for the one mistake and its correction, the model
  "fixed" "600 is too much" into "600 is too high", and "yes" into "Did you eat
  anything today?". Asked to rewrite every answer changing as little as it can,
  it left fluent, casual and bargaining talks word for word, and found "it
  have", "we plays", "is best player" and "I go to market". It still swaps a
  right word for another now and then: "give it for 350" came back as "give it
  to 350", "their house" as "the house", "one small stall" as "a small stall".
  So a change is only shown when a grammar fix makes it: a word put in its
  right form ("go" to "went", "me" to "I", "buyed" to "bought"), or small
  words only added or only dropped (`notes::fixes_grammar`). A JSON schema pins
  the answer to one line per answer; without it the model sometimes wrote each
  answer twice, as given and corrected. Asked for praise, it described the
  topic instead ("went to market"), and picking from a numbered list it chose
  the same two for every talk — which is why what went well is rules, not the
  model.

To run the whole flow against a real model, start llama-server with Ella's
model and run the ignored end-to-end test:

```bash
ELLA_LLM_BASE_URL=http://127.0.0.1:39091/v1 \
cargo test --manifest-path src-tauri/Cargo.toml --lib live_model -- --ignored --nocapture
```

A test build leaves the cloud alone unless asked: add `ELLA_CLOUD=on` to run
the same flow against the model over the internet
([Over the internet](#over-the-internet)).

## Ella's lessons

Ella is the learner's mentor, as on Ella Mobile: she keeps count of how their
talks go and, when it is time, has a short lesson ready on one skill. The rules
are the phone's (`lesson.ts`), in [`lesson.rs`](src-tauri/src/lesson.rs):

- **A skill is stuck** when two talks in a row aimed at it and it showed in
  neither (`progress::stuck_skill`). Of the skills a talk could aim at, the
  one still to pass that has missed most is the lesson's: something to improve.
- **Otherwise, after two successful talks** since the last lesson taken,
  whether they went well or not, the lesson is on the skill a talk would aim at
  next, and Ella opens on what grew in those talks, never on the skill she is
  about to teach; when nothing grew, she praises nothing. That skill is kept
  with the talk that made the lesson ready (`sessions.lesson_skill`), so the
  lesson teaches what Home named, until it passes.
- A **successful** talk is one its assessment counted (`sessions.counted`): not
  a placement, long enough for Ella's notes, and scored. Chores count. A
  lesson is taken once it counts itself, which starts the count again, and a
  lesson whose skill did not show leaves its misses at none rather than one
  more: it was taught, not gone past. Talks finished before lessons existed
  were counted once by the same measure, so a learner who has been talking to
  Ella finds one ready at once; none of them makes it overdue.
- **Overdue**: each talk keeps whether a lesson was waiting when it began
  (`sessions.lesson_ready`). A successful one that began with one waiting means
  the learner went past it, and the window asks them to talk to Ella first.
- **Online or offline** (`TutorEngine::teaches_lessons`): whenever a model
  answers. A ready lesson waits only when neither the cloud nor the laptop's
  llama-server answers, and a talk had meanwhile does not go past it.

**The lesson** is a talk on today's topic, kind `lesson`, aimed at the lesson's
skill (`start_lesson`). Ella teaches it the way the phone's does (Ella Prompt
v8): she says the skill in plain words with an example, praises each good use
by quoting it and saying why it works, leads a slip back with questions rather
than the answer, has the learner spot the pattern, livens up two one-word
answers with a booster, and ends on what they say they learned
([`lesson_prompt.rs`](src-tauri/crates/ella-prompts/src/lesson_prompt.rs)).
Grammar, vocabulary and fluency are each taught their own way. Every count is
the app's, never the model's: a note just before the learner's latest answer
says what this reply must do — the pattern check after the second good use,
the offer to wrap up with the third, the rule again at every fourth answer.
Until the thirtieth answer her prompt decides when the lesson ends, by its own
order or when the learner wants to wrap up after the offer; a lesson that goes
that far has its ending from the twenty-eighth answer and her goodbye by the
thirtieth, as on Ella Mobile (#787). It was the eighth, which cut most of the
phone's lessons off mid-teaching.

**On the laptop**, without the internet, Ella's Qwen2.5-3B teaches the same
lesson in smaller pieces (`laptop_*` in
[`lesson_prompt.rs`](src-tauri/crates/ella-prompts/src/lesson_prompt.rs)). Told the
cloud's lesson, it taught badly: on 2026-10-13 it marked 6 of 24 answers,
praised a "Yes." as a good use, invented the learner's last talk and asked the
same three questions four replies running; on 2026-10-14 testers' lessons that
fell to it when the cloud dropped stuck at the seventh answer, the model
writing a mark and nothing else. So on the laptop:

- The app says the opening (the skill, its example and the topic's first
  question), the question that begins the ending, and the goodbye, at once.
- The model is told instructions a third as long, and a note just before the
  learner's latest answer asks it to judge that answer first, against the
  skill's own example. A grammar holds its reply to a mark and then words, so
  it can never be a mark alone, and an answer of a word or two can only be
  marked a miss.
- Where the answer's words show the skill's form, the app reads the mark
  itself ([`skill_forms.rs`](src-tauri/crates/ella-prompts/src/skill_forms.rs)): have and a past
  participle for the present perfect, if and will for the first conditional,
  the skill's own words for "Contrast words", about half of the A0–B1 skills.
- The app says what the mark means: a short praise for a use, or the skill and
  its example for a miss. The model writes one warm sentence about what the
  learner said and one new question; its own praise, talk about their English,
  the learner's answer said back and a question asked before are taken out.

In five scripted lessons (`live_laptop_teaches_five_lessons`, against
llama-server on a CPU), its marks agreed with a teacher's on 33 and 34 of 35
answers, against 24 to 29 when the model judged every one, and no miss was
said back. On the slowest tester's laptop (18 prompt tokens a second read, 6.7
written) a reply would take about 11 s. The laptop's own lesson keeps its short
script: its ending from the sixth answer and its goodbye by the eighth. A
lesson the cloud opened is the cloud's to its end (`opened_by_cloud`): a reply
the laptop writes because the cloud failed carries on teaching, with the
laptop's instructions, and keeps to the cloud's ending at the twenty-eighth
answer. A reply with nothing left to say is never an error: the app says
something instead.

The phone's model answers a lesson's turn in JSON, its judgement of the answer
first. Here a reply is spoken while it is written, so her judgement comes first
as a mark in square brackets, `[USED]` or `[NOT USED]`, and her goodbye ends
with `[BYE]`; Piper never reads a bracketed mark and the screen never shows
one. Her judgement is kept with the answer (`messages.skill_used`), and each of
her earlier lines carries it back to the model, so she goes on marking. A
goodbye she marks closes the lesson whenever it comes, as Ella Mobile's puts
Finish in the mic's place.

**Its opening is the cloud model's own**, unlike a talk's, so it is written
before it is asked for: while Home shows the lesson, the cloud writes it
(`prepare_lesson`), and "Start the lesson" says it at once. The laptop's lesson
instructions are evaluated and kept on its model the way a talk's are, and on
the laptop alone the app says the laptop's own opening at once
(`lesson_prompt::laptop_opening`). Measured through the cloud on 2026-10-13, three lessons
(grammar on a stuck skill, vocabulary after two good talks, fluency after two
where nothing grew) each opened in 1.3-1.7 s and replied in 0.9-2.0 s, and
each closed on its goodbye at the seventh or eighth answer.

## Word builder

Home's daily card, under Today's talk, as on Ella Mobile ("WORD BUILDER · 2
MIN" over the word, the words it revises, and how far the learner is through
their level's words): a short, warm talk on one new word, then up to three
earlier ones again. Ella Mobile's `words.ts` and `word_cards.ts` rule for rule
in [`words.rs`](src-tauri/src/words.rs) and
[`word_cards.rs`](src-tauri/src/word_cards.rs), with Mobile's six lists of a
hundred words, one for each level (A0 to C1), in
[`shared/words.json`](shared/words.json). It was Word of the day; its talks
keep that topic id.

- **The talk.** Ella says hello and today's word, gives its first clue and
  asks what they think it means; a wrong guess, or none, gets the second clue
  once. Her next line says what it means, with an example unless they knew it,
  and asks the first of the word's three questions; after its answer she asks
  one short question of her own, then the other two, the last for a sentence
  of their own. A learner who does not know gets an example to follow, an
  answer she could not make out is asked again, and either a second time she
  moves on. A talk kept before words had clues goes on as it began, asking
  whether they know the word.
- **Revising.** After the last answer, when earlier words are due, the talk
  goes on to them: "Now, two words from before. Do you remember busy? What
  does it mean?" Each answer is judged as the new word's meaning is, and Ella
  says what the word means, with an example and "We'll try it again tomorrow."
  for one not known yet. A word joins these the day after its talk; not known
  brings it back the next day, known in three days, and once it has been known
  on two different days it is learned and comes back in seven. At most three a
  day, the ones due longest first. The talk closes after the last of them
  ("Great revising, Aarav!"), or after the new word when none is due. The card
  in the talk shows the word being revised ("REVISE · 1 OF 2") over the row of
  today's words.
- **Progress.** Home's card, My words (a ring of the level's words learned and
  being learned, and the words learned) and the recap's Today's words (new,
  known, back tomorrow, and the level's bar with what this talk made learned)
  all count from the word talks alone: each keeps its word, the words it
  revised and what the learner made of each, on `sessions.word_talk`. A word a
  level's list has since dropped stays the learner's once had, so progress
  never drops when a list changes. Mobile's more words a day is not on the
  laptop.
- **The word.** Each learner goes through their list in order, a new word on
  each day they play it: the same word all day, a word they never answered
  waits for them, and after the last they start again with the one they had
  longest ago. The card leaves Home once today's has been played.
- **Only the cloud's model, never the laptop's.** Which word, which question
  and every line around Ella's words are the app's. Online, the cloud's model
  judges whether they knew the word and writes her few words on each answer, in
  JSON, with the phone's own prompts word for word
  ([`word_prompt.rs`](src-tauri/src/infrastructure/word_prompt.rs)), but that
  the app, not a phone, writes down what they say. Offline, or when the cloud
  gives no answer in time, she says the phone's fixed lines instead ("You used
  brave!", or "Thank you!"), at once. The laptop's model is never asked, not
  even for the recap's fix, which only the cloud looks for: a word talk leaves
  its slots, warm-ups and errands exactly as they were, so the talk after it is
  as quick as it would have been. A concern the model hears gets the phone's
  fixed line on where to find help, and the content filter works as in any
  talk.
- **It counts for the streak alone**, as on the phone: never scored, it moves
  nobody on, is no talk for the badges or This week's talks (its answers and
  time spoken still count), does not count towards
  Ella's lessons, never makes one overdue (and her "let's have a chat first"
  does not stop it), and never changes the topics Home offers.

Measured through the cloud on 2026-10-26 (`live_cloud_teaches_word_of_the_day`,
three talks at A1, A2 and B2), the model's part of a turn took 1.37 s at the
median and 2.54 s at most, over 15 turns; a turn on fixed lines takes
milliseconds. Its reply is read whole before Piper starts on it, a sentence at
a time. Word of the day's turns are kept in `latency.jsonl` with `talk: "word"`
and its recaps with `kind: "word"`, and both reports keep them apart from the
talks' latency (`telemetry:report` shows them as their own `word` rows, and the
weekly report counts them outside its KPIs).

## News talk

Home's second daily card, beside Today's word, as on Ella Mobile ("SPACE NEWS ·
4 MIN" over the day's headline): Ella reads one short story from the day's news,
told for the learner's level, and asks three questions about it, one about the
story, one for what they think and one about their own life. Ella Mobile's
`news.ts` rule for rule in [`news.rs`](src-tauri/src/news.rs).

- **The story is the proxy's.** `GET /v1/news` on Ella Desktop's proxy
  ([`daily_news.ts`](supabase/functions/ella-desktop/daily_news.ts)) makes it
  once a day, India's news and the world's by turns, from the feeds Ella Mobile
  reads: the model picks one calm item and writes a headline, help with it, and
  four tellings, for A2, B1, B2 and C1, each with its three questions. It is kept
  in `ella_desktop.daily_news`. The first laptop of a day has it made in the
  background and hears the newest story of the last three days meanwhile, or
  one of Ella's own.
- **The laptop checks every line.** The laptop asks for it without making Home
  wait (`CloudLlm::day_news`), keeps it, and asks again after an hour (ten
  minutes for a story that is not the day's own). Before Home offers it, every
  line is held to the laptop's own content filter, a sentence at a time, and to
  the proxy's off-limits words (`news::checked`); a story that fails is not
  offered. Offline, before the first story comes, below A2, and once the learner
  has talked about the news today, Home has no news card.
- **The talk.** Ella reads the story and asks her first question. Each answer
  gets her few words, then the next question; after the third, she thanks them
  and the talk closes. A learner who does not know gets an example to follow,
  an answer she could not make out is asked again, and either a second time she
  moves on. One who did not follow the story hears it put more simply, once. One
  who asks what a word means hears it explained ("What is the meaning of
  inaugurated?", "Metro ka matlab kya hai?"), and the question again. The talk's
  card shows the headline, and Meaning opens it said simply, its hard words and,
  with Translate, its Hindi.
- **Only the cloud's model, never the laptop's**, as for Word of the day: its
  three prompts are the phone's word for word
  ([`news_prompt.rs`](src-tauri/src/infrastructure/news_prompt.rs)), and without
  an answer in time Ella says her own lines ("Thank you!", the headline put
  simply, the headline's own help with a word).
- **It counts for the streak alone**, as Word of the day does. Its talks are
  kept with `kind = 'news'` and where they are in `news_talk`.

## Run the complete local voice POC

macOS development host:

```bash
cd /path/to/ella_tauri
npm run local
```

Or keep sidecar logs in a separate terminal:

```bash
# Terminal 1
npm run engines:local

# Terminal 2
npm run desktop:dev:local
```

`desktop:dev` is the UI-only launch: it leaves `ELLA_ENGINE_MODE` unset, so the
app runs the demo engine and **has no speech recognition** — the desktop webview
does not provide the Web Speech API, so voice turns can only fail with
"native speech recognition is not enabled in demo mode". Use
`desktop:dev:local` (or `npm run local`, which starts the engines too) whenever
you need to speak to Ella. The mode is no longer surfaced in the UI — read it
back from `ELLA_ENGINE_MODE` or the startup log.

Windows x86-64 development host (PowerShell):

```powershell
cd C:\path\to\ella_tauri
npm install
npm run models:install
npm run models:validate
.\scripts\run-local-poc.ps1 -EngineRoot C:\path\to\ella_tauri\engines
```

The native voice route is:

```text
WebAudio PCM -> stop-time energy VAD -> SpeechToTextEngine
                                      -> Canary/transcribe.cpp (primary)
                                      -> Whisper HTTP (fallback)
             -> streamed llama.cpp -> Piper (per sentence) -> WebView playback
```

`SpeechToTextEngine` and `SttRouter` keep the STT boundary independent of the
Canary adapter, so a future Parakeet streaming adapter does not change the
application or UI contracts.

Piper runs a sentence behind the language model rather than after it. Whole
sentences leave the token stream as they complete and are synthesized on a
worker thread, so Piper's time overlaps the model's instead of following it —
about 300 ms off a turn. None of it is heard until the whole reply is written
and the turn saved: released sentence by sentence as the model wrote them, Ella
started talking sooner still, but the text then arrived in pieces, and a reply
that gains words cannot be centred without the words being read jumping as
each piece lands. Once the turn is saved, though, the sentences already
synthesized go to the window at once and the rest follow as Piper finishes
them, rather than all of them waiting for the last one. The first carries the
whole reply's text (`SpeechStreamEvent.reply`), so the window shows all of it,
centred, the moment she starts, and the turn that arrives a moment later puts
the same words in the conversation (`TurnResult.streamed_segments` says it is
already playing). Ella's opening streams from the start, because its text is on
screen from the moment the conversation opens, so there is nothing to stage —
`speak_opening` is a separate command from `start_session` so the screen
appears before Piper is asked for anything.

A turn that could be thrown away is safe either way: a ledger chore may
regenerate its reply when the character breaks its own limit, and the audio is
only reused when it says exactly what the reply says. A reply said differently
from what Piper read is said afresh, sentence by sentence in the same way, and
Piper stops reading the one that was dropped. Nothing the learner hears is ever
retracted.

The reply carries word timings, so the word being spoken is highlighted and the
words ahead of it are dimmed. `infrastructure/speech_timing.rs` estimates them
from syllables, characters and punctuation, anchored to the sentence's exact
duration and to the leading and trailing silence measured off the PCM. Fitted
and measured against real Piper phoneme alignments: onset error mean ~70 ms, p90
~160 ms, roughly three quarters of words inside 100 ms. The words stay an
estimate even though Piper's own sound timings reach the window (below): the
standalone binary reports none, and espeak merges words ("in the" becomes one
phoneme group) in about 8% of sentences, which leaves no safe positional mapping
back to the text. The highlight reads the audio clock at each word's start and
end, a few times a second, rather than on every frame.

### Piper's own timings

The resident daemon
([`piper_daemon.py`](src-tauri/src/infrastructure/piper_daemon.py)) loads the
voice with its sampled token durations marked as a second graph output — the
one change `piper.patch_voice_with_alignment` makes, done to the model's bytes
in memory, so it needs neither the 68 MB `onnx` package nor a patched copy of
the voice, and works for any Piper voice. The NavGurukul voice's session loads
in the same ~0.7 s as before, plus ~35 ms to read and patch the model; a voice
the patch cannot read loads as it always did, without timings. Every response
then carries each token's `[symbol, samples]` — sounds, stress marks, word
spaces, Piper's blanks and the sentence's `^`/`$` — and only if they add up to
every sample of the audio. `phoneme_spans` in `speech_timing.rs` turns them into
`PhonemeSpan`s, on every streamed sentence (`phonemes`) and on the whole reply
for replay (`speech_phonemes`).

The window used to move Ella's mouth with them, sound by sound, as Ella Mobile
does. It no longer does: a mouth redrawn every frame while she talked ran on
the same CPU as Piper reading the rest of the reply, and on a talk's first line
as the model evaluating its instructions. Her mouth opens into the design's "o"
while she talks, as it always did for a voice with no timings.

Running a live check needs piper-tts and a voice:

```bash
ELLA_PIPER_PYTHON=<python with piper-tts 1.8> ELLA_PIPER_VOICE=<voice.onnx> \
cargo test --manifest-path src-tauri/Cargo.toml --lib live_piper -- --ignored --nocapture
```

Environment overrides:

- `ELLA_ENGINE_ROOT`
- `ELLA_LLM_BASE_URL`
- `ELLA_STT_ENGINE` (`canary` or `windows`; defaults to `canary` everywhere, with Windows Speech Recognition as the fallback on Windows; `windows` makes it the primary with Canary as the fallback)
- `ELLA_PIPER_BINARY` and `ELLA_PIPER_VOICE`
- `ELLA_PIPER_DAEMON=0`, which starts Piper afresh for every line, as Windows
  did before it stayed resident
- `ELLA_LLAMA_THREADS`, llama.cpp's threads when Ella starts the server; one
  per physical performance core by default
- `ELLA_LLM_SLOT_DIR`, where a llama-server someone else started with
  `--slot-save-path` keeps its saved slots, so Ella can use them too; the
  development scripts start theirs with `engines/models/llm-slots` and set it
- `ELLA_CANARY_MODEL`, `ELLA_STT_THREADS`, `ELLA_CANARY_VERIFY_SHA256`
- `ELLA_CLOUD=off`, which keeps the laptop to its own language model even when
  it is online (and benches it: `chore-bench` uses the cloud otherwise);
  `ELLA_CLOUD_URL`, another proxy than Ella Desktop's; and
  `ELLA_CLOUD_TOKEN_FILE`: see [Over the internet](#over-the-internet)

## Timing telemetry

Every native turn writes one JSON line with `event: "ella_turn_latency"` and a
correlation ID. Voice lines contain audio input/after-VAD duration, VAD, STT,
Canary mel/encode/decode, STT engine/backend/fallback, LLM TTFT/completion, Piper
first-audio/completion, when Ella started speaking (`speech_ms`: her first
sentence handed to the window, or the total for a reply the window plays whole),
total latency, and success/error status. The WebView also logs
`ella_voice_playback_ready` after audio reaches the browser playback path.

A turn's line with `schema_version` 2 also says enough to tell a slow computer
from slow code:

- the talk: `session_id`, `talk` (`free`, `chore` or `placement`), `topic`,
  `level`, `turn` and `talk_over`, and the answer's and reply's length in words
  (never the words themselves)
- `stt_pieces`: each piece of the answer, sent while the learner spoke
  (`background`) or after (`tail`), with its audio, the engine that heard it,
  its time, how long it queued behind another piece for Canary, Canary's
  attempts, and when it was done on the turn's clock (`done_ms`, below zero
  while they were still speaking). The window sends the audio every half
  second; a piece goes once 6 s has built up, or as soon as the learner
  pauses for 600 ms after at least a second of speech (`cut: "pause"`), so
  that what is left when they stop is mostly that pause, which the VAD skips
- `llm_runs`: each generation (`reply`, or a `rewrite`), with the prompt tokens
  and how many the server evaluated rather than took from its cache, its own
  time for them, the tokens written and the time for those, how long the
  request waited for the talk's warm-up, and any errand that had the model
- `warm_up`, on the first reply after a talk opened: how long getting its
  instructions into the slot took, what was restored from a kept slot and what
  was evaluated
- `notes`, what happened to the reply on the way (`flagged`,
  `repeated_question`, `repeat_dropped`, `ledger_break`, `audio_ahead_dropped`,
  `aim_told` and the like, `talk_left` from the upload queue for a turn of a
  talk left unfinished, and `answer_trimmed` for a spoken answer over 800
  characters, kept to its last whole sentence that fits rather than refused;
  the mic asks the learner to wrap up 45 s after it first hears them), and
  `tts_path`: `overlapped`, `on_clock` or `failed`
- `machine`, on Windows: on AC or battery, battery saver, the power mode, the
  CPU's clock and the limit it is held to, how busy the CPU was and how much of
  that was Ella (this process, llama-server, Piper), and the memory free
- `failed_at`, for a turn that failed: the last stage it reached

Every assessment worked out writes one line with `event: "ella_assessment"`:
how long after the talk closed it was asked for (`since_close_ms`), when what
the talk counted was kept and on its way to the recap (`scored_ms`), when all
of it was (`total_ms`), and for each judge (`score`, `correct`, `place`) how
long it waited for the model and then had it, how often it gave way to a talk,
the tokens of its instructions restored and the prompt tokens it read, the
tokens it wrote, whether its answer was stopped early, and for one that failed
why (`error`: the proxy's refusal, a timeout, the local server's error, but
never the answer itself, which may quote the learner), and the `machine` as
for a turn. A judge that failed hands the recap to the next model, so the
recap's own `status` still says `ok`; `telemetry:report` counts the failed
judges by reason.

Every line names the build that wrote it (`app_version`) and the launch
(`launch_id`). Each launch writes an `ella_launch` line, with the operating
system, CPU, cores and memory, and an `ella_engine` line once the model is up,
with llama.cpp's build and threads, the model's size, the speech-to-text
engines and how long the launch took to get there.

The launch also says which copy of Ella it is (`install`): the installer that
made it (`nsis`, `msi`, `app`), the kind of place it runs from (`per_user`,
`per_machine`, `applications`, `disk_image`, `source`), and `also_at`, where
another copy sits. Never a path, which holds the user's name. On Windows the
NSIS installer installs for the user and the MSI for the machine; each updates
only itself and both write the same app data, so two copies taking turns
otherwise read as one. `previous_version` is the version the launch before
ran, when it was another: an update that went through, one that went back, or
two copies taking turns. `ella_engine` adds `llama_expected`, the llama.cpp
release the build was made for (`ELLA_LLAMA_TAG` in the release workflow), so
an engine folder an update did not finish replacing shows.

The updater, which runs in the window, writes an `ella_update` line at each
step (`step`): `up_to_date`, `found` or `check_failed` once a launch, then
`downloaded` or `download_failed` with the bytes that arrived, then on a Mac
`installed`, or on Windows `installing` (`via` the toast's `restart` or the
window's `close`) or `install_failed`, with the `version` on offer, how long
the step took and, for a failure, why.

The lines are kept in `telemetry/latency.jsonl` in the app's data folder, on
every laptop. `npm run telemetry:report -- <path>` prints each day's medians and
95th percentiles, including when Ella started speaking ("speaks"); a log from
before `speech_ms` counts its total there. A day that ran two builds is split
by build, and builds that say why get a summary of it: how fast the model read
and wrote, how often replies were rewritten or said on the clock, how many
first replies were cold, how Canary kept up, and how the computer was powered
and how busy it was with other things. `--turns` also prints every turn, talk
by talk. A talk's first turn is the one that waits for the talk's instructions
to be evaluated, and shows it in its `llm_ttft_ms`. The recaps follow, by day:
when the skills were on screen ("scored") and when all of it was. Launches
are marked when another copy is installed or the llama-server is another
build's, and the updater's steps and version changes follow as a timeline.
The report reads a file saved through PowerShell's `>`, which is UTF-16.

### Weekly latency report

Once a week the team gets one report across every laptop that sent: the
latency KPIs, volume and errors, against the week before. The events go
from the laptops to a private repository, `navgurukul/ella-telemetry`, never
to this public one, and the scripts that make the report live here.

1. **Upload.** An installed copy of Ella sends its batches itself, through
   the relay ([The upload queue](#the-upload-queue-on-by-default)). By
   hand, for a laptop that does not send: each tester names their laptop once (`lab-win-hp-02`,
   `akshat-m1pro`: never a learner's name) and, every week before Monday
   11:00 IST, makes a batch of their whole `latency.jsonl`, renamed
   `<label>.jsonl`, and uploads it to that repository's `inbox/` on GitHub
   (Add file → Upload files):

   ```bash
   npm run telemetry:sanitize -- akshat-m1pro.jsonl --batch-out out/
   ```

   The policy is applied on the laptop, so nothing it does not allow leaves
   (see [The telemetry policy and batches](#the-telemetry-policy-and-batches)).
   The file only grows, and the whole of it goes every time: nothing is
   counted twice. The `stt-failures` recordings and `ella.sqlite3` never go,
   nor does the raw `latency.jsonl`: whatever is uploaded to `inbox/` stays
   in that repository's Git history, even after ingest removes it.
2. **Ingest**, on each upload, checks each batch as strictly as the policy
   says and takes in the events of those that pass, each with its batch's
   `install_id`, that are not already under `data/`, to a new
   `data/<week>/<ingest>.jsonl`, and records every file it saw in the batch
   record, a new `ledger/<ingest>.jsonl` (see
   [Collection health](#collection-health)):

   ```bash
   npm run telemetry:repo -- ingest --repo ../ella-telemetry
   ```

   A batch that breaks the policy (a field, a value, a count, a key twice,
   a hash that does not match) is refused whole, named with its problems,
   and none of its events are taken in. Every file leaves `inbox/`; a
   refused one goes to `.refused/` in the checkout that ran ingest, never
   committed, and the batch record keeps only its hash, size and problems.
3. **Report**, Mondays after 11:00 IST, once the week's batches are in:

   ```bash
   npm run telemetry:repo -- report --repo ../ella-telemetry
   ```

   It reports the last whole week, Monday to Sunday in IST, and commits
   `reports/<week>.md` and `.json`. The Markdown, its "Collection" section
   included, goes to the team as an issue, "Latency report <week>".

Steps 2 and 3 are run by hand, from a checkout of this repository beside one
of `navgurukul/ella-telemetry`; no workflow runs them yet. See
[Running the telemetry repository](#running-the-telemetry-repository), and
that repository's `OPERATIONS.md`.

The report's latency is over the voice turns that succeeded, P50/P95/P99
(nearest rank, as `telemetry:report` counts): the wait, from the learner
stopping to Ella starting to speak (`speech_ms`), and the total, each also
split by who answered, the laptop or the cloud; then speech to text, the
model's first token and completion, Piper's first audio, the recap, and the
cold start from launch to the engine being ready. Volume: turns, talks,
launches, laptops, the builds that ran; the system error rate, with "didn't
hear you" (`NO_SPEECH_DETECTED`) counted apart as the no-speech rate; errors
by stage and code; how much the cloud answered and how often it failed; STT
fallbacks; recaps and failed judges.

A flag (▲) is a reason to look at the events, not a measured regression: a
P50 or P95 at least 15% **and** 200 ms slower than the week before, with 30 or
more turns in both weeks, or a system error rate 2 points higher. The report
also says when the mix moved (the cloud's share by more than 20 points, or
the build most turns ran) and how many of last week's events came after last
week's report. Claiming a change still takes the raw samples and a test. The
JSON's keys stay put; a change to what they mean bumps `report_version`
(2: laptops are counted by `install_id`, and batches are read; 3: the
`collection` section, from the batch record; 4: the `analytics` key and
section, [Analytics V1](#analytics-v1), every key of 3 as it was).

Either script also reads a laptop's own file, to see a week locally:

```bash
npm run telemetry:weekly -- "$HOME/Library/Application Support/org.navgurukul.ella.desktop/telemetry/latency.jsonl" --week 2026-W42
```

`npm run test:telemetry` tests both, the policy, the collection health and
the analytics.

#### Analytics V1

Since `report_version` 4 the weekly report also carries Analytics V1
(`scripts/telemetry-analytics.py`): how Ella was used, how talks ended, how
fast and how reliably it ran, and on what. There is no command of its own:
`telemetry:weekly`, and `telemetry:repo report` that runs it, write it, under
one `analytics` key last in the JSON and a section of its own, "Analytics
V1", after "Collection" in the Markdown. Every key of `report_version` 3,
and every line of the Markdown above the new section, is as it was.

It reads only: the same events, each put through the
[telemetry policy](#the-telemetry-policy-and-batches) again, so a laptop's
own `latency.jsonl` is counted as it would leave the laptop; never the
queue, nothing sent, no file written but the report. It adds no event and
no field to the telemetry.

Every metric says how it was come by (`status`):

- `direct`: a field the telemetry holds, counted or measured as it is;
- `derived`: worked out from such fields by a rule the script states (talks
  from turns, days from times, rates, splits);
- `historically_limited`: derived, but builds or data from before some
  change cannot show it all, so it is a floor, not the whole;
- `unavailable`: the telemetry cannot say it. It has no value and a note
  saying why, and the Markdown says "unavailable", never 0.

The sections:

- **Usage**: installs, and those first seen this week (a floor: a laptop
  that ran Ella before it sent shows as new); launches; turns and talks by
  talk type (`free`, `lesson`, `placement`, `word`; `unknown` for builds
  from before turns named it); turns per talk; recaps; the IST days each
  install had a turn. An install is a laptop's copy of Ella, never a person.
- **Talk lifecycle**: the week's talks, judged on every event of each read,
  of any week. A talk ends as the queue holds it until: a turn with
  `talk_over`, or its recap (the queue's 30-minute check is no end). It is
  `completed` (an end, no note), `left` (noted `talk_left`, no end),
  `resumed` (the note, then an end) or `unresolved` (neither). Left and
  resumed are floors, as builds from before `talk_left` never note one. The
  completion and left rates are given only over talks wholly of builds at
  or after `TALK_LEFT_SINCE`, 0.1.28, the first release known to send
  `talk_left` (a build of 0.1.27 may or may not have it). Until laptops run
  0.1.28 those rates are over 0 talks; `None` would make them unavailable.
- **Latency**: the Latency table's own rules (voice turns that succeeded,
  Word of the day left out), as a count with P50, P75 and P95, and `of`, the
  rows it was taken over, so a timing a build does not keep shows as fewer
  measured. Nothing is guessed: the wait is `speech_ms` alone, where the
  Latency table above takes an old log's total for it. Also the talk's
  warm-up, cold start where Ella started its own model server
  (`cold_start_ms_started`) beside the table's own, and the updater by step.
  Fewer than 30 measurements (`sufficient: false`) are shown in the
  Markdown as too few, their percentiles kept in the JSON only.
- **Reliability**: what the app's events say (no speech counted apart from
  system errors, as above; a fallback, or the cloud found down, is no
  error; recaps whose talk's turns never came, a sign for collection, never
  a lifecycle talk); and what reading left out. Collection is the report's
  own "Collection" section, the one record of it: the analytics'
  `reliability.collection` is only a pointer to it, `reported_in:
  "collection"`, never a second copy.
- **Platform and version**: installs by OS family, architecture, CPU class,
  RAM band and install place, as their newest launch line from before
  their last event of the week says; installs and turns by version; and
  the wait of turns the laptop answered, by each. Only classes are shown,
  never the OS build, the CPU model or the memory as written.

No group of fewer than 3 installs is shown by itself: its installs or turns
are counted together as `small groups`, so the whole still adds up. A
group's wait is shown only with 3 installs and 30 turns or more. When just
one group would be left to `small groups`, it could be told from the rest
(`x86_64: 3, small groups: 1` names the one ARM laptop), so the whole
breakdown is folded. This changes only what is shown; every observation is
still counted.

Nothing in it names an install, a talk or a launch, or holds what a learner
said or what Ella was told. The same events and the same generation time give
the same report, in whatever order the events are read.

To see every section with something in it, without real data:
`npm run telemetry:synthetic` makes six made-up laptops' batches, takes them
in and reports 2026-W02 with the same tools, all of it marked synthetic (see
`scripts/fixtures/telemetry-synthetic/README.md`); the tests expect the same
report.

Read it with its limits: a talk that spans two weeks counts in each; a
group shown needs a fleet bigger than the 4 laptops of 2026-W45, all of them
running from source; and the recap's total has a long tail (P75 of minutes)
that is the field as recorded, not yet explained.

#### Collection health

Ingest keeps a record of every batch file it sees, apart from the events:
`ledger/<ingest>.jsonl`, a new file each ingest, written after its events
(an ingest cut short in between is taken in again whole, its events once).
A valid batch's line holds its envelope, how many of its events were new,
and its outcome:

- `new`: the first time this batch is seen;
- `duplicate`: the same `batch_id` again, a retry, or a batch the app
  remade from the same lines after losing its outbox; its events go through
  the same `event_id` check and are stored once;
- `manual`: a laptop's file (`batch_seq` 0), never in sequence;
- `seq_conflict`: an install's `batch_seq` already given to another batch,
  which the queue never does. Its events are valid and taken in all the
  same, and the report flags it.

A refused file leaves only its hash, its size and its problems, which name
fields, never values (a field the policy does not name is "a field").

`npm run telemetry:health -- ledger/ [--week 2026-W44] [--json]` reads the
record, and the weekly report shows the same as its "Collection" section
(`report_version` 3; without `--ledger` it says there is no record). A batch
counts in the IST week it was **received**, not the week of its events. It
counts batch files by outcome and refused files by problem; installs
reporting, and those silent this week that sent in the 28 days before; the
events received and new; what the laptops dropped, by reason, and the log
resets (a manual batch measures neither, and is shown as not measured); what
the policy left behind; the time from a batch's last event to its receipt,
its tries, its oldest queued event and the backlog left; and the builds.

Each install's seqs run 1, 2, 3...: a missing one is a gap, pending while
the batch that showed it came less than 7 days ago, and then taken as lost,
flagged in the week its wait ran out. A gap the late batch fills is closed.
Each install's `dropped_total` and `log_resets_total` never go back, and a
batch's counts are its totals less those of the seq before.

A flag (▲) is a reason to look, as for latency: a refused file; a seq
conflict; a gap taken as lost; dropped events above 1% of the events
received in the app's batches (a manual batch measures no drops, so its
events are not counted against them); any field the policy has no rule for
(the app writes something new), counted by the values dropped, since which
fields they were never leaves the laptop; totals that went back or counts that do not add up; a clock the app
marked `clock_suspect`, or a batch whose last event is more than a day after
it was received. Installs are named by the first 8 hex of their
`install_id` only.

#### Running the telemetry repository

`navgurukul/ella-telemetry` (private) holds the data and reports, and no
code: `inbox/` for batches as they arrive, `data/`, `ledger/` and `reports/`.
`scripts/telemetry-repo.py` runs ingest and the weekly report against a
checkout of it, with the scripts beside it:

```bash
npm run telemetry:repo -- ingest --repo ../ella-telemetry
npm run telemetry:repo -- pull --repo ../ella-telemetry    # from the relay, below
npm run telemetry:repo -- report --repo ../ella-telemetry [--week 2026-W44]
npm run telemetry:repo -- health --repo ../ella-telemetry [--week 2026-W44]
```

The telemetry repository's `TOOLS_REF` names the ella_tauri commit its data
is processed with. `ingest` and `report` run only from a checkout of exactly
that commit, with `scripts/` unchanged, and each commit they make names it;
the report records it as `tools_ref`. `health` only warns.

Each run takes a lock in the checkout, needs it clean, pulls
(`--ff-only`), makes one commit and pushes it. A push refused because the
branch moved on is never forced: the run drops its own commit, pulls and
runs again, so no batch is recorded `new` twice. A run that fails leaves the
checkout as it found it. Every file leaves `inbox/` in the ingest's commit, a
refused one into `.refused/` in the checkout, never committed; a file
committed to `inbox/` stays in Git history after it leaves the tree. Its
`OPERATIONS.md` says how to run it day to day.

#### The telemetry relay

An installed copy of Ella (or any laptop set to `ELLA_TELEMETRY_SEND=1`)
sends its batches to the `ella-telemetry` Edge Function in the Supabase project *Ella
Desktop* ([`supabase/functions/ella-telemetry`](supabase/functions/ella-telemetry)),
apart from the chat proxy so neither can take the other down. It stores each
batch once in the project's private Storage bucket `telemetry`, as
`incoming/<batch_id>.jsonl`, with the project's secret key, which Supabase
gives every function and no laptop ever holds; no bucket policy is needed,
and none may open it to anyone else.

- **Its own tokens.** A laptop asks `POST /v1/installs` once for a telemetry
  token, kept only as its SHA-256 in `ella_desktop.telemetry_installs` and
  revocable one laptop at a time. It is not the chat proxy's install token,
  and opens nothing there, nor that one anything here; sending does not
  depend on `ELLA_CLOUD`.
- **Whole batches only.** `POST /v1/batches/<batch_id>` takes
  `application/x-ndjson` of at most 1,000,000 bytes, the bucket's own limit
  (a batch is made at about 256 KB). It checks that the envelope is an
  app's, its id is the path's and the hash of its body and events, and its
  event lines are JSON objects as many as it says; whether each event keeps
  the policy is ingest's to say, so a second copy of the policy cannot drift
  from it. A batch stored already answers 200 `duplicate`; nothing is ever
  overwritten.
- **Refused only when certain.** A laptop puts a batch aside for good only on
  400 or 413 with `"error":"bad_batch"`: its own bytes are wrong, and would
  be refused again. Anything else — a `policy_version` not taken yet
  (`ELLA_TELEMETRY_POLICY_VERSIONS`), a limit, Storage down, any answer that
  is not the relay's own JSON — keeps the batch to send again. Each refusal
  is counted by its reason in `ella_desktop.telemetry_refusals`, nothing of
  the batch kept; `ELLA_TELEMETRY_REFUSE=off` turns refusals into "try
  later" while the relay is suspected of refusing good batches.
- **Limits of its own.** 300 batches and 64 MB per install a day, 30,000 and
  3 GB across every install, new installs per address as the proxy has
  them (`ELLA_TELEMETRY_LIMITS`); the chat proxy's limits and spend cap are
  untouched. Its log lines have an outcome, a size and the token's row, never
  a batch's `install_id`, its events or the caller's address.
- **Pulled, then deleted.** `telemetry:repo pull` asks the relay's pull routes,
  which reach `telemetry/incoming/` and nothing else, with the maintainers'
  `ELLA_TELEMETRY_PULL_TOKEN`. It downloads what waits to a temporary folder
  outside the checkout, takes it in as `ingest` does (a refused batch into
  `.refused/`), pushes the commit, and only then deletes those batches at the
  relay: a pull cut short leaves them there, and the next takes them again as
  `duplicate`.

It is deployed from this repository, its tables with the proxy's:

```bash
supabase db push --linked          # supabase/migrations/
supabase functions deploy ella-telemetry --project-ref xoeydvvslyvslvpaajmi --no-verify-jwt --use-api
cd supabase/functions/ella-telemetry && deno task test
```

The pull token is made and kept by the maintainers, set as a function secret
and never written anywhere else:

```bash
read -s T && supabase secrets set --project-ref xoeydvvslyvslvpaajmi ELLA_TELEMETRY_PULL_TOKEN="$T"; unset T
```

#### The telemetry policy and batches

[`scripts/telemetry-fields.json`](scripts/telemetry-fields.json) is the
policy (version 2): every field that may leave a laptop has a rule, and a
field without one stays behind. Timings and counts must be numbers; the
words the app picks itself (`status`, `failed_at`, `notes`) must be short
lowercase tokens; engine and model names, versions and llama.cpp builds keep
their own forms; `cpu` and `os` must be printable ASCII and at most
100 characters; `power_mode` is one of Windows' four or `other`. A value that
breaks its rule leaves as `other`, a number not at all, and each is counted.

No free text leaves. An error leaves as its code: `NO_SPEECH_DETECTED`; the
kind of failure the app names before its own words (`engine`, `database`,
`io`, `engine_request`, `engine_response`); else `other`. Why the cloud went
down leaves as `could_not_connect`, `http_503`, `proxy_cap` and the like,
since a proxy's refusal carries its own words. The proxy's host leaves as
`default` or `custom`, never the host. The launch and talk IDs are hashed,
and only when they are text: one that is not (the app always writes text)
does not leave, and is counted as a value replaced. `topic`, `level` and
`interaction_id` stay behind.

What leaves, leaves as a **batch**: one JSONL file whose first line, the
envelope (`ella_batch`), says what is in it, and whose other lines are the
events, oldest first. Its `batch_id` is a hash of the envelope's body and
of the events' bytes, so a batch sent again is the same batch, and one
changed on the way is refused. The body counts the events and talks, the
values replaced and fields with no rule, and, from the app, what the queue
lost: events dropped and why (`queue_full`, `unreadable_line`,
`write_failed`), and logs found reset. When a batch was sent, how many tries
it took and how old its oldest event was are filled in each time it is sent.

- **`install_id`** is 16 hex from the operating system's random generator, made
  once and kept in `telemetry/upload/state.json` in the same write as the
  upload cursor and `batch_seq`, so the three are lost, or kept, together;
  never from a host name, a user name, a path or the cloud's install token.
  A state file lost or unreadable starts a new install. A manual batch's is
  a hash of its laptop's label.
- **`batch_seq`** counts an install's batches from 1, given when a batch is
  made (the last acknowledged + 1). A retry, or a restart, sends the same
  batch with the same number; it moves on only once a batch is
  acknowledged. So the same `batch_id` twice is a duplicate, two for one
  number a fault, and a gap a batch that never came. A manual batch, made
  with `--batch-out`, is 0, and is not counted in sequence.

[`scripts/telemetry-vectors.json`](scripts/telemetry-vectors.json) holds what
any implementation of the policy must do, event by event: the scripts', and
the app's (`src-tauri/src/telemetry_policy.rs`, which builds the policy file
in and is tested against the vectors). The one difference: the app leaves
out, and counts (`policy_excluded_count`), an event with no `launch_id` as
text, from a build before 2026-10-07; `--batch-out` sends those by hand.

#### The upload queue (on by default)

The app batches its own log (`src-tauri/src/telemetry_queue.rs`), and an
installed copy of Ella sends the batches without being asked. What runs is
decided in one place, [`telemetry_switch.rs`](src-tauri/src/telemetry_switch.rs),
by the first of these that holds:

1. **`TELEMETRY_ENABLED = false`** in that file: no telemetry at all, no log
   and no queue, whatever the environment says. It is `true`; setting it to
   `false` is the one change that turns telemetry off in a build.
2. **`ELLA_TELEMETRY_SEND=1`** sends the batches over HTTPS to the telemetry
   relay ([The telemetry relay](#the-telemetry-relay)), from where
   `telemetry:repo pull` takes them in. The laptop asks the relay for its own
   telemetry token once and keeps it in `telemetry/send-token` (readable by
   the user only); it is not the cloud's install token, and `ELLA_CLOUD` does
   not change it. `ELLA_TELEMETRY_URL` names another relay, for a test.
3. **`ELLA_TELEMETRY_EXPORT=1`** writes them to
   `telemetry/export/<batch_id>.jsonl` beside the log instead. A tester hands
   those files over, and they go in with `--validate --data`; delete them
   once they're handed over. Nothing is sent over a network.
4. **`ELLA_TELEMETRY_SEND=0`** keeps them on the laptop: the log is written,
   nothing is sent or exported. For a developer or tester whose runs should
   stay out of the fleet's data.
5. **A release build** (an installed copy) sends them, as `SEND=1` does: the
   default.
6. **A development build** (`npm run tauri dev`) keeps them, as `SEND=0`
   does: a developer's runs reach the relay only with `SEND=1`.

Any other value of either variable counts as unset. With `SEND=1` and
`EXPORT=1`, `SEND` wins and nothing is exported. What each event holds, and
what of it may leave, is the same whichever way it goes. A laptop that
updates to a sending build sends only what it logs from then on: the queue
starts at the end of the log it finds. The queue runs on a thread of its own, never in a talk's way: a request to
the relay waits at most 10 s to connect and 30 s in all.

- **Only finished talks, when sending.** Sending, a talk's turns leave
  once it has ended: a turn saying so, or its recap. The turns of a talk not
  yet ended are copied to `upload/held/<generation>.jsonl` and wait there,
  and the cursor goes past them, so the talks after it are not held up.
  Once the talk's end is written, its held turns go in the next batch with
  the rest of it. A talk with no end and no turn for 12 hours was left: the
  learner went elsewhere, or the app was closed, force-quit or crashed. Its
  turns then go, at the next look (the next launch, if the app was closed),
  each with the note `talk_left`, so the team can tell a talk left from one
  finished without anything new about the learner; `notes` already takes
  the token, so `policy_version` stays. A talk taken up again after that is
  held again until its end, and its new turns go without the note. Each
  held generation is named by the state that keeps it, as the batch being
  sent is, so a crash holds the same turns again. An export holds nothing,
  as before; turns held while sending go with the first export after.
- **Where it starts.** A new install starts at the end of `latency.jsonl`:
  what was in the log before the queue first ran stays on the laptop.
- **State.** `telemetry/upload/state.json` holds the `install_id`, the
  cursor (how far into the log the queue has read), the last `batch_seq`
  acknowledged, the batch being sent, and the counts of what was dropped.
  It's written atomically (temporary file, flush, rename). The batch being
  sent is frozen in `upload/outbox/`, so a retry, or a restart, sends the
  same bytes. A state file that can't be read is kept as
  `state.json.corrupt-<time>`, and the laptop starts again as a new install.
- **When.** The queue looks at launch, after a recap, when the cloud comes
  back, and every 30 minutes, but only once no turn has started or ended
  for 120 s. A batch is due once 3 talks are over (recapped, ended, or
  quiet for 30 minutes), the oldest event waiting is 3 days old, or 256 KB
  waits. The two are kept apart: a 2-minute pause in a talk lets the queue
  look, but only those 30 minutes, or the talk's end, count it as over.
  Once a batch is due, the rest of the log follows, 256 KB a batch: an
  export's takes the turns of a talk still open with it, without it being
  counted as over; a send's holds them.
- **Thresholds** are fixed in the app (`Config::default()`); there is no
  setting or environment variable for them. Tests give the queue shorter
  ones directly.
- **Retries.** A batch that couldn't be written or sent waits 1 minute,
  doubling to 6 hours, a fifth either way. A wait longer than twice that
  means the clock was put back since; the batch is tried at once. A batch
  leaves the outbox only once the relay answers that it stored it (201
  `stored`), or had already (200 `duplicate`, a try whose answer was lost).
  No answer, a timeout, any 5xx, a limit, a `policy_version` not taken yet,
  a page that is not the relay's (a school Wi-Fi's sign-in), or a redirect
  keeps it, to send the same bytes again. So does a token the relay refuses
  (401): no new one is asked for, so that a revoked token stays revoked.
- **Drops.** Past 32 MB or 180 days of waiting, held turns and the log
  together, the oldest are dropped (`queue_full`). A line that isn't an event is `unreadable_line`. An event
  the log couldn't take is `write_failed` (and see below). A log found replaced or cut is read again from its start
  and counted (`log_resets`); the store keeps each `event_id` once. The
  totals are never reset: a batch carries what was lost since the last one
  acknowledged, and the totals.
- **A batch lost from the outbox** (deleted, or not whole) is made again
  from the same lines of the log, and the held turns it took, and nothing is
  counted lost. Only when those lines are gone too (the log replaced or
  cut, or the cap past them) are its events counted, as `write_failed`; so
  are held turns whose file is lost.
- **A refused batch**, one the relay answers 400 or 413 `bad_batch` (its
  own bytes are wrong), is put aside in `upload/refused/` (the newest 10
  kept), its number goes to the next batch, and its drops come with that
  one, as do the held turns it took; its events are not counted as dropped,
  since the relay counts its refusals. Export never refuses.
- **Two copies of Ella** share the log; `upload/upload.lock` lets one queue
  work at a time.

## Latency on laptops

Most of the laptops Ella runs on have no GPU llama.cpp can use, so the model
runs on the CPU and a turn is mostly the model. Measured on an M1 Pro held to
four CPU threads — a classroom laptop is slower — a free talk's turn evaluates
20-95 new prompt tokens and writes 12-26, and a chore's evaluates 62-152. The
talk's instructions, which every turn of it shares, are 1,068-1,196 tokens,
evaluated once when the talk opens, and its first reply waits for them.

- **Piper stays running on every platform.** The macOS bundle's Python runs
  `piper_daemon.py`. The Windows bundle's standalone `piper.exe` is started once
  with `--json-input`, keeps the voice loaded, and answers each JSON line by
  writing that line's WAV; the WAV is read once the file is as long as its own
  header says, because `piper.exe` names it before it closes it. Before, Windows
  started `piper.exe` and loaded the voice for every line Ella said, after the
  model had finished writing, and a reply got no overlap with the model: on the
  M1 Pro a one-shot Piper took 0.9-1.2 s for a reply a resident one says in
  0.12 s. A Piper that cannot run resident, or leaves a line unanswered for
  20 s, is set aside for the session, and every line starts Piper afresh, as
  before.
- **Nothing on screen moves.** Ella, the talk partners and every screen hold
  still: no keyframes or transitions in the stylesheet, no Web Animations, no
  animation frames. Before, the window ran Ella's body loops, her blinking,
  grinning and eyes that followed the pointer, a lip-synced mouth redrawn every
  frame while she talked, a partner's face redrawn every frame for as long as
  their talk was open, and confetti on the recap, all on the CPU the model,
  Canary and Piper were using. The talk screen also re-rendered for every block
  of microphone audio, about 23 times a second, to keep a level nothing on
  screen showed; it now keeps the level only for the "speak up" nudge, without
  a render. The word highlight wakes at word boundaries instead of every frame.
- **The llama.cpp build is pinned** (`ELLA_LLAMA_TAG` in
  [`release.yml`](.github/workflows/release.yml)). Every release used to ship
  whatever llama.cpp was newest that day: b11317 in 0.1.9, b11321 in 0.1.11,
  b11403 in 0.1.12, b11405 in 0.1.13. A kept talk's file name carries the
  server's build (below), so every update threw away every kept talk, and the
  first reply of each topic waited for its whole instructions again. On the
  Windows test laptop the first reply took 0.9 s on 0.1.11 and 21-26 s on
  0.1.12. The three builds ran the same on the CPU, with Ella's flags and four
  threads on an M4: 125-131 prompt tokens a second over a talk's instructions,
  134-137 on `llama-bench`'s pp256 and 35 written. Bump the pin on purpose, and
  expect one slow first reply per topic after that update.
- **Ella starts talking once the reply is written and saved**, not once its
  last sentence is synthesized (see above). On the M1 Pro that is 5 ms after
  the model's last token instead of 95-130 ms; on a laptop, with a slower Piper,
  it is more.
- **Threads.** llama.cpp gets one thread per physical performance core. It had
  every logical core but two, which is six threads on a four-core laptop with
  hyper-threading; on the M1 Pro's CPU, spreading from its six performance cores
  onto the two efficiency cores cut decode from 47 to 34 tokens a second. The
  daemon's Piper uses two threads that sleep between sentences: onnxruntime's
  default, a spinning thread per core, cost the model 12% of its decode speed
  while Piper worked beside it, for 30 ms less per sentence.
- **A talk's instructions are kept on disk.** A free talk's are the same for
  every talk on the topic at the learner's level. A chore's are the
  same for every talk of it at that level, and the placement chat's for the
  learner, because everything that moves between turns is in the turn's note.
  The first talk of each evaluates them and has llama-server save the slot
  (`--slot-save-path`, in `models/llm-slots`, the six most recent at 23-45 MB
  each). Every later one, after a restart too, restores them in milliseconds and
  evaluates only its opening. (The timings below were measured when a free
  talk's aim still came after its topic's words and was evaluated with the
  opening.) On the M1 Pro's CPU a talk on a topic
  done before warmed up in 1.7 s instead of 10 s, and its first reply, answered
  at once, came in 1.3 s instead of 10.2 s. A talk's replies wait for its
  warm-up rather than slip in between its requests, so a slot is never saved with
  a conversation in it, and a slot's file name carries the model file, its size
  and date, and the server's build, so it is only ever restored into the model
  and server that made it.
- **A talk goes first** (`ModelQueue`). llama-server answers one request at a
  time, and the recap's scoring and fix (or a placement's level) used to go to
  it the moment a talk ended. A learner who went straight on to another talk had
  its warm-up queued behind them, and a judge could land between the warm-up and
  the first reply and take the talk's instructions out of the slot, so the
  first reply evaluated them again. Now everything a learner is not waiting on
  is an errand: it runs only while no talk is open (a talk is open until it is
  finished, or 3 minutes after its last request), reads its prompt in pieces of
  about 400 characters, streams its answer, and gives way at the next piece
  when a talk wants the model, carrying on once the talk is over. Pieces,
  because llama-server reads a request's whole prompt before it looks at
  anything else: on the M1's CPU a request cancelled 2 s into a 1,400-token
  prompt held the next one for 10.6 s, and the same prompt read in pieces held
  it for 0.4 s; a dropped stream frees it in 0.4 s too. A smaller server batch
  would have done the same for every request at a cost of 5-10% of prompt speed.
  On a llama-server held to one CPU thread, about a classroom laptop
  (31 prompt tokens a second, 16 written), a chore opened 3 s into the last
  talk's scoring and answered 8 s later had its first token after 38 s instead
  of 67 s the first time, which is its own 1,139 tokens of instructions, and
  after 2.9 s instead of 90 s the second, when it restored them: in the 90 s,
  the fix had run between the chore's warm-up and its first answer, and the
  answer evaluated 1,226 of its 1,230 prompt tokens.
- **Home's talk is got ready ahead.** Whenever the window reads Home (after
  onboarding saves the learner, a log in, or a talk), the engine is asked to get
  the talk it offers first ready: the placement chat for a learner who has not
  talked yet, else "Today's talk", the first topic, at their level. It is an
  errand like the scoring, after it in line, so it runs while the learner looks
  at Home or the recap, is dropped the moment a talk opens, and costs a look at
  a file once that topic's instructions are kept. On the one-thread server it
  was ready 41 s after it was asked for, and the talk then restored 1,092
  tokens in 15 ms and had its first answer's first token after 1.2 s, against
  a 39 s wait for the warm-up of a first talk on a topic.
- **The recap fills in as soon as it can.** It used to wait for the scoring and
  then the correction, each reading its prompt from nothing, after Ella had
  finished her goodbye; nothing but the streak showed until both were done.
  Measured on the M4 held to one thread, which reads a prompt at about 40
  tokens a second as the Windows test laptop does, over three scripted talks of
  six answers: everything came 27-33 s after the recap opened. Now:
  - The talk's own last turn starts the assessment, while Ella still says
    goodbye, as the placement chat already did.
  - What went well is read off the words as the talk closes and comes with its
    summary, so it shows at once. The skills, and any step or level finished,
    come as soon as the talk is scored and kept (`assess_session`'s `scored`
    channel); the fix after them.
  - The scoring and the correction hold the model between them
    (`ModelQueue::hold`): getting Home's talk ready had taken it for a piece
    in between.
  - Each judge's instructions are kept like a talk's (`ella-judge-*.bin`,
    6-15 MB, three of them, counted apart from the talks' six so they never
    push one out): read once and kept, then restored in a few milliseconds,
    369 tokens of the scoring's and 160 of the correction's. Only what follows
    them is read in pieces, since a piece shorter than what the slot holds
    would throw the rest away. They are got ready ahead too, after Home's
    talk (`Errand::PrepareRecap`): once a step, while the learner reads the
    recap that moved them on, and the placement's before the placement chat.
  - The correction is read only as far as it decides the fix
    (`notes::fix_settled`): a word to change in an answer whose earlier
    answers are all in cannot be beaten by any line after it, so the rest of
    the answer is dropped. Its tokens are a second or more each on a laptop.

  The skills now show 8-13 s after the recap opens and the fix 13-17 s after,
  what went well at once. The first recap before a judge's instructions are
  kept scored after 21 s and had its fix after 29 s. Talks are untouched:
  their prompts, slots and requests, and the rule that a talk goes first.

Tried and not kept:

- Putting the rules and guardrails every talk shares ahead of the scene, so a
  new topic would restore them too and evaluate about half its instructions.
  In the bench's safety script Ella then accepted a hug in four of twelve
  replies where the prompt as it is had accepted none. Moving only the aim to
  the end made no difference: from the same conversation, sampled 100 times at
  each hug, the prompt as it was and the one with its aim last accepted 1 and 0
  times, and from a conversation that had drifted, 4 and 3.
- llama-server's `--cache-reuse`, which lets a chore keep the previous exchange
  instead of evaluating it again after the turn's note. It saved 20-30 tokens a
  turn, and eight bench runs of the two ledger chores broke the ledger 5 times
  with it against 4 without: too few runs to tell, and too little saved to try
  it on learners.
- llama-server's n-gram speculative decoding (`--spec-type ngram-simple`,
  drafts of 8-16 tokens looked up after 4), for the correction, which mostly
  copies the answers back. It is a server flag, so the talk's replies draft
  too, and only one draft token in ten was taken there: on one thread their
  writing slowed from 13.3 to 10.8 tokens a second. The correction took 39% of
  its drafts and still slowed, from 18.5 to 15.7, since one thread checks a
  draft about as slowly as it writes one; on four threads it sped up from 26.1
  to 36.4. Not worth a slower talk on the laptops with fewest cores.

## Repeatable Canary/Whisper benchmark

Start the Whisper fallback, then run the fixed 4.214-second same-input test:

```bash
npm run engines:local
```

```bash
ELLA_ENGINE_ROOT="$PWD/engines" \
npm run benchmark:stt -- \
  --audio bench/fixtures/jfk.wav \
  --duration-ms 4214 \
  --whisper-url http://127.0.0.1:39092 \
  --warmup 1 \
  --iterations 5 \
  --output bench/results/local.json
```

The tool reports sorted samples, medians, transcripts, the live same-input
comparison, and the supplied 3387 ms Whisper baseline comparison. Details and
the development-host result are in [`bench/README.md`](bench/README.md).

## Test and build

```bash
npm run check

# Full local voice path: VAD -> native Canary -> llama.cpp -> SQLite -> Piper
ELLA_ENGINE_MODE=local \
ELLA_ENGINE_ROOT="$PWD/engines" \
cargo test --release --manifest-path src-tauri/Cargo.toml \
  application::tests::complete_local_voice_turn_uses_canary_and_returns_playable_audio \
  -- --ignored --nocapture

# Native application build without an installer
npm run desktop:build
```

The ignored end-to-end test requires healthy llama.cpp and Whisper sidecars;
Whisper is present to verify the fallback is ready, while the assertion confirms
the turn actually used Canary and returned playable Piper audio.

## Windows packaging

Collect Windows x86-64 llama.cpp, whisper.cpp, and Piper executables plus models
into an engine root, then stage and build on Windows:

```powershell
.\scripts\stage-windows-engines.ps1 -EngineRoot C:\ella\engines
rustup target add x86_64-pc-windows-msvc
npm run tauri -- build --target x86_64-pc-windows-msvc
```

The Windows Cargo target enables `transcribe-cpp`'s `vulkan` and
`dynamic-backends` features. `build.rs` stages the produced runtime, CPU, and
Vulkan DLLs next to the packaged executable; Tauri also bundles the staged
engine tree. Run the resulting build on both a Vulkan-capable and CPU-only
Windows 11 x86-64 machine before distribution.

## Releases and automatic updates

Windows installers are built by [`.github/workflows/release.yml`](.github/workflows/release.yml)
on a `windows-latest` runner, because the MSVC target cannot be
cross-compiled from the development Mac. Pushing a `v*` tag builds the
installer, signs the update bundle, and attaches both — plus `latest.json` —
to a GitHub release, **published at once** (`releaseDraft: false` in the
workflow).

```bash
# keep the version numbers in step: package.json, package-lock.json,
# src-tauri/Cargo.toml, src-tauri/Cargo.lock, src-tauri/tauri.conf.json
git tag v0.1.1 && git push origin v0.1.1
```

Pushing the tag is what ships the update: installed copies poll
`releases/latest/download/latest.json`, and the new release is "latest" as
soon as its Windows build is up. So test a release build before tagging.
To build first and decide later, set `releaseDraft: true`: a draft is not
"latest", and publishing it is then the release switch.

Every installed copy checks once at launch, before there is a conversation to
interrupt, and applies what it finds
([`src/lib/updates.ts`](src/lib/updates.ts)). An update that fails to verify
against the public key in `tauri.conf.json` is discarded and the installed
version keeps running.

**What's new.** Before tagging, add the version's lines to
[`shared/whats-new.json`](shared/whats-new.json): what changed for the
learner, in plain words a learner of English can read, never how (no
telemetry, no internals). The workflow turns them into the release's body
(`scripts/release-notes.mjs`), which tauri-action also writes into
`latest.json` as `notes`. The update card then offers "What's new" for the
version it is downloading, and a learner who has just updated sees "Ella is
updated", with the same lines, once ([`src/lib/whatsNew.ts`](src/lib/whatsNew.ts)).
A version with no lines gets no button.

The private half of that key is **not** in the repository. It lives in the
`TAURI_SIGNING_PRIVATE_KEY` repository secret and in `~/.ella-updater/` on the
machine that generated it. Losing it means no existing install can ever be
updated again — they would each have to be reinstalled by hand — so it belongs
in a password manager, not only on one laptop.

Two things the pipeline deliberately does not solve:

- **Code signing.** Builds are unsigned, so SmartScreen warns on first run
  ("More info" then "Run anyway"). An Authenticode certificate is weeks of
  lead time and is the thing to start early; it is unrelated to the update
  signing key above.
- **The Indian voice.** `en_IN-navgurukul-medium` is not publicly
  downloadable, so CI stages it from the `ELLA_PIPER_VOICE_URL` secret. Without
  that secret the build still succeeds and ships the public `en_US` voice,
  which is the fallback Ella already has.

## What the installer carries, and what it fetches

The installer is ~200 MB: llama-server, Piper and the Piper voice, plus Ella
herself. The weights are not in it — ~2.3 GB against a 2 GB cap on a release
asset, and bundling them would make every one-line fix a multi-gigabyte
download.

Instead [`infrastructure/models.rs`](src-tauri/src/infrastructure/models.rs)
fetches them into app data on first launch, from the same
[`tooling/models.json`](tooling/models.json) the development tooling reads,
compiled into the binary. Downloads resume after an interruption, Canary is
checked against the SHA-256 the manifest pins, and a file is only given its
real name once it is complete — a half-downloaded model can never be mistaken
for a usable one.

This is also how a **model change ships**. Every downloaded file is recorded
beside the weights with the variant and URL it came from. Point the manifest at
a different GGUF, cut a release, and the next launch notices that what is on
disk is no longer what the manifest asks for and fetches the new one. No
separate mechanism, and no version number to bump by hand.

The window opens immediately while all of this happens behind it: the engine
arrives underneath a placeholder
([`infrastructure/engine_manager.rs`](src-tauri/src/infrastructure/engine_manager.rs)),
so a learner can enter their name and check their microphone during the
download, and only the talking itself waits.

`llama-server` is started and supervised by the app in an installed build —
free port, readiness poll, killed on exit. The development scripts are
unchanged: setting `ELLA_LLM_BASE_URL` means someone else owns the server, and
Ella will not start a second one.

## Over the internet

Whenever a laptop is online, Ella asks a language model on the internet instead
of her own, with her own behind it for every request. There is nothing to
switch on and nothing to see: offline, or when the cloud does not answer in
time, the same request goes to the laptop's model, as every request did before.

```text
reply, placement check, judges ──► cloud up? ──yes──► Ella Desktop's proxy ──► DeepSeek
                                       │                 │ no first word in time, refused,
                                       no ◄──────────────┘ out of reach
                                       ▼
                             llama-server, exactly as without it
```

- **Only the language model.** Speech recognition and Ella's voice stay on the
  laptop: DeepSeek has neither, and on a laptop the model is where the wait is.
  On the Windows test laptop Canary held up a turn for about 0.2 s and the
  model for 2-9 s, and a recap for 23-130 s.
- **No key on the laptop.** The repository and the installers are public, so a
  provider's key in either would be anyone's. The laptop asks the `ella-desktop`
  Edge Function in the Supabase project *Ella Desktop*
  ([`supabase/functions/ella-desktop`](supabase/functions/ella-desktop)), which
  holds the key. It gives each install a token once
  (`models/cloud/install-token` beside the weights), and forwards only what Ella
  sends — messages, `max_tokens`, temperature, JSON or not — to
  `deepseek-flash` with thinking off: a model that reasons before it answers
  starts talking seconds later. `max_tokens` may be up to 4,096, enough to
  correct a chore's twelve answers of 800 characters, and the laptop never asks
  for more (`CLOUD_MAX_TOKENS`). At 1,024, every correction of a talk of more
  than about 470 words was refused, which on 2026-10-12 was 13 of a B1
  tester's 16 recaps. Every request is counted against the install
  (40 a minute, 800 a day) and every install against the day's spend ($5),
  all set with the function's `ELLA_DESKTOP_LIMITS` secret.
- **Up or down.** Whether the cloud answers is found out by asking the proxy's
  `/healthz` and from the requests themselves, never from what the computer
  says about its network: a school's Wi-Fi that wants a sign-in first looks
  connected. A request it fails sends the requests after it to the laptop for
  30 s, doubled each time it is found still down, up to 5 minutes; a minute when
  it says it is busy, 5 minutes when it has no key, no balance or no budget
  left today. The reply that finds the wait over has the proxy looked at and
  waits up to 1.5 s for the answer (`REPLY_LOOK`), so it goes to the cloud if
  the cloud is back, rather than to the laptop while the look comes back.
  Each change is an `ella_cloud` line in the telemetry.
- **Word of the day** asks only the cloud: with no answer in time, Ella says her
  own fixed line rather than ask the laptop's model ([Word of the
  day](#word-of-the-day)). So does **News talk**, whose story also comes from
  the proxy ([News talk](#news-talk)).
- **A reply** goes to the cloud while it is up, and its sentences go to Piper as
  they arrive, as the local model's do. With no first word in 5 s, or a refusal,
  the same turn goes to the laptop's model, and the time lost is counted in the
  turn's times. A reply cut off partway is written again by the laptop's model,
  and what Piper had of it no longer matches, so it is dropped and the new reply
  said afresh (`PendingSpeech::matching`). With no first word in 2 s, the
  laptop's model starts reading the conversation too, as a warm-up does
  (`HEDGE_AFTER`), so a cloud that never starts leaves it 3 s into the reading
  rather than at the start; a cloud that answers late still answers, and the
  laptop's next reply starts from what it read.
- **The talk's aim.** The reply to a free talk's second answer, and every third
  from there, tells the cloud's model the skill the talk aims at, in Ella
  Mobile's words: ask a question that gives the learner a reason to use it if
  it follows from what they said, and never name, teach or quiz it
  (`aim_note`). It is a note of its own, just before the learner's latest
  answer, so DeepSeek's cache keeps the rest, and the laptop's model, which
  asked about the skill instead of the topic when told, never sees it. Left
  untold, nothing in a talk drew the skill out: on 2026-10-12 the cloud found
  none of their step's skills in 18 of two testers' 24 talks.
- **Judges** in the cloud wait for nothing: DeepSeek answers many requests at
  once, so they skip `ModelQueue`, the talk open or not. DeepSeek holds an answer
  to JSON but not to a schema, so the correction's one line per answer is
  checked by `read_corrections` rather than enforced; an answer that cannot be
  read is asked for again, then asked of the laptop, and one that ran out of
  tokens goes to the laptop at once. A cloud that went down in the last 10
  minutes after a slow or broken-off answer is looked at again by the judge
  itself, which waits for the look (at most 5 s) instead of the replies' 30 s
  or more: a reply's 5 s deadline catches the cloud slow now and then, and on
  2026-10-12 two recaps went to a tester's laptop 21 s and 36 s before the
  cloud was found answering again. A look that finds it still down is not
  repeated for a minute, so a recap's two judges look once between them.
- **The laptop stays ready.** Warm-ups, kept slots and errands go on as without
  the cloud, so a request the cloud fails finds the local model as warm as ever.
- **Measured** from a Mac in India through the proxy, on 2026-10-10, with
  Ella's own prompts: 25 placement replies had their first word after 0.97 s
  (median; 1.06 s at the 90th percentile, 1.28 s at worst) and were written
  whole after 1.17 s; in the live end-to-end tests 2 replies of about 20 took
  4.5-5.5 s. Each judge answered in 1.0-1.8 s, every answer readable JSON (20
  of 20), against 23-130 s for a recap on the Windows test laptop. Ella's turn
  notes, system messages placed late in the conversation, are read where they
  stand: the closing note was obeyed 15 times in 15, and DeepSeek's cache kept
  the conversation before them (640 of 871 prompt tokens).
- **Figures said aloud.** The cloud's talk partners write prices as they are
  said — "five hundred fifty", "five fifty", "one thousand two hundred" — where
  the laptop's model wrote "Rs 550". `extract_figure` reads them too: a figure
  spelled in hundreds or thousands counts without its unit, "five fifty" is
  550, and a figure just after "not" or "never" ("not four hundred") is not an
  offer. On the bench the market and deposit ledgers then moved as the
  characters said (600 → 550 → 475 → 450 → 420; 500 → 1500 → … → 3000), where
  before every spelled figure was missed. The cloud's stall owner bargains
  harder than the laptop's: in two runs the scripted learner got him to 450 and
  420, not 400.
- **Replies run to 80 tokens** in the cloud, against the laptop's 50: a talk
  partner's longer sentences ran out mid-sentence at 50. A lesson's run to 140
  in the cloud, where its opening and its goodbye are five short sentences, and
  to 70 on the laptop (40 where the app says what follows). A reply that still runs
  out is cut back to its last whole sentence (`whole_sentences`).
- **Telemetry** marks what the cloud did: `backend: "cloud"` on a turn's
  `llm_runs` and an assessment's `judges`, with `failed` (`unanswered` or `cut`)
  on a try that gave no reply, `cloud_fallback` or `cloud_cut` in the turn's
  `notes`, `aim_told` on a reply that told the cloud the talk's aim, and
  `laptop_hedged` on one whose slow start had the laptop read along. A
  judge that failed says why in its `error`. `telemetry:report` groups turns the cloud answered, and recaps it
  judged, apart from the laptop's, and says how fast its first word came, how
  much of its prompts DeepSeek had cached, and what its failures cost.

The proxy is deployed from this repository:

```bash
supabase db push --linked          # its tables, in supabase/migrations/
supabase functions deploy ella-desktop --project-ref xoeydvvslyvslvpaajmi --no-verify-jwt --use-api
cd supabase/functions/ella-desktop && deno task test
```

Its DeepSeek key is a Supabase secret, set by whoever holds it and never
written anywhere else:

```bash
read -s KEY && supabase secrets set --project-ref xoeydvvslyvslvpaajmi DEEPSEEK_API_KEY="$KEY"; unset KEY
```

## Prompt playground

A page for trying changes to Ella's prompts without touching the app, as Ella
Mobile has: a prompt designer sets up a talk or a lesson, edits what Ella is
told, talks to her by typing, and sees the scores and recap the app would give.
Its page is [`playground/index.html`](playground/index.html), one file with
no build, served by this repository's GitHub Pages at
`https://navgurukul.github.io/ella_tauri/playground/` (Settings → Pages:
deploy from the `main` branch, root folder). The repository is public, so the
page is too; the passcode is what keeps the function closed. It can also be
opened as a file. Its function,
[`ella-playground`](supabase/functions/ella-playground), takes one passcode,
shared by everyone who uses it, and answers `/catalog`, `/prompts` (the app's
own prompts for a setup, to start editing from), `/start`, `/turn` and `/end`
(the scores and recap). An edited prompt replaces only what Ella or a judge is
told: the aim, closing and pacing notes and a rewrite stay the app's, and an
unedited request is the app's byte for byte. It asks DeepSeek with the
desktop's key and model, keeps nothing, and logs only each request's route,
status and time.

On the page, quick answers send the answers a prompt has to handle (a mistake,
a Hindi mix, off topic, wanting to stop) in one click; ↻ Try again asks a reply
afresh; Compare with the app's prompt asks the same turn with the app's own, to
read beside an edit's; and See my changes and Copy for developers show each edit
against the app's prompt and copy it, with the file it is written in, for an
issue or a pull request.

Everything the cloud's model is asked in a talk or a lesson, and how its
answers are read, lives in one crate,
[`ella-prompts`](src-tauri/crates/ella-prompts), which the app is built from.
[`ella-prompts-wasm`](src-tauri/crates/ella-prompts-wasm) compiles it to
WebAssembly for the function, so the playground runs the app's own code rather
than a copy of it, and [`prompts.ts`](supabase/functions/ella-playground/prompts.ts)
reads its answers as typed values. The build lands in the function's `wasm/`
folder, which git leaves out: it is made fresh from the code on the branch
before the tests and before every deploy.

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.127 --locked   # the version the crate pins
./scripts/build-prompts-wasm.sh
cd supabase/functions/ella-playground && deno task test
```

It deploys itself: whenever a push to `main` changes what it runs (the
prompts crate and its WebAssembly wrapper, `shared/topics.json` or
`shared/curriculum.json`, or the function), the
[Playground workflow](.github/workflows/playground.yml) builds it afresh,
tests it, deploys it and checks it answers. The workflow needs one repository
secret, `SUPABASE_ACCESS_TOKEN`, from someone allowed to deploy to the desktop
project, and can be run by hand from the Actions tab. By hand, and to set its
passcode once:

```bash
./scripts/build-prompts-wasm.sh
supabase functions deploy ella-playground --project-ref xoeydvvslyvslvpaajmi --no-verify-jwt --use-api
read -s CODE && supabase secrets set --project-ref xoeydvvslyvslvpaajmi PLAYGROUND_PASSCODE="$CODE"; unset CODE
```

**Transcripts**, on the same page, show learners' finished talks to reviewers,
to judge how Ella's conversations go: who had each one, by first name, age and
level, what was said, line by line, and the skills it grew. Laptops send them as
each talk ends ([Where a learner's data is kept](#where-a-learners-data-is-kept));
the page reads them through `ella_desktop_reader`, a login that can read that
table alone, and only talks within their 90 days. The tab shows once its login
is set up, by setting its password in the database (the SQL editor, as the
owner) and giving the function the same one:

```sql
alter role ella_desktop_reader login password '<a strong password>';
```

```bash
read -s PW && supabase secrets set --project-ref xoeydvvslyvslvpaajmi PLAYGROUND_READER_PASSWORD="$PW"; unset PW
```

To run it locally, serve it with a key and point the page at it:

```bash
cd supabase/functions/ella-playground
PLAYGROUND_PASSCODE=dev DEEPSEEK_API_KEY=<key> PLAYGROUND_PORT=8787 deno task serve
# then open playground/index.html?api=http://localhost:8787, passcode "dev"
```

## Where a learner's data is kept

The learner's profile, talks and answers are kept in one SQLite database,
`ella.sqlite3`, in the app's data folder
(`~/Library/Application Support/org.navgurukul.ella.desktop/` on macOS,
`%APPDATA%\org.navgurukul.ella.desktop\` on Windows). The database never leaves
the laptop, and nothing in the app deletes it: "Log out" only signs out. While Ella
runs, the newest writes sit in `ella.sqlite3-wal` beside it, and quitting folds
them into `ella.sqlite3`; to back up or move a tester's data, quit Ella and copy
every `ella.sqlite3*` file together. Every saved turn is synced to the drive
before Ella moves on (`synchronous = FULL`, plus `fullfsync` on macOS), so it
survives a crash, a force-quit or a battery that dies.

What Ella's replies and recaps are written from does leave it, whenever the
laptop is online ([Over the internet](#over-the-internet)). Each request to the
cloud carries what the model needs to answer, and nothing else: Ella's
instructions, which name the learner (and give their age, in the placement
chat), and the talk so far as the speech recognizer heard it, or the learner's
answers for a recap. It goes over HTTPS to Ella Desktop's proxy on Supabase
(Mumbai), which keeps none of it, only how many requests and tokens each install
used, under an install token that names nobody; and from there to DeepSeek,
whose privacy policy says it stores what it is sent in China and may use it to
improve its models. A laptop set to `ELLA_CLOUD=off` sends none of it.

Each finished talk is also sent, whenever the laptop is online, for the team to
review how Ella's conversations go: what was said, line by line, as the speech
recognizer heard it; its kind, topic, level, step and skill; the skills it grew;
and the learner's first name and age. It goes to the same proxy under the same
install token, which keeps it for 90 days from the talk's end, then deletes it
(`supabase/migrations/20261203120000_desktop_talks.sql`); reviewers read it in
the prompt playground's Transcripts tab. Only talks finished after a laptop first
ran a version that sends them go, never one from before; a talk is sent again
when its recap changes. A laptop set to `ELLA_TRANSCRIPTS_SEND=0` keeps every
talk. Recordings never leave the laptop, nor do the database, the avatar, or the
progress and badges. The timing telemetry (how long each step of a talk took, errors as
codes, and the laptop's class: its OS, CPU and memory) leaves every installed
copy, from 0.1.29, as batches the telemetry policy allows, which name nobody
and hold nothing the learner said. A laptop set to `ELLA_TELEMETRY_SEND=0`
keeps it ([The upload queue](#the-upload-queue-on-by-default)).

Google Analytics events go too, to the same property as Ella Mobile's
([Google Analytics](#google-analytics)): the screens opened, talks started and
finished, levels and steps reached, sign-ups and sign-ins, with bands for the
learner's age, talks and streak, their level, and the week they joined. Never
a name, nothing said or typed. A laptop set to `ELLA_ANALYTICS_SEND=0` sends
none.

`models/llm-slots/` beside it holds llama.cpp's saved slots: the evaluated
instructions of the last six talks' topics, chores and placement chat, and of
the talk Home offers next (see [Latency on laptops](#latency-on-laptops)). They name the learner, since the
instructions do, but hold nothing they said. Deleting them loses nothing: the
next talk on a topic evaluates its instructions again and saves them afresh.

A development build has the same identifier, so it opens the same database and
sees the installed app's learner. Opening a v0.1.6 database only adds columns
and one table, so v0.1.6 can still open it afterwards. The learner gains the
avatar colour, whether they are signed out, their level and step, and whether a
placement has read a level for them. Each session gains whether it was the
placement chat, the skill it aimed at, the level it was pitched at and its kept
assessment, a Word of the day talk where it is (`word_talk`), and a News talk
where it is (`news_talk`). Each answer gains how long it lasted when it was spoken
(`spoken_ms`), empty for a typed one. The new table is `skill_mastery`, one row
per skill a talk has been scored on. It is a new name on purpose, because the first releases' garden
left a `skill_progress` table of its own on some laptops. `level_name` keeps
the learner's real level name, which is what v0.1.6 shows. A database from an unreleased development
build that briefly kept several learners on one laptop is converted back once:
it keeps the learner who was signed in, or else whoever was about most recently
(still signed out), and every talk. Before running a development build on a
tester's laptop, quit the installed app and back up every `ella.sqlite3*` file
all the same. The browser preview keeps its own, separate copy in the browser's
local storage, and reads what older previews left there the same way.

Once the models are downloaded on the first launch, Ella needs no internet: the
speech, language and voice engines all run on the laptop, the language model
over the internet is only ever asked first, and the update check gives up
quietly when offline. If the models cannot be refreshed — no internet
after an update that names a newer model, or a lost download record — Ella
loads the weights already on disk and tries again on the next launch.

## Google Analytics

Ella Desktop reports to the Google Analytics property Ella Mobile reports to
(Firebase project `ella-navgurukul`), so one report can show both apps. The
events and user properties carry Ella Mobile's names
(`ella_mobile/app/lib/analytics/`), and every learner has `platform` =
`desktop`, plus `os` and `build`.

- **Where they go.** [`src/lib/analytics.ts`](src/lib/analytics.ts) keeps the
  events in the window's local storage, at most 300 and none older than GA4
  takes (three days), and sends them a batch of 25 at a time, every minute
  and once 20 wait, through the backend (`send_analytics`,
  [`src-tauri/src/analytics.rs`](src-tauri/src/analytics.rs)) to the proxy's
  `POST /v1/analytics`
  ([`supabase/functions/ella-desktop/analytics.ts`](supabase/functions/ella-desktop/analytics.ts)),
  under the install token. The proxy passes them to GA4's Measurement Protocol
  with the stream's API secret, which no laptop holds. Offline, or with no
  stream set on the proxy, they wait.
- **What.** `page_view` for each screen, with `page_title` the screen's name
  (`pin_gate` while a learner chooses their PIN). Ella Mobile sends
  `screen_view`, which a web stream does not take, so a report on screens
  reads both names (earlier builds of Ella Desktop sent `screen_view` too). `sign_up`,
  `login`, `logout`; `tutorial_complete` once per learner, when onboarding's
  placement chat ends, placed or skipped, as Mobile's `finishOnboarding`, never
  for "Find my level", Log in or the learner picker; `talk_start` and
  `talk_end` with the talk's kind
  (`topic`, `partner`, `lesson`, `word`, `chore`), `talk_result`,
  `step_complete` and `level_up`. User properties: `cefr_level`, `level_step`,
  `age_band`, `joined_week`, `joined_month`, `talks_band`, `streak_band`,
  in Ella Mobile's bands.
- **When.** Every installed copy. A development build sends none and drops
  what it kept, unless `ELLA_ANALYTICS_SEND=1`; `ELLA_ANALYTICS_SEND=0` turns
  it off on any laptop. The browser preview keeps nothing.
- **Setting it up, once.** In the property, add a **Web** data stream named
  Ella Desktop (any URL, such as `https://ella.navgurukul.org/desktop`), and
  under it a Measurement Protocol API secret. Set both on the function:
  `supabase secrets set GA_MEASUREMENT_ID=G-… GA_API_SECRET=…`, and deploy
  `ella-desktop`. Until then the proxy answers `not_configured` and laptops
  keep their events. GA4's DebugView shows nothing from the Measurement
  Protocol; the Realtime report does, within a minute.

## POC boundaries

The automated full-turn test feeds a real WAV fixture into the application
service, rather than operating physical microphone/speaker hardware. Windows
cross-compilation and GPU execution are not available on the current Intel Mac,
so Windows installer, driver fallback, microphone permission, and hardware
playback still require the two-machine checks above. Model update UI, signed
installers, native capture, true streaming STT, and Parakeet remain outside this
POC.
