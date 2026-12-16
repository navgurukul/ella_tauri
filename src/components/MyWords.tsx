import { useEffect, useState } from "react";
import {
  CARD_WORDS,
  FIRST_LOOK_TALKS,
  SAID_SHOWN,
  activeLine,
  hasWords,
  paceLine,
  talksLabel,
  voiceLine,
  voiceName,
} from "../lib/myWords";
import type { CloudWord, LearnerVoice, LearnerWords, WordBuilder } from "../types";

/** How many learned words show before "Show all": about two rows, as on the phone. */
export const LEARNED_SHOWN = 6;

/**
 * My words, as on Ella Mobile (#201): Profile's card, which shows in small
 * what opening it shows (how the learner speaks, and the three words they say
 * most), and the page it opens: Word builder's level and the words learned
 * there, the words said most, and how they speak.
 */

/**
 * Profile's My words card (Mobile's 8a). Before the third talk it says when
 * the learner's words will show; once they show, the whole card opens My
 * words. `fresh`: the learner has not opened My words yet, so the card says
 * it is new, with a purple border.
 */
export function MyWordsCard({
  words,
  fresh,
  onOpen,
}: {
  words: LearnerWords;
  fresh: boolean;
  onOpen: () => void;
}) {
  const note = !words.unlocked
    ? `Your words show up after ${FIRST_LOOK_TALKS} talks. ${Math.max(0, FIRST_LOOK_TALKS - words.talks)} to go.`
    : words.most_said.length === 0
      ? "Your words show up here as you talk."
      : null;
  const voice = words.voice ?? null;
  const top = words.most_said.slice(0, CARD_WORDS).map((said) => said.word);

  const body = (
    <>
      <span className="profile-words__head">
        <span id="profile-words-title" className="profile-panel__title">
          My words
        </span>
        {fresh && <span className="profile-words__new">New</span>}
        {words.unlocked && (
          <span className="profile-words__count">
            {words.yours} yours · {words.almost} almost
          </span>
        )}
        {words.unlocked && <Chevron className="profile-words__chevron" />}
      </span>
      {note !== null ? (
        <span className="profile-words__note">{note}</span>
      ) : (
        <span className="profile-words__blocks">
          {voice && (
            <span className="words-block words-block--speak">
              <span className="mono words-block__label">HOW I SPEAK</span>
              <span className="display words-block__kind">{voiceName(voice.kind)}</span>
            </span>
          )}
          <span className="words-block words-block--said">
            <span className="mono words-block__label">I SAY MOST</span>
            <span className="display words-block__first">{top[0]}</span>
            {top.length > 1 && <span className="display words-block__rest">{top.slice(1).join(" · ")}</span>}
          </span>
        </span>
      )}
    </>
  );

  return (
    <section
      className={`panel profile-words ${fresh ? "is-new" : ""}`.trim()}
      aria-labelledby="profile-words-title"
    >
      {words.unlocked ? (
        <button
          type="button"
          className="profile-words__open"
          aria-label={fresh ? "Open My words, new" : "Open My words"}
          onClick={onOpen}
        >
          {body}
        </button>
      ) : (
        body
      )}
    </section>
  );
}

/**
 * My words' own page, opened from Profile's card: Word builder's level, as a
 * ring of the words learned and being learned, and the words learned there;
 * then the words the learner says
 * most, ranked, with how many talks each came up in, the first eight and then
 * all of them with "Show all"; and at the foot, how they speak. Opening it
 * with words in it ends the "new" on Profile's card (`onSeen`).
 */
export function WordsScreen({
  words,
  builder,
  onBack,
  onSeen,
}: {
  words: LearnerWords | null;
  builder?: WordBuilder | null;
  onBack: () => void;
  onSeen: () => void;
}) {
  const seen = hasWords(words);
  // When the words are there to be seen. Marking them seen again is harmless.
  useEffect(() => {
    if (seen) onSeen();
  }, [seen, onSeen]);

  const voice = words?.voice ?? null;
  return (
    <div className="screen screen--scroll screen--words" data-screen="words">
      <header className="levels-head">
        <button className="back-button" onClick={onBack} aria-label="Back to profile">
          <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true">
            <path d="M15 5l-7 7 7 7" />
          </svg>
        </button>
        <h1 className="display page-title">My words</h1>
      </header>

      <div className="words-page">
        {builder && <LevelCard builder={builder} />}
        {builder && <LearnedCard words={builder.learned_words} />}
        {!words ? (
          <p className="words-page__note">Ella could not find your words just now.</p>
        ) : !words.unlocked ? (
          <p className="words-page__note">Your words show up after {FIRST_LOOK_TALKS} talks.</p>
        ) : words.most_said.length === 0 ? (
          <p className="words-page__note">Your words show up here as you talk.</p>
        ) : (
          <SaidCard words={words.most_said} talks={words.talks} />
        )}
        {words?.unlocked && voice && <VoiceCard voice={voice} />}
      </div>
    </div>
  );
}

/**
 * Their level's words: a ring of those learned in Ella's purple and those
 * met but not learned yet in a lighter one, and beside it the level's name,
 * never its code, and the counts. While nothing is learned, the ring counts
 * what is to go, so a learner's first days never read "0 learned".
 */
export function LevelCard({ builder }: { builder: WordBuilder }) {
  const { learned, learning, to_go: toGo, of } = builder;
  const [count, label] = learned > 0 ? [learned, "learned"] : [toGo, "to go"];
  const title = learned > 0 ? `${learned} of ${of} words` : `${of} words to learn`;
  const line = [learning > 0 ? `${learning} learning` : null, learned > 0 ? `${toGo} to go` : null]
    .filter(Boolean)
    .join(" · ");
  const whole = Math.max(1, of);
  const radius = 34;
  const around = 2 * Math.PI * radius;
  const learnedPart = learned / whole;
  const learningPart = Math.min(1 - learnedPart, learning / whole);
  return (
    <section
      className="words-card words-level"
      aria-label={`${builder.level_name}: ${title}${line ? `, ${line}` : ""}`}
    >
      <svg className="words-level__ring" viewBox="0 0 80 80" width="80" height="80" aria-hidden="true">
        <circle className="words-level__track" cx="40" cy="40" r={radius} />
        {/* A part of nothing is not drawn: with round caps, a dash of no
            length is painted as a dot. */}
        {learningPart > 0 && (
          <circle
            className="words-level__learning"
            cx="40"
            cy="40"
            r={radius}
            transform="rotate(-90 40 40)"
            strokeDasharray={`${around * learningPart} ${around}`}
            strokeDashoffset={-around * learnedPart}
          />
        )}
        {learnedPart > 0 && (
          <circle
            className="words-level__learned"
            cx="40"
            cy="40"
            r={radius}
            transform="rotate(-90 40 40)"
            strokeDasharray={`${around * learnedPart} ${around}`}
          />
        )}
        <text className="display words-level__count" x="40" y="42">
          {count}
        </text>
        <text className="words-level__unit" x="40" y="56">
          {label}
        </text>
      </svg>
      <div className="words-level__text" aria-hidden="true">
        <p className="mono words-level__name">{builder.level_name.toUpperCase()}</p>
        <p className="display words-level__title">{title}</p>
        {line && <p className="words-level__line">{line}</p>}
      </div>
    </section>
  );
}

/**
 * The words learned in Word builder, the latest first, each with a tick:
 * about two rows of them, and the rest with "Show all". They are the words
 * known on two different days of Word builder, which the words said most in
 * talks never are.
 */
export function LearnedCard({ words }: { words: string[] }) {
  const [all, setAll] = useState(false);
  const more = words.length > LEARNED_SHOWN;
  const shown = all || !more ? words : words.slice(0, LEARNED_SHOWN);
  return (
    <section className="words-card" aria-labelledby="words-learned-title">
      <div className="words-card__head">
        <h2 id="words-learned-title" className="display words-card__title">
          Learned words
        </h2>
      </div>
      {words.length === 0 ? (
        <p className="words-learned__note">Words you learn show up here.</p>
      ) : (
        <ul className="words-learned" id="words-learned-list">
          {shown.map((word) => (
            <li key={word} className="words-learned__word">
              <span className="words-learned__tick" aria-hidden="true">
                <svg viewBox="0 0 24 24" width="12" height="12">
                  <path d="M5 12.5l4.5 4.5L19 7.5" />
                </svg>
              </span>
              {word}
            </li>
          ))}
        </ul>
      )}
      {more && (
        <button
          type="button"
          className={`words-card__all ${all ? "is-all" : ""}`.trim()}
          aria-expanded={all}
          aria-controls="words-learned-list"
          onClick={() => setAll((open) => !open)}
        >
          {all ? "Show less" : "Show all"}
          <svg viewBox="0 0 24 24" width="14" height="14" aria-hidden="true">
            <path d="M5 9l7 7 7-7" />
          </svg>
        </button>
      )}
    </section>
  );
}

/**
 * The words they say most, ranked: each with a bar as long as how often it
 * comes against the first, and in how many talks. The first eight, and the
 * rest with "Show all".
 */
function SaidCard({ words, talks }: { words: CloudWord[]; talks: number }) {
  const [all, setAll] = useState(false);
  const more = words.length > SAID_SHOWN;
  const shown = all || !more ? words : words.slice(0, SAID_SHOWN);
  const most = Math.max(1, ...words.map((word) => word.talks));
  return (
    <section className="words-card" aria-labelledby="words-said-title">
      <div className="words-card__head">
        <h2 id="words-said-title" className="display words-card__title">
          Words you say most
        </h2>
        <span className="words-card__aside">From {talksLabel(talks)}</span>
      </div>
      <ol className="words-said" id="words-said-list">
        {shown.map((said, at) => (
          <li key={said.word} className="words-said__row" aria-label={`${at + 1}. ${said.word}, ${talksLabel(said.talks)}`}>
            <span className="mono words-said__rank" aria-hidden="true">
              {at + 1}
            </span>
            <span className="display words-said__word" aria-hidden="true">
              {said.word}
            </span>
            <span className="words-said__often" aria-hidden="true">
              <span style={{ width: `${(said.talks / most) * 100}%` }} />
            </span>
            <span className="words-said__talks" aria-hidden="true">
              {talksLabel(said.talks)}
            </span>
          </li>
        ))}
      </ol>
      {more && (
        <button
          type="button"
          className={`words-card__all ${all ? "is-all" : ""}`.trim()}
          aria-expanded={all}
          aria-controls="words-said-list"
          onClick={() => setAll((open) => !open)}
        >
          {all ? "Show less" : "Show all"}
          <svg viewBox="0 0 24 24" width="14" height="14" aria-hidden="true">
            <path d="M5 9l7 7 7-7" />
          </svg>
        </button>
      )}
      <p className="words-card__hint">Say a word in two talks, on two topics, to make it yours.</p>
    </section>
  );
}

/**
 * "How you speak", at the foot of My words: what kind of speaker the
 * learner's talks show, and under it up to two facts, each a plain sentence
 * with an icon: when they talk most, and their pace. A fact that cannot be
 * told is left out. The word they say most is not one: the list over the card
 * starts with it.
 */
export function VoiceCard({ voice }: { voice: LearnerVoice }) {
  const facts: { icon: "clock" | "dial"; line: [string, string] }[] = [];
  if (voice.active) facts.push({ icon: "clock", line: activeLine(voice.active) });
  if (voice.pace) facts.push({ icon: "dial", line: paceLine(voice.pace) });
  return (
    <section className="voice-card" aria-labelledby="voice-card-title">
      <p className="mono voice-card__label">HOW YOU SPEAK</p>
      <h2 id="voice-card-title" className="display voice-card__kind">
        {voiceName(voice.kind)}
      </h2>
      <p className="voice-card__line">{voiceLine(voice.kind)}</p>
      {facts.length > 0 && (
        <ul className="voice-card__facts">
          {facts.map(({ icon, line: [text, strong] }) => {
            const at = text.lastIndexOf(strong);
            return (
              <li key={icon} className="voice-card__fact">
                {icon === "clock" ? <ClockGlyph /> : <DialGlyph />}
                <span>
                  {text.slice(0, at)}
                  <strong className="display">{strong}</strong>
                  {text.slice(at + strong.length)}
                </span>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}

function Chevron({ className }: { className?: string }) {
  return (
    <svg className={className} viewBox="0 0 24 24" width="16" height="16" aria-hidden="true">
      <path d="M9 5l7 7-7 7" />
    </svg>
  );
}

function ClockGlyph() {
  return (
    <svg className="voice-card__icon" viewBox="0 0 24 24" width="18" height="18" aria-hidden="true">
      <circle cx="12" cy="12" r="8.5" />
      <path d="M12 7.5V12l3 2" />
    </svg>
  );
}

/** A gauge with its needle: how fast. */
function DialGlyph() {
  return (
    <svg className="voice-card__icon" viewBox="0 0 24 24" width="18" height="18" aria-hidden="true">
      <path d="M4 16a8 8 0 0116 0" />
      <path d="M12 16l4-5" />
      <circle cx="12" cy="16" r="1.2" />
    </svg>
  );
}
