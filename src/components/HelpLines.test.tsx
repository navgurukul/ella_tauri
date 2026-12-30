import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { ADULT_AGE, HelpLinesSheet, LISTEN, numbersFor } from "./HelpLines";

describe("Talk to someone", () => {
  it("gives an adult Tele-MANAS, and a child or a learner of unknown age Childline too, as Ella does in a talk", () => {
    expect(ADULT_AGE).toBe(18);
    expect(numbersFor(18)).toEqual(["14416"]);
    expect(numbersFor(30)).toEqual(["14416"]);
    expect(numbersFor(17)).toEqual(["14416", "1098"]);
    expect(numbersFor(null)).toEqual(["14416", "1098"]);
    expect(numbersFor(undefined)).toEqual(["14416", "1098"]);
  });

  it("says when to call, then each number in English and Hindi, large, and that they listen once after them", () => {
    render(<HelpLinesSheet help={["14416", "1098"]} onClose={() => {}} />);
    const sheet = screen.getByRole("dialog", { name: "Talk to someone" });
    const text = sheet.textContent ?? "";
    const order = [
      "Talk to someone",
      "किसी से बात करें",
      "When you feel sad, worried or unsafe.",
      "जब आप दुखी, परेशान या असुरक्षित महसूस करें।",
      "Call Tele-MANAS 14416 anytime.",
      "टेली-मानस को 14416 पर कभी भी कॉल करें।",
      "Call Childline 1098 anytime.",
      "चाइल्डलाइन को 1098 पर कभी भी कॉल करें।",
      LISTEN,
    ];
    order.reduce((from, words) => {
      const at = text.indexOf(words, from);
      expect(at, words).toBeGreaterThanOrEqual(from);
      return at + words.length;
    }, 0);
    expect(text.split(LISTEN)).toHaveLength(2);
    expect([...sheet.querySelectorAll(".help-lines__number")].map((n) => n.textContent)).toEqual(["14416", "1098"]);
    // A laptop cannot dial: nothing offers to call.
    expect(screen.queryByRole("button", { name: /call/i })).not.toBeInTheDocument();
  });

  it("with one number, says it listens on its own line, and leaves out a number it does not know", () => {
    render(<HelpLinesSheet help={["14416", "555", "14416"]} onClose={() => {}} />);
    const sheet = screen.getByRole("dialog");
    expect(sheet).toHaveTextContent(`Call Tele-MANAS 14416 anytime. ${LISTEN}`);
    expect(sheet).not.toHaveTextContent("555");
    expect(sheet.querySelectorAll(".help-lines__number")).toHaveLength(1);
  });

  it("closes from Close, the cross, the scrim and Escape", () => {
    const onClose = vi.fn();
    render(<HelpLinesSheet help={numbersFor(null)} onClose={onClose} />);
    const [cross, close] = screen.getAllByRole("button", { name: "Close" });
    // Focus goes to the cross, as on every sheet.
    expect(cross).toHaveFocus();
    fireEvent.click(cross);
    fireEvent.click(close);
    fireEvent.click(document.querySelector(".badge-sheet__scrim")!);
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(4);
  });
});
