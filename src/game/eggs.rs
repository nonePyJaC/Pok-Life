use super::*;

pub(crate) const CAPACITY: usize = 3;
pub(crate) const GUARANTEE: u8 = 6;
pub(crate) const INCUBATION: i64 = 600;
pub(crate) const CHANCE: u64 = 15;
pub(crate) const STARTERS: [&str; 3] = ["bulbasaur", "charmander", "squirtle"];
const FIELD: [&str; 3] = ["caterpie", "pidgey", "rattata"];
const SPECIAL: [&str; 2] = ["eevee", "ditto"];
pub(crate) const MYSTERY: &str = "@first";

pub(crate) fn eligible(key: &str) -> bool {
    STARTERS.contains(&key) || FIELD.contains(&key) || SPECIAL.contains(&key)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Egg {
    pub trip: u64,
    pub finder: u64,
    pub origin: Route,
    pub found_at: i64,
    pub species: String,
}

impl Egg {
    pub fn remaining(&self, now: i64) -> i64 {
        (self.found_at.saturating_add(INCUBATION) - now).clamp(0, INCUBATION)
    }
}

// Keep the tier draw independent of the species draw and of the travel reward.
#[cfg(any(windows, test))]
fn draw(seed: u64, c: &Content) -> &'static str {
    let pool: &[&str] = match mix(seed ^ 0x74796572) % 100 {
        0..=59 => &FIELD,
        60..=89 => &STARTERS,
        _ => &SPECIAL,
    };
    let options: Vec<_> = pool
        .iter()
        .copied()
        .filter(|id| c.species.contains_key(*id))
        .collect();
    options[mix(seed ^ 0x666f726d) as usize % options.len()]
}

#[cfg(any(windows, test))]
impl World {
    pub fn start_with(
        &mut self,
        name: &str,
        choice: &str,
        content: &Content,
    ) -> Result<u64, String> {
        if !self.pets.is_empty() {
            return Err("已领取过初始伙伴。".into());
        }
        if choice == MYSTERY {
            let species = draw(self.cursor as u64, content);
            self.welcome(name, species, content, Some("初遇小屋"))
        } else if STARTERS.contains(&choice) {
            self.adopt(name, choice, content)
        } else {
            Err("请选择御三家之一或随机蛋。".into())
        }
    }

    pub fn nursery_full(&self) -> bool {
        self.eggs.len() >= CAPACITY || self.pets.len() + self.eggs.len() >= MAX_PETS
    }

    // Called once per party, only on the return branch that consumes the trip.
    pub(super) fn find_egg(&mut self, trip: &Trip, c: &Content) -> bool {
        if self.nursery_full() {
            return false;
        }
        if self.egg_misses + 1 < GUARANTEE && mix(trip.seed ^ 0x65676773) % 100 >= CHANCE {
            self.egg_misses += 1;
            return false;
        }
        self.egg_misses = 0;
        self.eggs.push(Egg {
            trip: trip.id,
            finder: trip.party[0],
            origin: trip.destination,
            found_at: trip.returns,
            species: draw(trip.seed, c).into(),
        });
        true
    }

    pub fn hatch(&mut self, trip: u64, name: &str, c: &Content) -> Result<u64, String> {
        let index = self
            .eggs
            .iter()
            .position(|e| e.trip == trip)
            .ok_or("找不到这枚蛋。")?;
        let egg = &self.eggs[index];
        if egg.remaining(self.cursor) > 0 {
            return Err("还在孵化中，再等一会儿。".into());
        }
        if !c.species.contains_key(&egg.species) {
            return Err("需要恢复原来的角色资源包，蛋已保留。".into());
        }
        let egg = self.eggs.remove(index);
        match self.welcome(name, &egg.species, c, Some(egg.origin.name())) {
            Ok(id) => {
                let key = format!("{}:{}", egg.finder.min(id), egg.finder.max(id));
                self.relationships.insert(key, 5);
                Ok(id)
            }
            Err(error) => {
                self.eggs.insert(index, egg);
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn odds_match_display_and_never_include_evolved_forms() {
        let c = Content::default();
        let mut counts = [0; 3];
        for seed in 0..10000 {
            let key = draw(seed, &c);
            assert!(eligible(key));
            counts[if FIELD.contains(&key) {
                0
            } else if STARTERS.contains(&key) {
                1
            } else {
                2
            }] += 1;
        }
        for (count, expected) in counts.into_iter().zip([6000i32, 3000, 1000]) {
            assert!((count - expected).abs() < 160);
        }
    }

    #[test]
    fn misses_trigger_guarantee_only_when_room_is_available() {
        let c = Content::default();
        let mut w = World::new(100000);
        let id = w.adopt("伙伴", "sprout", &c).unwrap();
        w.pack_meal("berry", &c).unwrap();
        w.invite(id).unwrap();
        w.advance(100060, &c, false, false, 30, None);
        let mut trip = w.trip.take().unwrap();
        let mut hits = 0;
        for seed in 0..10000 {
            let mut run = w.clone();
            trip.seed = seed;
            if run.find_egg(&trip, &c) {
                hits += 1;
            }
        }
        assert!((1350..1650).contains(&hits));
        trip.seed = (0..100)
            .find(|n| mix(n ^ 0x65676773) % 100 >= CHANCE)
            .unwrap();
        for _ in 1..GUARANTEE {
            assert!(!w.find_egg(&trip, &c));
        }
        assert!(w.find_egg(&trip, &c));
        for _ in 1..MAX_PETS - 1 {
            w.adopt("伙伴", "sprout", &c).unwrap();
        }
        assert!(w.adopt("占位", "sprout", &c).is_err());
        assert!(!w.find_egg(&trip, &c));
        assert_eq!(w.egg_misses, 0);
        w.cursor = trip.returns + INCUBATION;
        assert!(w.hatch(trip.id, "破壳", &c).is_ok());
        assert_eq!(w.pets.len(), MAX_PETS);
    }
}
