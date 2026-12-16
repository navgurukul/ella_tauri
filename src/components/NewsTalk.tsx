import { useEffect, useId, useRef, useState } from "react";
import { createPortal } from "react-dom";
import type { HeadlineHelp, NewsShown } from "../types";

/**
 * News talk, as on Ella Mobile: Home's daily card names what the day's story
 * is about and gives its headline; the talk's card shows the headline, with a
 * small "Meaning" button when the story has help with it, which opens the
 * headline said simply, its hard words, and Translate for its Hindi.
 */

/** Home's news card, beside Today's word: "SPACE NEWS · 4 MIN" over the
 * headline, a folded newspaper peeking from the corner. It leaves Home once
 * the learner has talked about the news today. */
export function DailyNewsCard({
  news,
  disabled,
  onStart,
}: {
  news: NewsShown;
  disabled: boolean;
  onStart: () => void;
}) {
  return (
    <button
      type="button"
      className="daily-news"
      data-card="news"
      disabled={disabled}
      aria-label={`${news.category}, 4 min: ${news.headline}`}
      onClick={onStart}
    >
      <span className="daily-news__text" aria-hidden="true">
        <span className="news-label">{news.category} · 4 min</span>
        <span className="display daily-news__headline">{news.headline}</span>
      </span>
      <span className="daily-news__art" aria-hidden="true">
        <NewspaperArt />
      </span>
    </button>
  );
}

/** The story's card in its talk: "IN THE NEWS TODAY" over its headline, and
 * Meaning when the story has help with it. */
export function NewsCard({ news }: { news: NewsShown }) {
  const [helping, setHelping] = useState(false);
  const label = news.fresh ? "In the news today" : "In the news";
  const help = news.headline_help ?? null;
  return (
    <section className="news-card" aria-label={`${label}: ${news.headline}`}>
      <span className="news-card__text">
        <span className="news-label" aria-hidden="true">
          {label}
        </span>
        <span className="display news-card__headline" aria-hidden="true">
          {news.headline}
        </span>
      </span>
      {help && (
        <button type="button" className="news-card__meaning" onClick={() => setHelping(true)}>
          Meaning
        </button>
      )}
      {help && helping && (
        <HeadlineHelpSheet headline={news.headline} help={help} onClose={() => setHelping(false)} />
      )}
    </section>
  );
}

/** What the headline means: it said simply, its hard words with what each
 * means, and Translate, which shows it in Hindi. Closed by Escape, the cross
 * or a click outside it. */
export function HeadlineHelpSheet({
  headline,
  help,
  onClose,
}: {
  headline: string;
  help: HeadlineHelp;
  onClose: () => void;
}) {
  const title = useId();
  const close = useRef<HTMLButtonElement>(null);
  const closeNow = useRef(onClose);
  closeNow.current = onClose;
  const [hindi, setHindi] = useState(false);

  useEffect(() => {
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    close.current?.focus();
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        closeNow.current();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      if (opener?.isConnected) opener.focus();
    };
  }, []);

  return createPortal(
    <div className="badge-sheet headline-help">
      <div className="badge-sheet__scrim" onClick={onClose} aria-hidden="true" />
      <div className="badge-sheet__card headline-help__card" role="dialog" aria-modal="true" aria-labelledby={title}>
        <button ref={close} className="badge-sheet__close" onClick={onClose} aria-label="Close">
          <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true">
            <path d="M6 6l12 12M18 6L6 18" />
          </svg>
        </button>
        <p className="news-label">What it means</p>
        <h2 id={title} className="display headline-help__headline">
          {headline}
        </h2>
        <p className="headline-help__simple">{help.simple}</p>
        {help.words.length > 0 && (
          <dl className="headline-help__words">
            {help.words.map((word) => (
              <div key={word.word} className="headline-help__word">
                <dt>{word.word}</dt>
                <dd>{word.meaning}</dd>
              </div>
            ))}
          </dl>
        )}
        {hindi ? (
          <p className="headline-help__hindi" lang="hi">
            {help.hindi}
          </p>
        ) : (
          <button type="button" className="btn headline-help__translate" onClick={() => setHindi(true)}>
            Translate
          </button>
        )}
      </div>
    </div>,
    document.body,
  );
}

/** A folded newspaper in a 128×96 box whose lower right the card crops: a
 * headline bar, a picture and three lines of print. */
export function NewspaperArt() {
  return (
    <svg className="newspaper" viewBox="0 0 128 96" aria-hidden="true">
      <g transform="translate(20 26) rotate(-6 50 40)">
        <rect fill="#9fcf5f" x="4" y="6" width="104" height="80" rx="8" />
        <rect fill="#ffffff" x="0" y="0" width="104" height="80" rx="8" />
        <rect fill="#539105" x="10" y="10" width="62" height="8" rx="4" />
        <rect fill="#cfe8ad" x="10" y="26" width="34" height="28" rx="5" />
        <rect fill="#9fcf5f" x="52" y="27" width="40" height="4" rx="2" />
        <rect fill="#9fcf5f" x="52" y="36" width="34" height="4" rx="2" />
        <rect fill="#9fcf5f" x="52" y="45" width="38" height="4" rx="2" />
        <rect fill="#9fcf5f" x="10" y="62" width="80" height="4" rx="2" />
      </g>
    </svg>
  );
}
