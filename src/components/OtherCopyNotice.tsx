import { useEffect, useState } from "react";
import { bridge } from "../lib/bridge";

/** What the notice says: the Store build and the GitHub copy share one data
 * folder, so the GitHub uninstaller's "Delete the application data" takes the learners. */
export const OTHER_COPY_NOTICE =
  "Ella from GitHub is also installed on this laptop. Both use the same learners, so if you uninstall that copy, leave \u201cDelete the application data\u201d unticked, or your learners will be deleted too.";

// Set aside for the rest of this launch once the learner has read it, so
// Home coming back does not show it again; the next launch asks afresh.
let dismissed = false;

/**
 * On Home, in the Store build only, while the GitHub copy of Ella is installed
 * beside it (`install::store_beside_github`): the two share one lock and one
 * data folder, and that copy's uninstaller can delete the shared learners.
 */
export function OtherCopyNotice() {
  const [shown, setShown] = useState(false);

  useEffect(() => {
    if (dismissed || !bridge.storeBesideGithub) return;
    let live = true;
    bridge
      .storeBesideGithub()
      .then((beside) => live && setShown(beside === true))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, []);

  if (!shown) return null;
  return (
    <div className="other-copy" role="status" data-testid="other-copy-notice">
      <p className="other-copy__text">{OTHER_COPY_NOTICE}</p>
      <button
        className="btn btn--quiet btn--compact"
        onClick={() => {
          dismissed = true;
          setShown(false);
        }}
      >
        Got it
      </button>
    </div>
  );
}

/** For tests: a fresh launch. */
export function resetOtherCopyNotice() {
  dismissed = false;
}
