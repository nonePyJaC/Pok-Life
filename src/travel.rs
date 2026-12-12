use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::LazyLock};

/// Stable IDs are serialized in saves. Display text and route rules live in the route catalogue.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Route {
    #[default]
    Meadow,
    Creek,
    Woodland,
    Lake,
    Coast,
    Cave,
    Forest,
    Ruins,
    Market,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Encounter {
    pub note: String,
    pub reward: String,
    pub species: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct Destination {
    pub name: String,
    pub minutes: i64,
    pub region: String,
    growth: u32,
    bond: u8,
    journeys: u32,
    pub sunny: Vec<Encounter>,
    pub rain: Vec<Encounter>,
    pub home: String,
    pub field_message: String,
    pub postcard: String,
    pub rainy_postcard: Option<String>,
}

static MAP: LazyLock<BTreeMap<Route, Destination>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/routes.json")).expect("valid built-in travel map")
});

impl Route {
    pub fn all() -> impl Iterator<Item = Route> {
        MAP.keys().copied()
    }
    pub fn data(self) -> &'static Destination {
        &MAP[&self]
    }
    pub fn name(self) -> &'static str {
        &self.data().name
    }
    pub fn accessible(self, pet: &crate::game::Pet) -> bool {
        let d = self.data();
        pet.experience >= d.growth && pet.bond >= d.bond && pet.journeys >= d.journeys
    }
    pub fn encounter(self, seed: u64, rainy: bool) -> &'static Encounter {
        let d = self.data();
        let pool = if rainy { &d.rain } else { &d.sunny };
        &pool[(seed % pool.len() as u64) as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WallGift {
    PressedFlowers,
    ShellChime,
    MarketFlags,
}

impl WallGift {
    pub const ALL: [Self; 3] = [Self::PressedFlowers, Self::ShellChime, Self::MarketFlags];
    pub fn route(self) -> Route {
        match self {
            Self::PressedFlowers => Route::Meadow,
            Self::ShellChime => Route::Coast,
            Self::MarketFlags => Route::Market,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::PressedFlowers => "草地压花画",
            Self::ShellChime => "贝壳风铃",
            Self::MarketFlags => "集市彩旗",
        }
    }
}
