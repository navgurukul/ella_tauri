//! Pets and shells: Ella Mobile's `pets.ts` and `companion.ts` (#349), rule
//! for rule, as phase 4 of the island map.
//!
//! - Each learner picks an animal friend, which grows as their English does,
//!   and dresses it from one closet, where each thing says in words where it
//!   came from. Ella stays as she is, their mentor.
//! - It grows on what the learner can do, not on time spent: each step of
//!   the curriculum they finish once they have it. It is drawn at three
//!   stages, baby, young and grown ([`stage_at`]); it never shrinks or looks
//!   sad, and carries no level. Every friend met grows with every step
//!   ([`grown_since`]), so one come back to may have grown while it was away.
//! - Taru comes first; the other friends live along the route, each met on
//!   reaching its island ([`ANIMALS`]).
//! - Its closet holds everything it can wear, one thing to a slot
//!   ([`CLOSET`]): a souvenir of each island, the learner's once they cross
//!   it, out of the chest on its card (`crate::quests`); two rewards for a
//!   streak; and things bought with shells.
//! - Shells are for finishing things, as XP is for the time spent speaking:
//!   the first talk of a day, each of Ella's lessons, each island crossed and
//!   each level finished ([`EARN_DAY`] and the rest), a streak that reaches a
//!   milestone ([`MILESTONE_SHELLS`]), and the chests of the day's quests and
//!   of an island crossed (`crate::quests`). Every learner starts with
//!   [`SHELLS_TO_START`], enough for the cheapest thing in the shop. Every
//!   shell earned or spent is kept, a row for each, by what earned it, so
//!   each is earned once; buying never touches XP.
//!
//! What differs from Mobile:
//! - Desktop has no chest at the end of a placement, so it earns no shells
//!   here yet; a streak milestone earns its shells, though the recap has no
//!   celebration of its own for it. A streak goal reached earns its own, as
//!   the talk is completed (`crate::streak_goals`).
//! - The day is the laptop's own, as the streak's is.
//!
//! Every number and every line here is Mobile's, changed there first.

use std::collections::{BTreeMap, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::curriculum::{self, Position};
use crate::error::{EllaError, EllaResult};
use crate::islands::{ISLANDS, LESSON_KIND};

#[cfg(test)]
mod tests;

// ------------------------------------------------------------ shells

/// The shells every learner has before earning any: the cheapest thing in
/// the shop.
pub const SHELLS_TO_START: i64 = 20;

/// The shells the first talk of a practice day earns.
pub const EARN_DAY: u32 = 5;
/// The shells one of Ella's lessons that was a successful talk earns: a
/// stop on the map.
pub const EARN_STOP: u32 = 10;
/// The shells an island crossed earns: the same as `quests::ISLAND_SHELLS`,
/// kept under the same reason and island, so never earned twice.
pub const EARN_ISLAND: u32 = crate::quests::ISLAND_SHELLS;
/// The shells a level finished earns.
pub const EARN_LEVEL: u32 = 100;

/// The streaks a milestone is, in days in a row.
pub const STREAK_MILESTONES: [u32; 7] = [3, 7, 14, 30, 50, 100, 365];

/// The bonus shells each streak milestone earns, by its days.
pub const MILESTONE_SHELLS: [(u32, u32); 7] = [
    (3, 5),
    (7, 15),
    (14, 25),
    (30, 50),
    (50, 75),
    (100, 100),
    (365, 300),
];

/// The reasons shells are kept under, by the name a talk's end gives each:
/// the day's first talk by the day, a lesson stop by its talk, an island by
/// its id, a level by its code, a milestone by the day it was reached, and a
/// thing bought (negative) by its id. The chests' are `crate::quests`'.
pub const DAY_REASON: &str = "day";
pub const STOP_REASON: &str = "stop";
pub const LEVEL_REASON: &str = "level";
pub const MILESTONE_REASON: &str = "milestone";
pub const BOUGHT_REASON: &str = "thing";

/// What the learner has: the shells they start with, and every one earned or
/// spent since, `kept` being their sum.
pub fn shells_of(kept: i64) -> i64 {
    SHELLS_TO_START + kept
}

/// What a learner short of shells is told.
pub fn too_few(short: i64) -> String {
    format!(
        "You need {short} more {}.",
        if short == 1 { "shell" } else { "shells" }
    )
}

/// The bonus shells the streak milestone of `days` earns; `None` for a
/// streak that is none.
pub fn milestone_shells(days: u32) -> Option<u32> {
    MILESTONE_SHELLS
        .iter()
        .find(|(at, _)| *at == days)
        .map(|(_, shells)| *shells)
}

/// The milestone a talk reached: the streak after it, `days`, when that is a
/// milestone and this talk is what made today count, so `counted_before` is
/// false. `None` for any other talk.
pub fn milestone_reached(days: u32, counted_before: bool) -> Option<u32> {
    (!counted_before && STREAK_MILESTONES.contains(&days)).then_some(days)
}

/// A talk the learner spoke in, as it ends: what could earn it shells.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TalkDone {
    pub id: String,
    /// The kind it is kept as; `None` for a talk on a topic.
    pub kind: Option<String>,
    /// Whether it was a successful talk: a lesson that was clears a stop.
    pub counted: bool,
    /// It turned to support: it earns no day's shells, which the next talk
    /// that day earns. What only it can earn, a stop or a level, it earns all
    /// the same.
    pub support: bool,
    /// The id of the island it crossed.
    pub crossed: Option<u32>,
    /// The code of the level it finished the one before of.
    pub level_up: Option<String>,
    /// The streak milestone it reached, in days.
    pub milestone: Option<u32>,
}

/// One thing a talk can earn shells for: its reason and what it was for,
/// which keep it once, the shells, and a milestone's days, for the recap to
/// name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Earning {
    pub reason: &'static str,
    pub of: String,
    pub shells: u32,
    pub days: Option<u32>,
}

/// What `talk`, ending on `day` (`YYYY-MM-DD`), may earn, in the order the
/// recap lists it: the day's first talk, a streak milestone, a stop, an
/// island and a level. Each is earned once, by its reason and what it was
/// for: kept again, it adds nothing. The island chest's bonus is
/// `crate::quests`', kept as the crossing is.
pub fn earnings(talk: &TalkDone, day: &str) -> Vec<Earning> {
    let mut earned = Vec::new();
    let mut earn = |reason: &'static str, of: String, shells: u32, days: Option<u32>| {
        earned.push(Earning {
            reason,
            of,
            shells,
            days,
        });
    };
    if !talk.support {
        earn(DAY_REASON, day.to_owned(), EARN_DAY, None);
    }
    if let Some((days, shells)) = talk
        .milestone
        .and_then(|days| milestone_shells(days).map(|shells| (days, shells)))
    {
        earn(MILESTONE_REASON, day.to_owned(), shells, Some(days));
    }
    if talk.kind.as_deref() == Some(LESSON_KIND) && talk.counted {
        earn(STOP_REASON, talk.id.clone(), EARN_STOP, None);
    }
    if let Some(island) = talk.crossed {
        earn(
            crate::quests::ISLAND_REASON,
            island.to_string(),
            EARN_ISLAND,
            None,
        );
    }
    if let Some(level) = &talk.level_up {
        earn(LEVEL_REASON, level.clone(), EARN_LEVEL, None);
    }
    earned
}

// ------------------------------------------------------------ friends

/// A friend a learner can choose: one of the illustrator's characters, each
/// an animal from an island.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Animal {
    /// How it is kept and sent; the window draws it by this.
    pub id: &'static str,
    pub name: &'static str,
    /// What it is: "Ring-tailed lemur".
    pub kind: &'static str,
    /// Where it comes from.
    pub from: &'static str,
    /// The island of the route where the learner meets it, when its home is
    /// not one of them: Tasmania is not on the map.
    pub island: Option<&'static str>,
}

const fn animal(
    id: &'static str,
    name: &'static str,
    kind: &'static str,
    from: &'static str,
) -> Animal {
    Animal {
        id,
        name,
        kind,
        from,
        island: None,
    }
}

/// Taru introduces the collection. The other friends live along the route,
/// in its order, each met on reaching its island.
pub const ANIMALS: [Animal; 6] = [
    animal("leopard", "Taru", "Sri Lankan leopard", "Sri Lanka"),
    animal("dodo", "Pip", "Dodo", "Mauritius"),
    animal("lemur", "Kiko", "Ring-tailed lemur", "Madagascar"),
    animal("polarbear", "Nuka", "Polar bear", "Greenland"),
    animal("tortoise", "Moss", "Galápagos giant tortoise", "Galápagos"),
    // Tasmania's nearest island on the route, across the Tasman Sea.
    Animal {
        island: Some("New Zealand"),
        ..animal("devil", "Tilly", "Tasmanian devil", "Tasmania")
    },
];

/// The friend every learner meets first.
pub const FIRST: &str = "leopard";

/// The friend `id` names; `None` for none.
pub fn animal_of(id: &str) -> Option<&'static Animal> {
    ANIMALS.iter().find(|animal| animal.id == id)
}

/// The island of the route where the learner meets `animal`.
pub fn meeting_island(animal: &Animal) -> &'static str {
    animal.island.unwrap_or(animal.from)
}

/// A pet's stage, as it is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Baby,
    Young,
    Grown,
}

/// How many times a pet grows before it is drawn young, and grown. A step
/// takes about 14 talks, so young comes in about a month of a talk a day.
pub const YOUNG_AT: u32 = 2;
pub const GROWN_AT: u32 = 6;

/// The stage of a pet that has grown `times`.
pub fn stage_at(times: u32) -> Stage {
    if times >= GROWN_AT {
        Stage::Grown
    } else if times >= YOUNG_AT {
        Stage::Young
    } else {
        Stage::Baby
    }
}

/// How far a pet is on its way to its next stage, in steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Toward {
    pub done: u32,
    pub of: u32,
}

/// How far a pet that has grown `times` is on its way to its next stage;
/// `None` once it is grown.
pub fn toward_next(times: u32) -> Option<Toward> {
    if times >= GROWN_AT {
        return None;
    }
    let (from, to) = if times >= YOUNG_AT {
        (YOUNG_AT, GROWN_AT)
    } else {
        (0, YOUNG_AT)
    };
    Some(Toward {
        done: times - from,
        of: to - from,
    })
}

/// How many more steps a pet that has grown `times` takes to reach its next
/// stage, the step the learner is on counted; `None` once it is grown.
pub fn steps_to_next(times: u32) -> Option<u32> {
    toward_next(times).map(|toward| toward.of - toward.done)
}

/// Whether a pet that has grown `times`, the last `by` of them just now,
/// reached a new stage with them: it is drawn bigger. Only that is growing
/// the learner is shown.
pub fn grew_up(times: u32, by: u32) -> bool {
    by > 0 && stage_at(times) != stage_at(times.saturating_sub(by))
}

/// A friend met, and when: `at` to count growing from, `on` the laptop's day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Met {
    pub animal: String,
    pub at: DateTime<Utc>,
    pub on: String,
}

/// A friend that left the learner's side, and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    pub animal: String,
    pub at: DateTime<Utc>,
}

/// A step the learner finished while they had a pet: when, and which.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Growth {
    pub at: DateTime<Utc>,
    pub on: String,
    pub step: Position,
}

/// The learner's pet as it is kept: the friend with them, what it wears by
/// slot, every friend met, when each left their side, and every step that
/// grew them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptPet {
    pub animal: String,
    pub wears: BTreeMap<String, String>,
    pub friends: Vec<Met>,
    pub away: Vec<Left>,
    pub growth: Vec<Growth>,
}

impl KeptPet {
    /// When the learner met `animal`; `None` for one they have not.
    pub fn met(&self, animal: &str) -> Option<&Met> {
        self.friends.iter().find(|friend| friend.animal == animal)
    }
}

fn count(times: usize) -> u32 {
    u32::try_from(times).unwrap_or(u32::MAX)
}

/// How many times `animal` has grown: each step the learner has finished
/// since they met it. A friend met later starts small.
pub fn grown_since(pet: &KeptPet, animal: &str) -> u32 {
    let Some(met) = pet.met(animal) else {
        return 0;
    };
    count(
        pet.growth
            .iter()
            .filter(|growth| growth.at >= met.at)
            .count(),
    )
}

/// How many times `animal`, a friend met and not with the learner, has
/// grown while it was away: since it last left their side, or, one never
/// with them since, since they met it.
pub fn grew_away(pet: &KeptPet, animal: &str) -> u32 {
    if pet.animal == animal {
        return 0;
    }
    let Some(met) = pet.met(animal) else {
        return 0;
    };
    let since = pet
        .away
        .iter()
        .find(|left| left.animal == animal)
        .map_or(met.at, |left| left.at);
    count(
        pet.growth
            .iter()
            .filter(|growth| growth.at >= since)
            .count(),
    )
}

/// How a friend stands with the learner, on the pet's page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FriendState {
    With,
    Met,
    Open,
    Locked,
}

/// How `animal`, met on the island named `island`, stands with a learner who
/// has `pet` and has reached the island at `reached` on the route: with
/// them, met, one they may meet on a reached island, or one still to wait
/// for. Taru comes first.
pub fn friend_state(
    pet: Option<&KeptPet>,
    animal: &str,
    island: &str,
    reached: usize,
) -> FriendState {
    let Some(pet) = pet else {
        return if animal == FIRST {
            FriendState::Open
        } else {
            FriendState::Locked
        };
    };
    if pet.animal == animal {
        return FriendState::With;
    }
    if pet.met(animal).is_some() {
        return FriendState::Met;
    }
    match ISLANDS.iter().position(|each| each.name == island) {
        Some(at) if at <= reached => FriendState::Open,
        _ => FriendState::Locked,
    }
}

/// Coming back to a friend that grew bigger while it was away, for the
/// window to celebrate as it does a talk's growing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PetAway {
    pub animal: String,
    pub stage: Stage,
    /// Its stage as it left.
    pub was: Stage,
    /// How many times it grew while away: a step each.
    pub times: u32,
}

/// What choosing a friend comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// Their first friend: kept with them.
    First,
    /// The friend with them already, or one met, chosen only to meet:
    /// nothing changes.
    Nothing,
    /// A friend met before, back at their side: with how it grew bigger
    /// while it was away, if it did.
    Back(Option<PetAway>),
    /// A new friend from an island they have reached, at their side unless
    /// only met.
    Meet { switch: bool },
}

/// What choosing `animal` comes to for a learner who has `pet` and has
/// reached the island at `reached` on the route, `meet_only` for a friend
/// added without switching to it; refused, with what to do, for a friend
/// not theirs to choose. What their friend wears, the new one wears.
pub fn choose(
    pet: Option<&KeptPet>,
    animal: &str,
    meet_only: bool,
    reached: usize,
) -> EllaResult<Choice> {
    let Some(friend) = animal_of(animal) else {
        return Err(EllaError::Validation(
            "There is no friend like that to choose.".into(),
        ));
    };
    let Some(pet) = pet else {
        if animal != FIRST {
            return Err(EllaError::Validation(
                "Meet Taru in Sri Lanka first.".into(),
            ));
        }
        return Ok(Choice::First);
    };
    if pet.animal == animal {
        return Ok(Choice::Nothing);
    }
    if pet.met(animal).is_some() {
        if meet_only {
            return Ok(Choice::Nothing);
        }
        let times = grew_away(pet, animal);
        let grown = grown_since(pet, animal);
        let away = grew_up(grown, times).then(|| PetAway {
            animal: animal.to_owned(),
            stage: stage_at(grown),
            was: stage_at(grown - times),
            times,
        });
        return Ok(Choice::Back(away));
    }
    if friend_state(Some(pet), animal, meeting_island(friend), reached) != FriendState::Open {
        return Err(EllaError::Validation(format!(
            "Reach {} to meet {}.",
            meeting_island(friend),
            friend.name
        )));
    }
    Ok(Choice::Meet { switch: !meet_only })
}

/// A friend who waits on the island named `island`, which a crossing has
/// just brought the learner to, for its card to introduce: `None` for an
/// island no friend lives on, for a learner with no pet yet, and for one
/// they have met.
pub fn friend_on_arrival(pet: Option<&KeptPet>, island: &str) -> Option<&'static Animal> {
    let pet = pet?;
    let friend = ANIMALS
        .iter()
        .find(|animal| meeting_island(animal) == island)?;
    pet.met(friend.id).is_none().then_some(friend)
}

// ------------------------------------------------------------ the closet

/// Where on the pet a thing goes, one thing to each, in the order the
/// closet's tabs list them. Nothing goes on its back or its body: a pet is
/// only ever drawn facing the learner.
pub const SLOTS: [&str; 3] = ["head", "face", "neck"];

/// How a thing in the closet becomes the learner's, which its badge says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The souvenir of the island with this id, the learner's once they
    /// cross it: the chest on its "Island crossed!" card hands it over.
    Island(u32),
    /// Free once the learner has talked this many days running.
    Streak(u32),
    /// Bought with shells.
    Shop(u32),
}

/// A thing a pet can wear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Thing {
    /// How it is kept and sent; the window draws it by this.
    pub id: &'static str,
    pub name: &'static str,
    pub slot: &'static str,
    pub source: Source,
}

const fn souvenir(id: &'static str, name: &'static str, slot: &'static str, island: u32) -> Thing {
    Thing {
        id,
        name,
        slot,
        source: Source::Island(island),
    }
}

/// Everything a pet can wear: a souvenir of each island, by its id,
/// rewards, and the shop, the cheapest of which a new learner's shells buy.
/// Great Britain, Jamaica, Komodo and Andaman have none, as on Mobile, until
/// theirs are drawn to be worn on the head, face or neck.
pub const CLOSET: [Thing; 21] = [
    souvenir("tea", "Tea leaves", "head", 0),
    souvenir("snorkel", "Snorkel mask", "face", 1),
    souvenir("trochetia", "Earring flower", "head", 2),
    souvenir("lemurscarf", "Lemur-tail scarf", "neck", 3),
    souvenir("boater", "Gondolier's hat", "head", 4),
    souvenir("pompom", "Pom-pom hat", "head", 7),
    souvenir("goggles", "Snow goggles", "face", 5),
    souvenir("foamcrown", "Foam crown", "head", 8),
    souvenir("binoculars", "Binoculars", "neck", 10),
    souvenir("lei", "Flower lei", "neck", 11),
    souvenir("woolscarf", "Wool scarf", "neck", 12),
    souvenir("crane", "Origami crane clip", "head", 13),
    souvenir("merlionhat", "Merlion hat", "head", 15),
    Thing {
        id: "flame",
        name: "Flame clip",
        slot: "head",
        source: Source::Streak(3),
    },
    Thing {
        id: "moon",
        name: "Moon clip",
        slot: "head",
        source: Source::Streak(30),
    },
    Thing {
        id: "bowtie",
        name: "Bow tie",
        slot: "neck",
        source: Source::Shop(20),
    },
    Thing {
        id: "cap",
        name: "Cap",
        slot: "head",
        source: Source::Shop(30),
    },
    Thing {
        id: "glasses",
        name: "Round glasses",
        slot: "face",
        source: Source::Shop(40),
    },
    Thing {
        id: "whaleshark",
        name: "Whale shark hat",
        slot: "head",
        source: Source::Shop(60),
    },
    Thing {
        id: "chefhat",
        name: "Chef's hat",
        slot: "head",
        source: Source::Shop(120),
    },
    Thing {
        id: "shellcrown",
        name: "Crown of shells",
        slot: "head",
        source: Source::Shop(400),
    },
];

/// The thing `id` names; `None` for none.
pub fn thing_of(id: &str) -> Option<&'static Thing> {
    CLOSET.iter().find(|thing| thing.id == id)
}

/// The souvenir of the island with id `island`; `None` for none.
pub fn souvenir_of(island: u32) -> Option<&'static Thing> {
    CLOSET
        .iter()
        .find(|thing| thing.source == Source::Island(island))
}

/// The souvenir in the chest of the island with id `island`, crossed
/// `crossed_at`, as Mobile's talk end puts it there: the island's own, for a
/// learner who had a pet by then. One who had none yet finds none in it:
/// theirs all the same, it waits in the closet for the pet they choose.
pub fn chest_souvenir(
    island: u32,
    pet: Option<&KeptPet>,
    crossed_at: DateTime<Utc>,
) -> Option<crate::quests::Souvenir> {
    let first = pet?.friends.iter().map(|friend| friend.at).min()?;
    if first > crossed_at {
        return None;
    }
    souvenir_of(island).map(|thing| crate::quests::Souvenir {
        id: thing.id.to_owned(),
        name: thing.name.to_owned(),
    })
}

fn island_name(id: u32) -> &'static str {
    ISLANDS
        .iter()
        .find(|island| island.id == id)
        .map_or("", |island| island.name)
}

/// How far the learner has come, for what the closet's earned things ask.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Earned {
    /// The furthest island they have reached, by its place on the route.
    pub island: usize,
    /// The islands they have crossed, by id: their souvenirs are theirs.
    pub crossed: HashSet<u32>,
    /// Their longest run of days talked.
    pub streak: u32,
}

/// What the pet wears, slot by slot, of what the closet still has and in
/// the slot it goes in. What is kept was the learner's when put on, and
/// stays theirs, so it needs no checking again.
pub fn worn_of(pet: &KeptPet) -> BTreeMap<String, String> {
    SLOTS
        .iter()
        .filter_map(|slot| {
            let id = pet.wears.get(*slot)?;
            thing_of(id)
                .filter(|thing| thing.slot == *slot)
                .map(|_| ((*slot).to_owned(), id.clone()))
        })
        .collect()
}

/// Whether `thing` is the learner's to put on, `bought` being what they
/// have bought.
pub fn is_yours(thing: &Thing, bought: &HashSet<String>, earned: &Earned) -> bool {
    match thing.source {
        Source::Island(island) => earned.crossed.contains(&island),
        Source::Streak(days) => earned.streak >= days,
        Source::Shop(_) => bought.contains(thing.id),
    }
}

/// The words on a thing's badge: where it came from, or what it still asks.
fn badge_of(thing: &Thing, yours: bool) -> Option<String> {
    match thing.source {
        Source::Island(island) if yours => Some(island_name(island).to_owned()),
        Source::Island(island) => Some(format!("Cross {}", island_name(island))),
        Source::Streak(days) => Some(format!("{days}-day streak")),
        Source::Shop(_) => yours.then(|| "Shop".to_owned()),
    }
}

/// A thing as the closet shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ThingState {
    Wearing,
    Yours,
    Open,
    Locked,
}

/// A thing on the closet's shelf, as the window is sent it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClosetThing {
    pub id: &'static str,
    pub name: &'static str,
    pub slot: &'static str,
    /// Where it comes from: `island`, `streak` or `shop`.
    pub from: &'static str,
    pub state: ThingState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
    /// What it costs, while it is in the shop to buy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price: Option<u32>,
}

/// The closet as the pet's page lists it: what is worn, then what is the
/// learner's, then what shells buy, cheapest first, then the rest.
pub fn closet(
    pet: Option<&KeptPet>,
    bought: &HashSet<String>,
    earned: &Earned,
) -> Vec<ClosetThing> {
    let worn = pet.map(worn_of).unwrap_or_default();
    let mut shelf: Vec<ClosetThing> = CLOSET
        .iter()
        .map(|thing| {
            let yours = is_yours(thing, bought, earned);
            let state = if worn.get(thing.slot).map(String::as_str) == Some(thing.id) {
                ThingState::Wearing
            } else if yours {
                ThingState::Yours
            } else if matches!(thing.source, Source::Shop(_)) {
                ThingState::Open
            } else {
                ThingState::Locked
            };
            let (from, price) = match thing.source {
                Source::Island(_) => ("island", None),
                Source::Streak(_) => ("streak", None),
                Source::Shop(price) => ("shop", (state == ThingState::Open).then_some(price)),
            };
            ClosetThing {
                id: thing.id,
                name: thing.name,
                slot: thing.slot,
                from,
                state,
                badge: badge_of(thing, yours),
                price,
            }
        })
        .collect();
    shelf.sort_by_key(|thing| (thing.state, thing.price.unwrap_or(0)));
    shelf
}

/// What buying `item` comes to: the shells to spend on it, `None` for a
/// thing already theirs, as when a buy is sent again; and what the pet then
/// wears, with it on at once. Refused, with what to do, for a thing the shop
/// does not sell, with no pet to dress, and with too few shells, `kept`
/// being the sum of those earned and spent.
pub fn buy(
    pet: Option<&KeptPet>,
    item: &str,
    kept: i64,
    bought: &HashSet<String>,
) -> EllaResult<(Option<u32>, BTreeMap<String, String>)> {
    let Some(thing) = thing_of(item) else {
        return Err(EllaError::Validation(
            "The shop has nothing like that.".into(),
        ));
    };
    let Source::Shop(price) = thing.source else {
        return Err(EllaError::Validation(
            "The shop has nothing like that.".into(),
        ));
    };
    let Some(pet) = pet else {
        return Err(EllaError::Validation("Choose your friend first.".into()));
    };
    let spend = if bought.contains(thing.id) {
        None
    } else {
        let have = shells_of(kept);
        if have < i64::from(price) {
            return Err(EllaError::Validation(too_few(i64::from(price) - have)));
        }
        Some(price)
    };
    let mut worn = worn_of(pet);
    worn.insert(thing.slot.to_owned(), thing.id.to_owned());
    Ok((spend, worn))
}

/// What the pet wears once `item`, a thing of the learner's, is put on in
/// its slot; or, with no item, once what is in `slot` is taken off. Refused,
/// with what to do, for a thing not theirs, with no pet, and for a slot the
/// closet does not have.
pub fn wear(
    pet: Option<&KeptPet>,
    item: Option<&str>,
    slot: Option<&str>,
    bought: &HashSet<String>,
    earned: &Earned,
) -> EllaResult<BTreeMap<String, String>> {
    let Some(pet) = pet else {
        return Err(EllaError::Validation("Choose your friend first.".into()));
    };
    let mut worn = worn_of(pet);
    let Some(item) = item else {
        let Some(off) = SLOTS.iter().find(|each| Some(**each) == slot) else {
            return Err(EllaError::Validation("Say what to take off.".into()));
        };
        worn.remove(*off);
        return Ok(worn);
    };
    let Some(thing) = thing_of(item) else {
        return Err(EllaError::Validation(
            "The closet has nothing like that.".into(),
        ));
    };
    if !is_yours(thing, bought, earned) {
        return Err(EllaError::Validation(
            if matches!(thing.source, Source::Shop(_)) {
                "Buy this one first."
            } else {
                "This one is not yours yet."
            }
            .into(),
        ));
    }
    worn.insert(thing.slot.to_owned(), thing.id.to_owned());
    Ok(worn)
}

// ------------------------------------------------------------ streaks

fn days_of(days: &[String]) -> Vec<NaiveDate> {
    let mut dates: Vec<NaiveDate> = days
        .iter()
        .filter_map(|day| NaiveDate::parse_from_str(day, "%Y-%m-%d").ok())
        .collect();
    dates.sort_unstable();
    dates.dedup();
    dates
}

/// The longest run of days in a row among `days`, `YYYY-MM-DD`.
pub fn longest_run(days: &[String]) -> u32 {
    let mut longest = 0;
    let mut run = 0;
    let mut last: Option<NaiveDate> = None;
    for day in days_of(days) {
        run = if last.and_then(|last| last.succ_opt()) == Some(day) {
            run + 1
        } else {
            1
        };
        longest = longest.max(run);
        last = Some(day);
    }
    longest
}

/// The closet's streak rewards that `today` unlocked: those whose days in a
/// row the learner's longest run reaches with today among `practice_days`,
/// and did not reach without it.
pub fn streak_unlocks(practice_days: &[String], today: &str) -> Vec<&'static Thing> {
    let without: Vec<String> = practice_days
        .iter()
        .filter(|day| *day != today)
        .cloned()
        .collect();
    let before = longest_run(&without);
    let now = longest_run(practice_days);
    CLOSET
        .iter()
        .filter(
            |thing| matches!(thing.source, Source::Streak(days) if days > before && days <= now),
        )
        .collect()
}

// ------------------------------------------------------------ the pet's page

/// A friend on the pet's page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FriendView {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: &'static str,
    pub from: &'static str,
    /// Where to meet it, when that is not its home.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub island: Option<&'static str>,
    pub state: FriendState,
    /// Its stage, once met.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<Stage>,
    /// How many times it grew while away, when that made it bigger.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grew_away: Option<u32>,
}

/// Every friend as the pet's page shows it, in the route's order.
pub fn friends(pet: Option<&KeptPet>, reached: usize) -> Vec<FriendView> {
    ANIMALS
        .iter()
        .map(|animal| {
            let state = friend_state(pet, animal.id, meeting_island(animal), reached);
            let met = matches!(state, FriendState::With | FriendState::Met);
            let grown = pet
                .filter(|_| met)
                .map_or(0, |pet| grown_since(pet, animal.id));
            let away = pet
                .filter(|_| state == FriendState::Met)
                .map_or(0, |pet| grew_away(pet, animal.id));
            FriendView {
                id: animal.id,
                name: animal.name,
                kind: animal.kind,
                from: animal.from,
                island: animal.island,
                state,
                stage: met.then(|| stage_at(grown)),
                grew_away: grew_up(grown, away).then_some(away),
            }
        })
        .collect()
}

/// A line of the pet's story, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum StoryEntry {
    /// The step that makes it bigger next, by its title.
    Next { stage: Stage, step: String },
    /// A time it grew bigger, the day it did and the step that did it.
    Grew {
        on: String,
        stage: Stage,
        step: String,
    },
    /// The day the learner met it.
    Met { on: String, stage: Stage },
}

/// The step `steps` steps on from `position`, the one there counted: for
/// one, that step itself. `None` past the top of the ladder.
fn step_ahead(position: &Position, steps: u32) -> Option<&'static curriculum::Step> {
    let mut at = Some(position.clone());
    for _ in 1..steps {
        at = at.as_ref().and_then(curriculum::next);
    }
    at.as_ref().and_then(curriculum::step)
}

fn title_of(position: &Position) -> String {
    curriculum::step(position)
        .map(|step| step.title.clone())
        .unwrap_or_default()
}

/// The learner's pet as its page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PetView {
    pub animal: String,
    /// Its name; an animal the friends no longer have, by its id.
    pub name: String,
    pub kind: &'static str,
    pub from: &'static str,
    pub stage: Stage,
    pub wears: BTreeMap<String, String>,
    pub story: Vec<StoryEntry>,
}

/// The pet as its page shows it, for a learner at `position`: its stage,
/// what it wears, and its story, newest first: the step that makes it bigger
/// next, each time it grew bigger since they met it, with the step that did
/// it, and the day they met.
pub fn pet_view(pet: &KeptPet, position: &Position) -> PetView {
    let animal = animal_of(&pet.animal);
    let met = pet.met(&pet.animal).or_else(|| pet.friends.first());
    let since: Vec<&Growth> = pet
        .growth
        .iter()
        .filter(|growth| met.is_none_or(|met| growth.at >= met.at))
        .collect();
    let times = count(since.len());
    let steps = steps_to_next(times);
    let next = steps.and_then(|steps| step_ahead(position, steps).map(|step| (steps, step)));
    let mut story: Vec<StoryEntry> = next
        .map(|(steps, step)| StoryEntry::Next {
            stage: stage_at(times + steps),
            step: step.title.clone(),
        })
        .into_iter()
        .collect();
    let mut grew: Vec<StoryEntry> = since
        .iter()
        .enumerate()
        .filter(|(at, _)| grew_up(count(*at + 1), 1))
        .map(|(at, growth)| StoryEntry::Grew {
            on: growth.on.clone(),
            stage: stage_at(count(at + 1)),
            step: title_of(&growth.step),
        })
        .collect();
    grew.reverse();
    story.extend(grew);
    story.push(StoryEntry::Met {
        on: met.map(|met| met.on.clone()).unwrap_or_default(),
        stage: Stage::Baby,
    });
    PetView {
        animal: pet.animal.clone(),
        name: animal.map_or_else(|| pet.animal.clone(), |animal| animal.name.to_owned()),
        kind: animal.map_or("", |animal| animal.kind),
        from: animal.map_or("", |animal| animal.from),
        stage: stage_at(times),
        wears: worn_of(pet),
        story,
    }
}

/// The pet as Home shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomePet {
    pub animal: String,
    pub stage: Stage,
    pub wears: BTreeMap<String, String>,
    /// The step the learner is on, by its title, when finishing it makes the
    /// pet bigger.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grows_on: Option<String>,
    /// How many more steps until it grows bigger, the one the learner is on
    /// counted; absent once it is grown, and past the last step.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grows_in: Option<u32>,
}

/// The pet as Home shows it, for a learner at `position`.
pub fn home_pet(pet: &KeptPet, position: &Position) -> HomePet {
    let times = grown_since(pet, &pet.animal);
    let on = curriculum::step(position);
    let steps = on.and(steps_to_next(times));
    HomePet {
        animal: pet.animal.clone(),
        stage: stage_at(times),
        wears: worn_of(pet),
        grows_on: on
            .filter(|_| steps == Some(1))
            .map(|step| step.title.clone()),
        grows_in: steps,
    }
}

/// How a talk that finished a step grew the learner's pet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PetGrew {
    pub animal: String,
    pub stage: Stage,
    /// Its stage before the talk grew it.
    pub was: Stage,
    /// The step the talk finished, by its title.
    pub step: String,
}

/// On its way to its next stage: how many more steps until it is bigger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PetNext {
    pub animal: String,
    pub steps: u32,
}

/// What a talk's end says of how it grew `pet`, which it grew by finishing
/// the step at `finished`, that growing already kept. Only a new stage is
/// growing to see: the pet drawn bigger. A step that only brought it nearer
/// says how many more steps it takes; a grown pet's step, nothing.
pub fn grown_at_end(pet: &KeptPet, finished: &Position) -> (Option<PetGrew>, Option<PetNext>) {
    let times = grown_since(pet, &pet.animal);
    if grew_up(times, 1) {
        let grew = PetGrew {
            animal: pet.animal.clone(),
            stage: stage_at(times),
            was: stage_at(times.saturating_sub(1)),
            step: title_of(finished),
        };
        return (Some(grew), None);
    }
    let next = toward_next(times).map(|toward| PetNext {
        animal: pet.animal.clone(),
        steps: toward.of - toward.done,
    });
    (None, next)
}

/// What a talk's end says of how it grew `pet`, as [`grown_at_end`] does,
/// but of the pet as that talk left it: its growing the `through`th, in the
/// order kept, and none after it counted. Asked again after another talk
/// grew it, the same.
pub fn grown_by_talk(pet: &KeptPet, through: usize, finished: &Position) -> (Option<PetGrew>, Option<PetNext>) {
    let then = KeptPet {
        growth: pet.growth.iter().take(through).cloned().collect(),
        ..pet.clone()
    };
    grown_at_end(&then, finished)
}

/// One thing a talk earned shells for, as its recap names it: the reason
/// Mobile's talk end sends as `for`, the shells, and a milestone's days.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShellEarning {
    #[serde(rename = "for")]
    pub reason: String,
    pub shells: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub days: Option<u32>,
}

/// What a talk earned in shells, and what the learner had once it had.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShellsEarned {
    pub earned: Vec<ShellEarning>,
    pub total: i64,
}

/// The streak milestone that earns `shells`, in days: each earns its own
/// number of them, so what was kept says which it was.
pub fn milestone_days(shells: u32) -> Option<u32> {
    MILESTONE_SHELLS
        .iter()
        .find(|(_, paid)| *paid == shells)
        .map(|(days, _)| *days)
}

/// What a talk's shells say on its recap, from the rows it kept
/// (`reason`, what for, shells) in the order kept, and `kept`, the sum of
/// every row up to its last. Its island's shells and the chest's bonus are
/// kept by the crossing, not by the talk, and come out of the chest on the
/// crossing's card; `chest`, what that chest holds, is left out of what the
/// learner has until it is opened, as Mobile's recap does. `None` for a talk
/// that earned nothing.
pub fn talk_shells(kept_rows: &[(String, String, u32)], kept: i64, chest: i64) -> Option<ShellsEarned> {
    let earned: Vec<ShellEarning> = kept_rows
        .iter()
        .map(|(reason, of, shells)| ShellEarning {
            reason: reason.clone(),
            shells: *shells,
            // A milestone's days are read from what it paid; a streak goal's
            // from what it is kept by, its run and days (`2026-12-18:7`).
            days: if reason == MILESTONE_REASON {
                milestone_days(*shells)
            } else if reason == crate::streak_goals::GOAL_REASON {
                of.rsplit_once(':').and_then(|(_, days)| days.parse().ok())
            } else {
                None
            },
        })
        .collect();
    (!earned.is_empty()).then(|| ShellsEarned { earned, total: shells_of(kept) - chest })
}

/// What a talk's end says of the shells it earned and how it grew the pet,
/// for its recap: each absent when it says nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TalkPet {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shells: Option<ShellsEarned>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pet_grew: Option<PetGrew>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pet_next: Option<PetNext>,
}

/// The friend waiting on an island a crossing brought the learner to, for
/// the crossing's card: who it is, and where it comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FriendWaiting {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub from: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub island: Option<String>,
}

impl From<&Animal> for FriendWaiting {
    fn from(animal: &Animal) -> Self {
        FriendWaiting {
            id: animal.id.to_owned(),
            name: animal.name.to_owned(),
            kind: animal.kind.to_owned(),
            from: animal.from.to_owned(),
            island: animal.island.map(str::to_owned),
        }
    }
}

/// The friend waiting on the island a crossing of the island at `index` on
/// the route brought the learner to, for its card (`friend_on_arrival`).
/// Never after a lap of Andaman, `lap`, which brings them to no new island,
/// nor after the last island.
pub fn friend_waiting(pet: Option<&KeptPet>, index: usize, lap: Option<u32>) -> Option<FriendWaiting> {
    if lap.is_some() {
        return None;
    }
    let next = ISLANDS.get(index + 1)?;
    friend_on_arrival(pet, next.name).map(FriendWaiting::from)
}

/// The step a talk that moved the learner on to `now` finished: the one
/// before it, or the last of the level below for Step 1. `None` at the
/// bottom of the ladder, and for a level the curriculum does not have.
pub fn step_before(now: &Position) -> Option<Position> {
    if now.step > 1 {
        return Some(Position::new(&now.level, now.step - 1));
    }
    let index = curriculum::level_index(&now.level)?;
    let below = curriculum::levels().get(index.checked_sub(1)?)?;
    Some(Position::new(&below.code, u8::try_from(below.steps.len()).ok()?))
}

/// The pet's page, as Mobile's `pageFor` sends it: the learner's shells;
/// their friends, met and to meet; their pet, if they have one, with its
/// story; and the closet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PetPage {
    pub shells: i64,
    pub animals: Vec<FriendView>,
    /// Always null, as on Mobile: friends are met by island now, not by
    /// steps. Kept for the window that reads it.
    pub next_friend_in: Option<u32>,
    pub pet: Option<PetView>,
    pub slots: [&'static str; 3],
    pub closet: Vec<ClosetThing>,
    /// Choosing a friend come back to that grew bigger while it was away:
    /// how, for the window to celebrate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grew_away: Option<PetAway>,
}

/// The pet's page for a learner at `position`, who has `kept` shells
/// earned and spent, `pet`, the things they have `bought`, and has come as
/// far as `earned` says.
pub fn page(
    kept: i64,
    pet: Option<&KeptPet>,
    position: &Position,
    bought: &HashSet<String>,
    earned: &Earned,
) -> PetPage {
    PetPage {
        shells: shells_of(kept),
        animals: friends(pet, earned.island),
        next_friend_in: None,
        pet: pet.map(|pet| pet_view(pet, position)),
        slots: SLOTS,
        closet: closet(pet, bought, earned),
        grew_away: None,
    }
}
