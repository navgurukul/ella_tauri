import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { OTHER_COPY_NOTICE, OtherCopyNotice, resetOtherCopyNotice } from "./OtherCopyNotice";
import { bridge } from "../lib/bridge";

type StoreBridge = { storeBesideGithub?: () => Promise<boolean> };

function beside(answer: () => Promise<boolean>) {
  (bridge as StoreBridge).storeBesideGithub = answer;
}

/** Lets the bridge's answer land before a test says nothing is shown. */
const settled = () => new Promise((done) => setTimeout(done, 0));

describe("The Store build's notice of the GitHub copy (#130 review)", () => {
  afterEach(() => {
    delete (bridge as StoreBridge).storeBesideGithub;
    resetOtherCopyNotice();
  });

  it("says the learners are shared, and how not to lose them, when the GitHub copy is installed", async () => {
    beside(async () => true);
    render(<OtherCopyNotice />);
    const notice = await screen.findByTestId("other-copy-notice");
    expect(notice).toHaveTextContent(OTHER_COPY_NOTICE);
    // The uninstaller's own words for the box, as the GitHub copy's NSIS
    // uninstaller shows it.
    expect(OTHER_COPY_NOTICE).toContain("“Delete the application data” unticked");
  });

  it("says nothing without the other copy, outside the Store build, or when asking fails", async () => {
    beside(async () => false);
    const { unmount } = render(<OtherCopyNotice />);
    await settled();
    expect(screen.queryByTestId("other-copy-notice")).not.toBeInTheDocument();
    unmount();

    delete (bridge as StoreBridge).storeBesideGithub;
    const preview = render(<OtherCopyNotice />);
    await settled();
    expect(screen.queryByTestId("other-copy-notice")).not.toBeInTheDocument();
    preview.unmount();

    beside(() => Promise.reject(new Error("no backend")));
    render(<OtherCopyNotice />);
    await settled();
    expect(screen.queryByTestId("other-copy-notice")).not.toBeInTheDocument();
  });

  it("goes on Got it, and stays away for the rest of the launch", async () => {
    beside(async () => true);
    const { unmount } = render(<OtherCopyNotice />);
    fireEvent.click(await screen.findByRole("button", { name: "Got it" }));
    expect(screen.queryByTestId("other-copy-notice")).not.toBeInTheDocument();
    unmount();

    // Home comes back in the same launch.
    render(<OtherCopyNotice />);
    await settled();
    expect(screen.queryByTestId("other-copy-notice")).not.toBeInTheDocument();

    // The next launch asks again.
    resetOtherCopyNotice();
    render(<OtherCopyNotice />);
    await waitFor(() => expect(screen.getAllByTestId("other-copy-notice")).toHaveLength(1));
  });
});
