import { render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AvatarRising, AvatarThumb, LearnerAvatar } from "./LearnerAvatar";
import { AVATARS } from "../lib/avatar";

afterEach(() => {
  Reflect.deleteProperty(Element.prototype, "animate");
  vi.useRealTimers();
});

describe("the learner's avatar", () => {
  it("draws each of the six in its own colour, with a face", () => {
    for (const avatar of AVATARS) {
      const { container, unmount } = render(<LearnerAvatar avatar={avatar} />);
      const figure = container.querySelector(".learner-avatar");
      expect(figure).toHaveAttribute("data-avatar", avatar.id);
      expect(figure).toHaveAttribute("aria-hidden", "true");
      // The body comes first, in the avatar's colour; then a black face.
      const paths = container.querySelectorAll("svg > path");
      expect(paths[0]).toHaveAttribute("fill", avatar.color);
      const face = container.querySelectorAll('[fill="#000000"], [stroke="#000000"]');
      expect(face.length).toBeGreaterThanOrEqual(2);
      unmount();
    }
  });

  it("frames the whole avatar in a thumb, and its face in a round tile on its wash", () => {
    for (const avatar of AVATARS) {
      const { container, unmount } = render(
        <>
          <AvatarThumb avatar={avatar} size={34} />
          <AvatarRising avatar={avatar} size={92} />
        </>,
      );
      const [thumb, rising] = container.querySelectorAll("svg");
      // Square frames, so a round tile cuts nothing off unevenly.
      const side = (svg: Element) => svg.getAttribute("viewBox")!.split(" ").map(Number);
      expect(side(thumb)[2]).toBeCloseTo(side(thumb)[3]);
      expect(side(rising)[2]).toBeCloseTo(side(rising)[3]);
      // Room over its head in the tile.
      expect(side(rising)[1]).toBeLessThan(0);
      expect(container.querySelector(".avatar-rising")).toHaveStyle({ background: avatar.tint });
      unmount();
    }
  });

  it("holds still: no animation, frame or timer", () => {
    vi.useFakeTimers();
    const animate = vi.fn();
    Object.defineProperty(Element.prototype, "animate", { configurable: true, value: animate });
    const frame = vi.spyOn(window, "requestAnimationFrame");
    for (const avatar of AVATARS) {
      render(
        <>
          <LearnerAvatar avatar={avatar} />
          <AvatarThumb avatar={avatar} size={34} />
          <AvatarRising avatar={avatar} size={38} />
        </>,
      );
    }
    expect(animate).not.toHaveBeenCalled();
    expect(frame).not.toHaveBeenCalled();
    expect(vi.getTimerCount()).toBe(0);
  });
});
