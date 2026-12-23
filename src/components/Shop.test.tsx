import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { ShopScreen } from "./Shop";
import type { ClosetThing, PetPage, PetView } from "../types";

const TARU: PetView = {
  animal: "leopard",
  name: "Taru",
  kind: "Sri Lankan leopard",
  from: "Sri Lanka",
  stage: "baby",
  wears: { neck: "bowtie" },
  story: [],
};

const CLOSET: ClosetThing[] = [
  { id: "bowtie", name: "Bow tie", slot: "neck", from: "shop", state: "wearing", badge: "Shop" },
  { id: "tea", name: "Tea leaves", slot: "head", from: "island", state: "yours", badge: "Sri Lanka" },
  { id: "cap", name: "Cap", slot: "head", from: "shop", state: "open", price: 30 },
  { id: "chefhat", name: "Chef's hat", slot: "head", from: "shop", state: "open", price: 120 },
  { id: "boater", name: "Gondolier's hat", slot: "head", from: "island", state: "locked", badge: "Cross Venice" },
];

function page(over: Partial<PetPage> = {}): PetPage {
  return {
    shells: 50,
    animals: [],
    next_friend_in: null,
    pet: TARU,
    slots: ["head", "face", "neck"],
    closet: CLOSET,
    ...over,
  };
}

function shop(over: Partial<Parameters<typeof ShopScreen>[0]> = {}) {
  const props = {
    load: vi.fn(async () => page()),
    buy: vi.fn(async (_item: string) => page()),
    wear: vi.fn(async (_item: string | null, _slot: string | null) => page()),
    onBack: vi.fn(),
    onMeet: vi.fn(),
    onChanged: vi.fn(),
    ...over,
  };
  render(<ShopScreen {...props} />);
  return props;
}

const tile = (name: string | RegExp) => screen.getByRole("button", { name });

describe("the Shop", () => {
  it("shows the friend, the learner's shells and the head's things first", async () => {
    shop();
    expect(await screen.findByRole("heading", { name: "Shop" })).toBeInTheDocument();
    expect(screen.getByLabelText("50 shells")).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Head" })).toHaveAttribute("aria-selected", "true");
    expect(tile("Tea leaves, yours")).toBeInTheDocument();
    expect(tile("Cap, 30 shells")).toBeInTheDocument();
    expect(tile("Chef's hat, 120 shells, 70 more than you have")).toBeInTheDocument();
    expect(tile("Gondolier's hat, locked: Cross Venice")).toBeInTheDocument();
    expect(screen.queryByText("Bow tie")).not.toBeInTheDocument();
    // What the friend wears, it wears here too.
    expect(document.querySelector('.shop-preview [id$="wear-neck"]')?.innerHTML).not.toBe("");
  });

  it("tries a thing from the shop on, and its tile then buys it", async () => {
    let answer!: (page: PetPage) => void;
    const buy = vi.fn((_item: string) => new Promise<PetPage>((resolve) => (answer = resolve)));
    const props = shop({ buy });
    fireEvent.click(await screen.findByRole("button", { name: "Cap, 30 shells" }));
    expect(screen.getByLabelText("Taru, trying on Cap")).toBeInTheDocument();
    expect(document.querySelector('.shop-preview [id$="wear-head"]')?.innerHTML).not.toBe("");
    fireEvent.click(screen.getByRole("button", { name: "Buy Cap for 30 shells" }));
    expect(buy).toHaveBeenCalledWith("cap");
    // Shown as bought at once, the shells spent, while it is kept.
    expect(screen.getByLabelText("20 shells")).toBeInTheDocument();
    expect(tile("Cap, wearing")).toBeInTheDocument();
    const bought = page({
      shells: 20,
      pet: { ...TARU, wears: { neck: "bowtie", head: "cap" } },
      closet: CLOSET.map((thing) =>
        thing.id === "cap" ? { ...thing, state: "wearing" as const, price: undefined, badge: "Shop" } : thing,
      ),
    });
    await act(async () => answer(bought));
    expect(tile("Cap, wearing")).toBeInTheDocument();
    expect(props.onChanged).toHaveBeenCalled();
  });

  it("offers nothing to buy for a thing the learner has too few shells for", async () => {
    shop();
    fireEvent.click(await screen.findByRole("button", { name: /^Chef's hat/ }));
    expect(screen.getByLabelText("Taru, trying on Chef's hat")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Buy/ })).not.toBeInTheDocument();
  });

  it("tries a thing still to earn on, and a second click takes it off again", async () => {
    shop();
    const boater = await screen.findByRole("button", { name: /^Gondolier's hat/ });
    fireEvent.click(boater);
    expect(screen.getByLabelText("Taru, trying on Gondolier's hat")).toBeInTheDocument();
    fireEvent.click(boater);
    expect(screen.getByLabelText("Taru")).toBeInTheDocument();
  });

  it("puts one of the learner's own on, and takes off what the friend wears", async () => {
    const props = shop();
    fireEvent.click(await screen.findByRole("button", { name: "Tea leaves, yours" }));
    expect(props.wear).toHaveBeenCalledWith("tea", null);
    await waitFor(() => expect(props.onChanged).toHaveBeenCalled());
    fireEvent.click(screen.getByRole("tab", { name: "Neck" }));
    fireEvent.click(tile("Bow tie, wearing"));
    expect(props.wear).toHaveBeenLastCalledWith(null, "neck");
  });

  it("goes back as it was, saying why, when a change is refused", async () => {
    const props = shop({ buy: vi.fn(async () => Promise.reject("You need 10 more shells.")) });
    fireEvent.click(await screen.findByRole("button", { name: "Cap, 30 shells" }));
    fireEvent.click(screen.getByRole("button", { name: "Buy Cap for 30 shells" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("You need 10 more shells.");
    expect(screen.getByLabelText("50 shells")).toBeInTheDocument();
    // Still tried on, to buy once there are shells enough.
    expect(screen.getByLabelText("Taru, trying on Cap")).toBeInTheDocument();
    expect(props.onChanged).not.toHaveBeenCalled();
  });

  it("keeps each tile in its place once something is changed", async () => {
    // The page lists what is worn first, then the rest of the learner's own,
    // then the shop: the Shop keeps the tiles where they were.
    const worn = page({
      closet: [
        { ...CLOSET[2], state: "wearing", price: undefined, badge: "Shop" },
        CLOSET[0],
        CLOSET[1],
        CLOSET[3],
        CLOSET[4],
      ],
    });
    const props = shop({ wear: vi.fn(async () => worn) });
    const before = () => [...document.querySelectorAll(".shop-tile")].map((each) => each.getAttribute("data-thing"));
    await screen.findByRole("button", { name: "Tea leaves, yours" });
    expect(before()).toEqual(["tea", "cap", "chefhat", "boater"]);
    fireEvent.click(tile("Tea leaves, yours"));
    await waitFor(() => expect(props.onChanged).toHaveBeenCalled());
    expect(tile("Cap, wearing")).toBeInTheDocument();
    expect(before()).toEqual(["tea", "cap", "chefhat", "boater"]);
  });

  it("says when a place has nothing yet", async () => {
    shop();
    fireEvent.click(await screen.findByRole("tab", { name: "Face" }));
    expect(screen.getByText("No items in this category yet.")).toBeInTheDocument();
  });

  it("sends a learner with no friend yet to meet Taru", async () => {
    const props = shop({ load: vi.fn(async () => page({ pet: null })) });
    fireEvent.click(await screen.findByRole("button", { name: "Meet Taru" }));
    expect(props.onMeet).toHaveBeenCalled();
  });

  it("says why it did not load, and loads it again", async () => {
    const load = vi.fn().mockRejectedValueOnce("No shop here.").mockResolvedValueOnce(page());
    const props = shop({ load });
    expect(await screen.findByText("No shop here.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByRole("button", { name: "Tea leaves, yours" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    expect(props.onBack).toHaveBeenCalled();
  });
});
