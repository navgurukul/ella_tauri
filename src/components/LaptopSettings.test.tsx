import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { DEFAULT_REMINDER, LaptopSettings } from "./LaptopSettings";
import { bridge } from "../lib/bridge";
import type { DesktopSettings } from "../types";

type TrayBridge = {
  desktopSettings?: () => Promise<DesktopSettings>;
  saveDesktopSettings?: (settings: DesktopSettings) => Promise<DesktopSettings>;
  storeBuild?: () => Promise<boolean>;
};

const DEFAULTS: DesktopSettings = {
  keep_running: true,
  start_with_laptop: false,
  reminder: null,
  free_memory_when_hidden: false,
};

/** A laptop whose backend keeps whatever it is sent, or refuses with `refuse`. */
function withTray(start: DesktopSettings, refuse?: string) {
  let kept = start;
  const save = vi.fn(async (chosen: DesktopSettings) => {
    if (refuse) throw new Error(refuse);
    kept = chosen;
    return kept;
  });
  Object.assign(bridge as TrayBridge, {
    desktopSettings: async () => kept,
    saveDesktopSettings: save,
  });
  return save;
}

const toggle = (name: RegExp) => screen.getByRole("switch", { name });

describe("On this laptop", () => {
  afterEach(() => {
    delete (bridge as TrayBridge).desktopSettings;
    delete (bridge as TrayBridge).saveDesktopSettings;
    delete (bridge as TrayBridge).storeBuild;
  });

  it("does not offer starting with the laptop in the Microsoft Store build, and keeps the rest", async () => {
    const save = withTray(DEFAULTS);
    (bridge as TrayBridge).storeBuild = async () => true;
    render(<LaptopSettings />);
    await screen.findByText("On this laptop");
    expect(screen.queryByRole("switch", { name: /Start Ella when the laptop starts/ })).toBeNull();
    expect(toggle(/Keep Ella running/)).toBeChecked();

    fireEvent.click(toggle(/Free memory when Ella is hidden/));
    await waitFor(() => expect(save).toHaveBeenLastCalledWith({ ...DEFAULTS, free_memory_when_hidden: true }));
  });

  it("offers it when the window cannot tell which build it is", async () => {
    withTray(DEFAULTS);
    (bridge as TrayBridge).storeBuild = async () => {
      throw new Error("no such command");
    };
    render(<LaptopSettings />);
    expect(await screen.findByRole("switch", { name: /Start Ella when the laptop starts/ })).not.toBeChecked();
  });

  it("shows nothing where there is no tray", () => {
    const { container } = render(<LaptopSettings />);
    expect(container).toBeEmptyDOMElement();
  });

  it("shows the laptop's settings and keeps each change", async () => {
    const save = withTray(DEFAULTS);
    render(<LaptopSettings />);
    await screen.findByText("On this laptop");
    expect(toggle(/Keep Ella running/)).toBeChecked();
    expect(toggle(/Start Ella when the laptop starts/)).not.toBeChecked();
    expect(screen.queryByLabelText(/Remind me at/)).toBeNull();

    fireEvent.click(toggle(/Start Ella when the laptop starts/));
    await waitFor(() => expect(save).toHaveBeenLastCalledWith({ ...DEFAULTS, start_with_laptop: true }));
    await waitFor(() => expect(toggle(/Start Ella when the laptop starts/)).toBeChecked());

    fireEvent.click(toggle(/Daily practice reminder/));
    const time = await screen.findByLabelText(/Remind me at/);
    expect(time).toHaveValue(DEFAULT_REMINDER);
    await waitFor(() => expect(time).not.toBeDisabled());
    const saves = save.mock.calls.length;
    // On the way to 19:30 the field shows 07:30; only the time chosen is kept.
    fireEvent.change(time, { target: { value: "07:30" } });
    fireEvent.change(time, { target: { value: "19:30" } });
    expect(save).toHaveBeenCalledTimes(saves);
    fireEvent.blur(time);
    await waitFor(() =>
      expect(save).toHaveBeenLastCalledWith({ ...DEFAULTS, start_with_laptop: true, reminder: "19:30" }),
    );
    expect(save).toHaveBeenCalledTimes(saves + 1);
    // Once kept it says so, until the time is changed again.
    expect(await screen.findByRole("status")).toHaveTextContent("Saved");

    fireEvent.change(time, { target: { value: "20:15" } });
    expect(screen.queryByRole("status")).toBeNull();
    time.focus();
    fireEvent.keyDown(time, { key: "Enter" });
    await waitFor(() => expect(save).toHaveBeenLastCalledWith(expect.objectContaining({ reminder: "20:15" })));
    expect(await screen.findByRole("status")).toHaveTextContent("Saved");
  });

  it("does not say a refused time was saved", async () => {
    const save = withTray({ ...DEFAULTS, reminder: DEFAULT_REMINDER });
    render(<LaptopSettings />);
    const time = await screen.findByLabelText(/Remind me at/);
    save.mockRejectedValueOnce(new Error("Ella could not keep that reminder"));

    fireEvent.change(time, { target: { value: "19:30" } });
    fireEvent.blur(time);
    expect(await screen.findByRole("alert")).toHaveTextContent(/could not keep/);
    expect(screen.queryByRole("status")).toBeNull();
    // The field takes the kept time back in an effect after the alert renders.
    await waitFor(() => expect(time).toHaveValue(DEFAULT_REMINDER));
  });

  it("puts a refused change back and says why", async () => {
    withTray(DEFAULTS, "Ella could not change whether she starts with the laptop: denied");
    render(<LaptopSettings />);
    await screen.findByText("On this laptop");

    fireEvent.click(toggle(/Start Ella when the laptop starts/));
    expect(await screen.findByRole("alert")).toHaveTextContent(/could not change/);
    expect(toggle(/Start Ella when the laptop starts/)).not.toBeChecked();
  });
});
