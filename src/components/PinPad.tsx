import { useEffect, useRef, useState } from "react";
import { Delete } from "lucide-react";

/** How many numbers a PIN has, as the backend's `pin.rs` checks. */
const LENGTH = 4;
const KEYS = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];

/**
 * Four boxes for a PIN, with a number pad under them for the mouse. Under
 * the boxes is one number field, so typing works too. The PIN goes off as
 * soon as the fourth number is in, and the boxes empty again once it has
 * been checked.
 */
export function PinPad({
  label,
  busy,
  onComplete,
}: {
  /** What screen readers call the field. */
  label: string;
  busy: boolean;
  onComplete: (pin: string) => Promise<unknown> | void;
}) {
  const [digits, setDigits] = useState("");
  const field = useRef<HTMLInputElement>(null);
  const sending = useRef(false);

  // The field is disabled while a PIN is checked; give it focus back after,
  // so the next try can be typed straight away.
  useEffect(() => {
    if (!busy) field.current?.focus();
  }, [busy]);

  async function take(typed: string) {
    const clean = typed.replace(/\D/g, "").slice(0, LENGTH);
    setDigits(clean);
    if (clean.length < LENGTH || sending.current) return;
    sending.current = true;
    try {
      await onComplete(clean);
    } finally {
      sending.current = false;
      setDigits("");
    }
  }

  /** A key on the pad, and the field takes the focus back, so typing
   * carries on from there. */
  function press(key: string) {
    void take(digits + key);
    field.current?.focus();
  }

  return (
    <div className="pin-pad">
      <label className="pin-pad__boxes">
        <span className="sr-only">{label}</span>
        <input
          ref={field}
          className="pin-pad__field"
          type="password"
          inputMode="numeric"
          autoComplete="off"
          maxLength={LENGTH}
          value={digits}
          disabled={busy}
          autoFocus
          onChange={(event) => void take(event.target.value)}
        />
        {Array.from({ length: LENGTH }, (_, box) => (
          <span
            key={box}
            className={`pin-pad__box ${box < digits.length ? "is-filled" : box === digits.length ? "is-next" : ""}`.trim()}
            aria-hidden="true"
          />
        ))}
      </label>
      <div className="pin-pad__keys">
        {KEYS.map((key) => (
          <button key={key} type="button" className="pin-pad__key" disabled={busy} onClick={() => press(key)}>
            {key}
          </button>
        ))}
        <span aria-hidden="true" />
        <button type="button" className="pin-pad__key" disabled={busy} onClick={() => press("0")}>
          0
        </button>
        <button
          type="button"
          className="pin-pad__key pin-pad__key--delete"
          aria-label="Delete a number"
          disabled={busy || digits.length === 0}
          onClick={() => {
            setDigits(digits.slice(0, -1));
            field.current?.focus();
          }}
        >
          <Delete size={22} strokeWidth={2.2} aria-hidden="true" />
        </button>
      </div>
    </div>
  );
}
