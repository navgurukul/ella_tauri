import { useId, useRef } from "react";
import { createPortal } from "react-dom";
import { useSheet } from "./Badges";

/**
 * "Talk to someone": the helplines, always one calm click away in Settings
 * (Ella Mobile #814, #770), for a learner whose distress Ella did not hear.
 * Each number is said as Ella Mobile's support card says it, in English and
 * Hindi, with the number itself large: a laptop cannot dial, so it is there
 * to dial from a phone. Nothing in it is an alarm.
 */

/** A helpline the sheet offers: who answers it, and how to call it, in
 * English and Hindi (Ella Mobile's `SupportLine`). */
export interface HelpLine {
  number: string;
  name: string;
  call: string;
  callHindi: string;
  /** Its line goes on to say they will listen ([`LISTEN`]): with two such
   * numbers on one sheet, that is said once, after them. */
  listens: boolean;
}

/** What a number that listens goes on to say: never "we", which on Ella's
 * sheet would read as Ella. */
export const LISTEN = "They will listen, without judgment. It's free.";
export const LISTEN_HINDI = "वे बिना किसी आलोचना के आपकी बात सुनेंगे। यह मुफ़्त है।";

/** The numbers Ella gives in a talk (`safety.rs`), as Mobile words them. */
export const HELP_LINES: Record<string, HelpLine> = {
  "14416": {
    number: "14416",
    name: "Tele-MANAS",
    call: "Call Tele-MANAS 14416 anytime.",
    callHindi: "टेली-मानस को 14416 पर कभी भी कॉल करें।",
    listens: true,
  },
  "1098": {
    number: "1098",
    name: "Childline",
    call: "Call Childline 1098 anytime.",
    callHindi: "चाइल्डलाइन को 1098 पर कभी भी कॉल करें।",
    listens: true,
  },
};

/** The age from which a learner is an adult, as `safety.rs`'s ADULT_AGE. */
export const ADULT_AGE = 18;

/** The numbers for a learner of `age`, as Ella gives them in a talk:
 * Tele-MANAS for an adult; Childline too for a child, or a learner whose age
 * is not known. */
export function numbersFor(age: number | null | undefined): string[] {
  return age != null && age >= ADULT_AGE ? ["14416"] : ["14416", "1098"];
}

export const HELP_TITLE = "Talk to someone";
export const HELP_TITLE_HINDI = "किसी से बात करें";
/** When to call: from Settings nothing else says why the numbers are there,
 * and "Talk to someone" could be read as someone to practise with. */
export const HELP_WHEN = "When you feel sad, worried or unsafe.";
export const HELP_WHEN_HINDI = "जब आप दुखी, परेशान या असुरक्षित महसूस करें।";

/** The helplines over the window. Escape, the scrim, the cross and Close all
 * close it; while it is open the app behind it is inert. */
export function HelpLinesSheet({ help, onClose }: { help: string[]; onClose: () => void }) {
  const title = useId();
  const card = useRef<HTMLDivElement>(null);
  const close = useRef<HTMLButtonElement>(null);
  const closeNow = useRef(onClose);
  closeNow.current = onClose;
  useSheet(card, close, closeNow);

  // Only numbers the app knows, each once, in `help`'s order.
  const lines = [...new Set(help)].map((number) => HELP_LINES[number]).filter(Boolean);
  // Two numbers that both say they will listen say it once, after them.
  const once = lines.filter((line) => line.listens).length > 1;

  return createPortal(
    <div className="badge-sheet help-lines" data-testid="help-lines">
      <div className="badge-sheet__scrim" onClick={onClose} aria-hidden="true" />
      <div ref={card} className="badge-sheet__card help-lines__card" role="dialog" aria-modal="true" aria-labelledby={title}>
        <button ref={close} className="badge-sheet__close" onClick={onClose} aria-label="Close">
          <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true">
            <path d="M6 6l12 12M18 6L6 18" />
          </svg>
        </button>
        <h2 id={title} className="display help-lines__title">
          {HELP_TITLE}
        </h2>
        <p className="help-lines__hindi" lang="hi">
          {HELP_TITLE_HINDI}
        </p>
        <p className="help-lines__when">{HELP_WHEN}</p>
        <p className="help-lines__hindi" lang="hi">
          {HELP_WHEN_HINDI}
        </p>
        <ul className="help-lines__list">
          {lines.map((line) => (
            <li key={line.number} className="help-lines__line">
              <p className="help-lines__call">{once || !line.listens ? line.call : `${line.call} ${LISTEN}`}</p>
              <p className="help-lines__hindi" lang="hi">
                {once || !line.listens ? line.callHindi : `${line.callHindi} ${LISTEN_HINDI}`}
              </p>
              <p className="display help-lines__number">{line.number}</p>
            </li>
          ))}
        </ul>
        {once && (
          <>
            <p className="help-lines__call">{LISTEN}</p>
            <p className="help-lines__hindi" lang="hi">
              {LISTEN_HINDI}
            </p>
          </>
        )}
        <button className="help-lines__close" onClick={onClose}>
          Close
        </button>
      </div>
    </div>,
    document.body,
  );
}
