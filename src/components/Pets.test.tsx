import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { THING_ART } from "../lib/closetArt";
import { PET_FACES, PET_POSES } from "../lib/petArt";
import {
  PetFigure,
  PetScreen,
  PetStrip,
  friendsHint,
  petMarkup,
  ThingIcon,
  petStripTitle,
  shortDate,
  storyWords,
} from "./Pets";
import type { FriendView, PetAnimal, PetPage, PetView, Standing } from "../types";

const ANIMALS: Array<[PetAnimal, string, string, string, string?]> = [
  ["leopard", "Taru", "Sri Lankan leopard", "Sri Lanka"],
  ["dodo", "Pip", "Dodo", "Mauritius"],
  ["lemur", "Kiko", "Ring-tailed lemur", "Madagascar"],
  ["polarbear", "Nuka", "Polar bear", "Greenland"],
  ["tortoise", "Moss", "Galápagos giant tortoise", "Galápagos"],
  ["devil", "Tilly", "Tasmanian devil", "Tasmania", "New Zealand"],
];

/** Every friend, as the page sends them: Taru open, the rest locked, unless
 * `states` says otherwise. */
function friends(states: Partial<Record<PetAnimal, FriendView["state"]>> = {}): FriendView[] {
  return ANIMALS.map(([id, name, kind, from, island]) => {
    const state = states[id] ?? (id === "leopard" ? "open" : "locked");
    return {
      id,
      name,
      kind,
      from,
      ...(island ? { island } : {}),
      state,
      ...(state === "with" || state === "met" ? { stage: "baby" as const } : {}),
    };
  });
}

const TARU: PetView = {
  animal: "leopard",
  name: "Taru",
  kind: "Sri Lankan leopard",
  from: "Sri Lanka",
  stage: "baby",
  wears: {},
  story: [
    { kind: "next", stage: "young", step: "Talk about your day" },
    { kind: "met", on: "2026-12-23", stage: "baby" },
  ],
};

function page(over: Partial<PetPage> = {}): PetPage {
  return { shells: 20, animals: friends(), next_friend_in: null, pet: null, slots: ["head", "face", "neck"], closet: [], ...over };
}

const WITH_TARU = page({ pet: TARU, animals: friends({ leopard: "with" }) });

const STANDING: Standing = {
  level_number: 2,
  level_count: 6,
  level_name: "Finding My Voice",
  step: 2,
  step_count: 5,
  step_title: "Talk about your day",
  percent: 30,
  placed: true,
};

describe("a friend's drawing", () => {
  it("is the illustrator's, for every friend at every stage", () => {
    for (const [animal] of ANIMALS) {
      for (const stage of ["baby", "young", "grown"] as const) {
        const pose = PET_POSES[animal][stage];
        expect(pose).toContain('<g id="stage"');
        expect(pose).toContain('<g id="wear-head"');
      }
    }
  });

  it("gives each figure its own ids, so a clip is never another's", () => {
    const markup = petMarkup("leopard", "baby", "whole", "petA");
    expect(markup).toContain('id="petA-coat-edge"');
    expect(markup).toContain("url(#petA-coat-edge)");
    expect(markup).not.toMatch(/ id="(?!petA-)/);
    expect(markup).not.toMatch(/url\(#(?!petA-)/);
  });

  it("is drawn at its stage's size whole, and at the grown size cropped", () => {
    expect(petMarkup("lemur", "baby", "whole", "p")).toContain('<g id="p-stage" transform="matrix(0.72');
    expect(petMarkup("lemur", "baby", "portrait", "p")).toMatch(/<g id="p-stage">/);
  });

  it("shows the crop asked for, and a silhouette in one colour", () => {
    const { container } = render(<PetFigure animal="dodo" stage="young" crop="portrait" silhouette="#d9d3e3" />);
    const svg = container.querySelector("svg")!;
    expect(svg.getAttribute("viewBox")).toBe("40 112 240 240");
    expect(svg).toHaveClass("pet-figure--silhouette");
    expect(svg.getAttribute("aria-hidden")).toBe("true");
    render(<PetFigure animal="dodo" stage="young" label="Pip" />);
    expect(screen.getByRole("img", { name: "Pip" })).toHaveAttribute("viewBox", "0 0 320 420");
  });

  it("puts on an excited or proud face, its own parts in place of the resting ones and nothing else", () => {
    for (const [animal] of ANIMALS) {
      for (const stage of ["baby", "young", "grown"] as const) {
        const resting = petMarkup(animal, stage, "whole", "p");
        for (const face of ["excited", "proud"] as const) {
          const parts = PET_FACES[animal][stage][face];
          expect(parts.length).toBeGreaterThan(0);
          const faced = petMarkup(animal, stage, "whole", "p", {}, face);
          expect(faced).not.toBe(resting);
          for (const part of parts) expect(faced).toContain(part.replace(/ id="([^"]+)"/g, ' id="p-$1"'));
          // The rest of the drawing is the resting one's: as long, give or take its face.
          expect(faced.replace(/<g id="p-(ears|brows|eyes|mouth)"[\s\S]*$/, "")).toBe(
            resting.replace(/<g id="p-(ears|brows|eyes|mouth)"[\s\S]*$/, ""),
          );
        }
      }
    }
    // Kiko has no brows; Tilly's ears turn with her face.
    expect(PET_FACES.lemur.young.excited.some((part) => part.startsWith('<g id="brows"'))).toBe(false);
    expect(PET_FACES.devil.young.excited.some((part) => part.startsWith('<g id="ears"'))).toBe(true);
    const { container } = render(<PetFigure animal="leopard" stage="young" face="proud" />);
    expect(container.querySelector("svg")).toHaveAttribute("data-face", "proud");
  });

  it("is nothing for an animal there is no drawing of", () => {
    expect(petMarkup("cat" as PetAnimal, "baby", "whole", "p")).toBe("");
  });
});

describe("what a friend wears", () => {
  it("is every thing in the closet, each with a drawing and its tile", () => {
    const ids = [
      "tea", "snorkel", "trochetia", "lemurscarf", "boater", "pompom", "goggles", "foamcrown", "binoculars", "lei",
      "woolscarf", "crane", "merlionhat", "flame", "moon", "bowtie", "cap", "glasses", "whaleshark", "chefhat",
      "shellcrown",
    ];
    expect(Object.keys(THING_ART).sort()).toEqual([...ids].sort());
    for (const id of ids) {
      const art = THING_ART[id];
      expect(art.front, id).toMatch(/^<(g|path)[ >]/);
      expect(art.tile, id).not.toBe("");
      expect(art.box[2] * art.box[3], id).toBeGreaterThan(0);
    }
    expect(THING_ART.lei.back, "a lei goes round the back of the neck").not.toBe("");
    expect(THING_ART.bowtie.slot).toBe("neck");
  });

  it("goes in its slot's place, and what is behind the pet at the back", () => {
    const markup = petMarkup("leopard", "young", "whole", "p", { head: "boater", neck: "lei" });
    const head = markup.indexOf('<g id="p-wear-head">');
    const neck = markup.indexOf('<g id="p-wear-neck">');
    const back = markup.indexOf('<g id="p-wear-back">');
    expect(head).toBeGreaterThan(-1);
    expect(markup.slice(head)).toContain(THING_ART.boater.front.slice(0, 40));
    expect(markup.slice(neck)).toContain(THING_ART.lei.front.slice(0, 40));
    expect(markup.slice(back, neck)).toContain(THING_ART.lei.back.slice(0, 40));
    expect(markup).toContain('<g id="p-wear-face" />');
    // Worn under the stage's matrix, it grows with the pet.
    expect(markup.indexOf('<g id="p-stage" transform=')).toBeLessThan(head);
  });

  it("keeps a worn thing's own ids apart from every other figure's", () => {
    const markup = petMarkup("dodo", "grown", "fit", "petB", { neck: "lemurscarf" });
    const ids = [...markup.matchAll(/ id="([^"]+)"/g)].map((match) => match[1]);
    expect(ids.length).toBeGreaterThan(0);
    expect(ids.every((id) => id.startsWith("petB-"))).toBe(true);
    for (const [, ref] of markup.matchAll(/url\(#([^)]+)\)/g)) expect(ids).toContain(ref);
  });

  it("is a plain tag for a thing the window has no drawing of", () => {
    expect(petMarkup("lemur", "baby", "whole", "p", { head: "jetpack" })).toContain('fill="#C9C4D3"');
  });

  it("shows on its own in a tile, fitted to its square, and pale while it is still to earn", () => {
    const { container } = render(<ThingIcon id="glasses" dim />);
    const icon = container.querySelector("svg")!;
    expect(icon.getAttribute("viewBox")).toBe(THING_ART.glasses.box.join(" "));
    expect(icon.getAttribute("class")).toContain("thing-icon--dim");
    expect(icon.getAttribute("aria-hidden")).toBe("true");
  });
});

describe("Home's card for the learner's friend", () => {
  it("says when it grows, as Mobile's level strip does", () => {
    expect(petStripTitle(null, 1)).toBe("Meet Taru");
    expect(petStripTitle({ animal: "leopard", stage: "baby", wears: {}, grows_in: 2 }, 1)).toBe("Taru grows in 2 steps");
    expect(
      petStripTitle({ animal: "lemur", stage: "baby", wears: {}, grows_in: 1, grows_on: "Talk about your day" }, 3),
    ).toBe("Kiko grows after step 3");
    expect(petStripTitle({ animal: "devil", stage: "grown", wears: {} }, 3)).toBe("Tilly is with you");
  });

  it("shows the level's steps, the one the learner is on a ring, and opens Friends", () => {
    const open = vi.fn();
    render(<PetStrip pet={{ animal: "leopard", stage: "baby", wears: {}, grows_in: 2 }} standing={STANDING} onOpen={open} />);
    const strip = screen.getByRole("button", { name: "Taru grows in 2 steps. Finding My Voice, step 2 of 5." });
    expect(strip.querySelectorAll(".pet-strip__dot")).toHaveLength(5);
    expect(strip.querySelectorAll(".pet-strip__dot.is-done")).toHaveLength(1);
    expect(strip.querySelector(".pet-strip__dot.is-here")).not.toBeNull();
    fireEvent.click(strip);
    expect(open).toHaveBeenCalled();
  });

  it("introduces Taru before the learner has a friend", () => {
    render(<PetStrip pet={null} standing={STANDING} onOpen={() => {}} />);
    expect(screen.getByText("Meet Taru")).toBeInTheDocument();
    expect(document.querySelector('[data-animal="leopard"]')).not.toBeNull();
  });
});

describe("the pet's words", () => {
  it("says a day as the story does, and each line of it", () => {
    expect(shortDate("2026-11-24")).toBe("24 Nov");
    expect(storyWords({ kind: "next", stage: "young", step: "Food" }, "Taru")).toEqual(["Next growth", "Finish “Food”."]);
    expect(storyWords({ kind: "grew", on: "2026-12-01", stage: "young", step: "Food" }, "Taru")).toEqual([
      "Grew · 1 Dec",
      "You finished “Food”.",
    ]);
    expect(storyWords({ kind: "met", on: "2026-12-23", stage: "baby" }, "Taru")).toEqual([
      "You met · 23 Dec",
      "Taru joined your friends.",
    ]);
  });

  it("says what the row of friends waits on", () => {
    expect(friendsHint(friends({ leopard: "with", dodo: "open" }))).toBe("You have a new friend to meet.");
    expect(friendsHint(friends({ leopard: "with" }))).toBe("Reach each friend’s island to meet them.");
    const all = Object.fromEntries(ANIMALS.map(([id]) => [id, "met"])) as Record<PetAnimal, "met">;
    expect(friendsHint(friends(all))).toBeNull();
  });
});

describe("the Friends page", () => {
  it("has Ella introduce Taru first, and Meet makes Taru the learner's friend", async () => {
    const choose = vi.fn().mockResolvedValue(WITH_TARU);
    const changed = vi.fn();
    render(
      <PetScreen load={() => Promise.resolve(page())} choose={choose} onBack={() => {}} onChanged={changed} onNextStep={() => {}} />,
    );
    expect(await screen.findByText("This is Taru! Your new friend will grow as you learn.")).toBeInTheDocument();
    expect(screen.getByText("Baby leopard")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Meet Taru" }));
    expect(choose).toHaveBeenCalledWith("leopard", false);
    expect(await screen.findByText("WITH YOU")).toBeInTheDocument();
    expect(changed).toHaveBeenCalled();
  });

  it("says why when Taru could not be met, and lets the learner try again", async () => {
    const choose = vi.fn().mockRejectedValue("There are no friends here yet.");
    render(<PetScreen load={() => Promise.resolve(page())} choose={choose} onBack={() => {}} onNextStep={() => {}} />);
    fireEvent.click(await screen.findByRole("button", { name: "Meet Taru" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("There are no friends here yet.");
    expect(screen.getByRole("button", { name: "Meet Taru" })).toBeEnabled();
  });

  it("shows the friend with the learner, their shells, the friends to meet and its story", async () => {
    render(<PetScreen load={() => Promise.resolve(WITH_TARU)} choose={vi.fn()} onBack={() => {}} onNextStep={() => {}} />);
    expect(await screen.findByRole("heading", { name: "Taru" })).toBeInTheDocument();
    expect(screen.getByText("Baby leopard")).toBeInTheDocument();
    expect(screen.getByLabelText("20 shells")).toBeInTheDocument();
    expect(screen.getByText("1 of 6 met")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Taru, with you" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "Meet Tilly in New Zealand" })).toBeDisabled();
    expect(screen.getByText("Reach each friend’s island to meet them.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Taru’s story" })).toBeInTheDocument();
    expect(screen.getByText("You met · 23 Dec")).toBeInTheDocument();
  });

  it("opens the Shop from Visit shop and from the shells", async () => {
    const onShop = vi.fn();
    render(
      <PetScreen
        load={() => Promise.resolve(WITH_TARU)}
        choose={vi.fn()}
        onBack={() => {}}
        onNextStep={() => {}}
        onShop={onShop}
      />,
    );
    fireEvent.click(await screen.findByRole("button", { name: "Visit shop" }));
    fireEvent.click(screen.getByRole("button", { name: "20 shells. Open the shop" }));
    expect(onShop).toHaveBeenCalledTimes(2);
  });

  it("starts the step Next growth names", async () => {
    const next = vi.fn();
    render(<PetScreen load={() => Promise.resolve(WITH_TARU)} choose={vi.fn()} onBack={() => {}} onNextStep={next} />);
    fireEvent.click(await screen.findByRole("button", { name: "Next growth. Finish “Talk about your day”. Start it" }));
    expect(next).toHaveBeenCalled();
  });

  it("introduces a friend on a reached island, who is met without leaving the learner's friend", async () => {
    const reached = page({ pet: TARU, animals: friends({ leopard: "with", dodo: "open" }) });
    const met = page({ pet: TARU, animals: friends({ leopard: "with", dodo: "met" }) });
    const choose = vi.fn().mockResolvedValue(met);
    render(<PetScreen load={() => Promise.resolve(reached)} choose={choose} onBack={() => {}} onNextStep={() => {}} />);
    fireEvent.click(await screen.findByRole("button", { name: "Pip. Meet Pip" }));
    expect(screen.getByText("Welcome to Mauritius! This is Pip. Taru will stay with you.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Meet Pip" }));
    expect(choose).toHaveBeenCalledWith("dodo", true);
    expect(await screen.findByRole("button", { name: "Pip. Have Pip with you" })).toBeInTheDocument();
    expect(screen.getByText("2 of 6 met")).toBeInTheDocument();
  });

  it("says where Tilly is from when she is met away from home", async () => {
    const reached = page({ pet: TARU, animals: friends({ leopard: "with", devil: "open" }) });
    render(<PetScreen load={() => Promise.resolve(reached)} choose={vi.fn()} onBack={() => {}} onNextStep={() => {}} />);
    fireEvent.click(await screen.findByRole("button", { name: "Tilly. Meet Tilly" }));
    expect(
      screen.getByText("Welcome to New Zealand! This is Tilly, from Tasmania. Taru will stay with you."),
    ).toBeInTheDocument();
  });

  it("asks before switching to a friend met, and Keep changes nothing", async () => {
    const both = page({ pet: TARU, animals: friends({ leopard: "with", dodo: "met" }) });
    const pip: PetView = { ...TARU, animal: "dodo", name: "Pip", kind: "Dodo", from: "Mauritius" };
    const switched = page({ pet: pip, animals: friends({ leopard: "met", dodo: "with" }) });
    const choose = vi.fn().mockResolvedValue(switched);
    render(<PetScreen load={() => Promise.resolve(both)} choose={choose} onBack={() => {}} onNextStep={() => {}} />);
    fireEvent.click(await screen.findByRole("button", { name: "Pip. Have Pip with you" }));
    expect(screen.getByRole("dialog", { name: "Switch to Pip?" })).toBeInTheDocument();
    expect(screen.getByText("Pip will be your active friend. You can switch back to Taru anytime.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Keep Taru" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(choose).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Pip. Have Pip with you" }));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Switch to Pip" }));
    });
    expect(choose).toHaveBeenCalledWith("dodo", false);
    expect(await screen.findByRole("heading", { name: "Pip" })).toBeInTheDocument();
  });

  it("keeps the keyboard in the switch box, the page behind it inert, and gives focus back to the tile", async () => {
    const both = page({ pet: TARU, animals: friends({ leopard: "with", dodo: "met" }) });
    const choose = vi.fn();
    const root = document.createElement("div");
    root.id = "root";
    document.body.append(root);
    render(<PetScreen load={() => Promise.resolve(both)} choose={choose} onBack={() => {}} onNextStep={() => {}} />, {
      container: root,
    });
    const tile = await screen.findByRole("button", { name: "Pip. Have Pip with you" });
    tile.focus();
    fireEvent.click(tile);
    const dialog = screen.getByRole("dialog", { name: "Switch to Pip?" });
    // Portalled beside the app, which goes inert behind it.
    expect(root.contains(dialog)).toBe(false);
    expect(root).toHaveAttribute("inert");
    const switchTo = screen.getByRole("button", { name: "Switch to Pip" });
    const keep = screen.getByRole("button", { name: "Keep Taru" });
    expect(switchTo).toHaveFocus();
    // Tab goes round the box's two buttons, never out of it.
    keep.focus();
    fireEvent.keyDown(window, { key: "Tab" });
    expect(switchTo).toHaveFocus();
    fireEvent.keyDown(window, { key: "Tab", shiftKey: true });
    expect(keep).toHaveFocus();
    // Escape keeps Taru, and the tile has the focus again.
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(choose).not.toHaveBeenCalled();
    expect(root).not.toHaveAttribute("inert");
    expect(tile).toHaveFocus();
    root.remove();
  });

  it("marks a friend that grew while it was away", async () => {
    const animals = friends({ leopard: "with", dodo: "met" }).map((friend) =>
      friend.id === "dodo" ? { ...friend, stage: "young" as const, grew_away: 2 } : friend,
    );
    render(<PetScreen load={() => Promise.resolve(page({ pet: TARU, animals }))} choose={vi.fn()} onBack={() => {}} onNextStep={() => {}} />);
    expect(await screen.findByRole("button", { name: "Pip grew while you were away. Have Pip with you" })).toBeInTheDocument();
    expect(screen.getByTestId("friend-grew-away")).toBeInTheDocument();
  });

  it("opens on Ella introducing the friend waiting on an island a talk crossed to, and only one still to meet", async () => {
    const reached = page({ pet: TARU, animals: friends({ leopard: "with", dodo: "open" }) });
    const met = page({ pet: TARU, animals: friends({ leopard: "with", dodo: "met" }) });
    const choose = vi.fn().mockResolvedValue(met);
    const { unmount } = render(
      <PetScreen load={() => Promise.resolve(reached)} choose={choose} introduce="dodo" onBack={() => {}} onNextStep={() => {}} />,
    );
    expect(await screen.findByText("Welcome to Mauritius! This is Pip. Taru will stay with you.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Meet Pip" }));
    expect(choose).toHaveBeenCalledWith("dodo", true);
    expect(await screen.findByRole("button", { name: "Pip. Have Pip with you" })).toBeInTheDocument();
    unmount();
    // Met already: the page as it is.
    render(<PetScreen load={() => Promise.resolve(met)} choose={vi.fn()} introduce="dodo" onBack={() => {}} onNextStep={() => {}} />);
    expect(await screen.findByRole("heading", { name: "Taru" })).toBeInTheDocument();
    expect(screen.queryByText(/Welcome to Mauritius/)).toBeNull();
  });

  it("celebrates a friend come back to that grew bigger while it was away, and not one that did not", async () => {
    const both = page({ pet: TARU, animals: friends({ leopard: "with", dodo: "met" }) });
    const pip: PetView = { ...TARU, animal: "dodo", name: "Pip", kind: "Dodo", from: "Mauritius", stage: "young" };
    const back = page({
      pet: pip,
      animals: friends({ leopard: "met", dodo: "with" }),
      grew_away: { animal: "dodo", stage: "young", was: "baby", times: 2 },
    });
    render(<PetScreen load={() => Promise.resolve(both)} choose={vi.fn().mockResolvedValue(back)} onBack={() => {}} onNextStep={() => {}} />);
    fireEvent.click(await screen.findByRole("button", { name: "Pip. Have Pip with you" }));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Switch to Pip" }));
    });
    const party = await screen.findByRole("dialog", { name: "Pip grew while you were away!" });
    expect(party).toHaveTextContent("Every step you finish helps all your friends grow.");
    expect(screen.getByTestId("pet-grew-stage")).toHaveTextContent("Young dodo");
  });

  it("says why the page did not load, and loads it again", async () => {
    const load = vi.fn().mockRejectedValueOnce("Ella could not read your friends.").mockResolvedValue(WITH_TARU);
    render(<PetScreen load={load} choose={vi.fn()} onBack={() => {}} onNextStep={() => {}} />);
    expect(await screen.findByText("Ella could not read your friends.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(screen.getByRole("heading", { name: "Taru" })).toBeInTheDocument());
  });
});
