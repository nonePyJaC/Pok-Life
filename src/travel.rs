use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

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

#[derive(Deserialize)]
pub(crate) struct Encounter {
    pub note: String,
    pub reward: String,
    pub species: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct Destination {
    pub name: String,
    pub minutes: i64,
    pub requires: Vec<Route>,
    pub activity: String,
    pub sunny: Vec<Encounter>,
    pub rain: Vec<Encounter>,
    pub home: String,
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
    pub fn open(self, visited: &BTreeSet<Route>) -> bool {
        self.data()
            .requires
            .iter()
            .all(|prior| visited.contains(prior))
    }
    pub fn encounter(self, seed: u64, rainy: bool) -> &'static Encounter {
        let d = self.data();
        let pool = if rainy { &d.rain } else { &d.sunny };
        &pool[(seed % pool.len() as u64) as usize]
    }
}
