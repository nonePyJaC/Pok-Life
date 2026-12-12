use super::*;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Memory {
    pub meals: BTreeMap<String, u32>,
    pub visits: BTreeMap<Route, u32>,
    pub encounters: BTreeSet<String>,
    pub trust: u8,
    pub toy_plays: u32,
    pub bell_plays: u32,
    pub last_care: i64,
    pub last_drink: i64,
    pub next_routine: i64,
    pub last_social: i64,
    pub partner: Option<u64>,
    pub in_bed: bool,
}

#[cfg(any(windows, test))]
impl Pet {
    // These traits are stable for an individual, with small learned adjustments.
    pub fn courage(&self) -> u8 {
        clamp_stat(
            (self.curiosity() as i32 + self.active as i32) / 2 + (mix(self.id ^ 16) % 31) as i32
                - 15
                + self.journeys.min(12) as i32,
        )
    }
    pub fn independence(&self) -> u8 {
        clamp_stat(85 - i32::from(self.social) / 2 + (mix(self.id ^ 17) % 31) as i32 - 15)
    }
    pub fn tidiness(&self) -> u8 {
        20 + (mix(self.id ^ 18) % 61) as u8
    }
    pub fn sensitivity(&self) -> u8 {
        20 + (mix(self.id ^ 19) % 61) as u8
    }
    pub fn laziness(&self) -> u8 {
        clamp_stat(85 - i32::from(self.active) / 2 + (mix(self.id ^ 20) % 31) as i32 - 15)
    }
    pub fn attachment(&self) -> u8 {
        clamp_stat(
            (i32::from(self.social) + 100 - i32::from(self.independence())) / 2
                + i32::from(self.bond) / 4
                + i32::from(self.memory.trust) / 5,
        )
    }
    pub fn likes_bell(&self) -> bool {
        match self.memory.bell_plays.cmp(&self.memory.toy_plays) {
            std::cmp::Ordering::Equal => self.active < 50,
            std::cmp::Ordering::Greater => true,
            std::cmp::Ordering::Less => false,
        }
    }

    pub fn favorite_food(&self) -> &'static str {
        let foods = ["berry", "berry_rice", "bento", "kibble"];
        let natural = foods[(mix(self.id ^ u64::from(self.appetite)) % 3) as usize];
        foods
            .into_iter()
            .max_by_key(|&k| {
                let familiarity = self.memory.meals.get(k).copied().unwrap_or(0).min(12);
                familiarity + if k == natural { 3 } else { 0 }
            })
            .unwrap()
    }
    pub fn favorite_place(&self) -> Option<Route> {
        self.memory
            .visits
            .iter()
            .filter(|(_, n)| **n >= 2)
            .max_by_key(|(_, n)| **n)
            .map(|(r, _)| *r)
    }
    pub fn mood(&self) -> &'static str {
        if self.stats.health < 40. {
            return "不太舒服";
        }
        if self.stats.energy < 33. {
            return "疲惫";
        }
        if self.stats.social > 82. {
            return "想你了";
        }
        if self.stats.mood < 30. {
            return "无聊";
        }
        if self.emotion > 35. || self.activity == Activity::Play {
            return "兴奋";
        }
        if self.emotion < -30. {
            return "生气";
        }
        if self.emotion < -5. {
            return "有点怕";
        }
        if self.social < 42 && self.emotion > 0.5 {
            return "害羞";
        }
        if self.emotion > 9. {
            return "开心";
        }
        if self.activity == Activity::Walk {
            return "好奇";
        }
        if self.stats.satiety > 75. {
            return "满足";
        }
        "平静"
    }

    pub(super) fn drink(&mut self, now: i64) {
        self.memory.last_drink = now;
        self.activity = Activity::Drink;
        self.until = now + 4;
        self.stats.health = (self.stats.health + 2.).min(100.);
        self.response = "咕噜咕噜，喝了几口清水。".into();
    }

    pub(super) fn go_home(&mut self, now: i64) {
        self.activity = Activity::Home;
        self.until = now + 45;
        self.memory.next_routine = self.memory.next_routine.max(now + 180);
        self.response = "回小屋趴一会儿，过会儿就回桌面。".into();
    }

    // Only choose at action boundaries. Needs are settled once at the start.
    pub(super) fn daily_activity(&mut self, now: i64) -> Option<&'static str> {
        if self.stats.satiety < 35. || now < self.memory.next_routine {
            return None;
        }
        let roll = mix(self.id.rotate_left(17) ^ now as u64) % 100;
        let clean = 37. + f64::from(self.tidiness()) * 0.4;
        let event = if self.stats.cleanliness < clean && roll < 65 {
            self.stats.cleanliness = (self.stats.cleanliness + 4.).min(100.);
            self.activity = Activity::Groom;
            self.until = now + 6;
            self.response = "悄悄把乱糟糟的毛理顺了。".into();
            "groom"
        } else if now.saturating_sub(self.memory.last_drink) >= 600 && roll < 10 {
            self.drink(now);
            "drink"
        } else if self.stats.health < 40. || self.stats.energy < 50. || roll == 11 {
            self.go_home(now);
            "home"
        } else if self.stats.mood < 60.
            && self.stats.energy > 60.
            && roll < 20 + u64::from(self.active) / 2
        {
            self.stats.energy -= 3.;
            self.stats.mood = (self.stats.mood + 5.).min(100.);
            self.memory.partner = None;
            self.activity = Activity::Play;
            self.until = now + 6;
            self.response = "自己找了个角落玩起了跳格子。".into();
            "solo_play"
        } else {
            return None;
        };
        self.memory.next_routine = now + 180 + (mix(self.id ^ now as u64) % 120) as i64;
        Some(event)
    }
}

#[cfg(any(windows, test))]
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Together {
    Play,
    Rest,
    Gift,
    Quarrel,
    MakeUp,
}

#[cfg(any(windows, test))]
impl World {
    pub fn raining(&self) -> bool {
        rain_event(mix((self.cursor / 1800) as u64))
    }

    pub fn companion(&self, id: u64) -> Option<&Pet> {
        let pet = self.pet(id).ok()?;
        if !matches!(pet.activity, Activity::Play | Activity::Rest) || self.away(id) {
            return None;
        }
        let other = self.pet(pet.memory.partner?).ok()?;
        (other.id != id
            && other.memory.partner == Some(id)
            && other.activity == pet.activity
            && other.until == pet.until
            && !self.away(other.id))
        .then_some(other)
    }

    pub fn together(
        &mut self,
        a: u64,
        b: u64,
        action: Together,
        c: &Content,
    ) -> Result<String, String> {
        if a == b {
            return Err("选另一位伙伴吧。".into());
        }
        let key = format!("{}:{}", a.min(b), a.max(b));
        let strained = self.quarrels.contains(&key);
        if strained && action != Together::MakeUp {
            return Err("它们刚刚闹了别扭，先和好吧。".into());
        }
        if !strained && action == Together::MakeUp {
            return Err("它们相处得很好。".into());
        }
        for id in [a, b] {
            let pet = self.pet(id)?;
            if self.away(id) || pet.activity == Activity::Sleep {
                return Err(format!("等{}回家、醒来后再邀请。", pet.name));
            }
            if action != Together::MakeUp
                && pet.memory.last_social != 0
                && self.cursor.saturating_sub(pet.memory.last_social) < 60
            {
                return Err(format!("{}想自己歇一会儿。", pet.name));
            }
            if action == Together::Play
                && (pet.stats.energy < 35. || pet.stats.satiety < 30. || pet.stats.health < 40.)
            {
                return Err(format!("{}现在没力气玩。", pet.name));
            }
        }
        let (kind, delta, message) = match action {
            Together::Play => ("pair_play", 4, "一起追着小球玩"),
            Together::Rest => ("pair_rest", 2, "一起靠在窗边打盹"),
            Together::Gift => {
                if self.available("berry") == 0 {
                    return Err("需要一颗可用树果作为礼物。".into());
                }
                *self.inventory.get_mut("berry").unwrap() -= 1;
                ("present", 5, "分享了一颗树果")
            }
            Together::Quarrel => {
                self.quarrels.insert(key.clone());
                ("quarrel", -1, "为抢玩具闹了点别扭")
            }
            Together::MakeUp => {
                self.quarrels.remove(&key);
                ("make_up", 2, "碰了碰鼻子，和好啦")
            }
        };
        let affinity = self.relationships.entry(key).or_default();
        *affinity = clamp_stat(i32::from(*affinity) + delta);
        for (id, other) in [(a, b), (b, a)] {
            let name = self.pet(other)?.name.clone();
            let pet = self.pets.iter_mut().find(|p| p.id == id).unwrap();
            pet.memory.last_social = self.cursor;
            pet.memory.partner = Some(other);
            pet.last_greeting = Some(self.cursor);
            pet.response = format!("和{name}{message}。");
            pet.stats.social = (pet.stats.social - 9.).max(0.);
            pet.stats.mood = (pet.stats.mood + f64::from(delta)).clamp(0., 100.);
            pet.emotion = (pet.emotion + f64::from(delta) * 3.).clamp(-100., 100.);
            if action == Together::Play {
                pet.activity = Activity::Play;
                pet.until = self.cursor + 9;
                pet.stats.energy -= 5.;
                pet.experience = pet.experience.saturating_add(2);
            } else if action == Together::Rest {
                pet.activity = Activity::Rest;
                pet.until = self.cursor + 18;
                pet.stats.energy = (pet.stats.energy + 5.).min(100.);
            } else if action == Together::Gift && id == b {
                pet.stats.satiety = (pet.stats.satiety + 12.).min(100.);
            }
            self.record(c, id, kind, &name, false, None, self.cursor);
            self.evolve(id, c);
        }
        Ok(format!(
            "{}和{}{message}。",
            self.pet(a)?.name,
            self.pet(b)?.name
        ))
    }
}

#[cfg(any(windows, test))]
impl crate::content::Evolution {
    pub fn check(&self, pet: &Pet, at: i64, offset: i64) -> Result<(), String> {
        if pet.experience < self.experience || pet.bond < self.bond {
            return Err(format!(
                "成长 {}/{}，亲密 {}/{}，再陪伴一段时间吧。",
                pet.experience, self.experience, pet.bond, self.bond
            ));
        }
        if pet.journeys < self.journeys {
            return Err(format!("还需要旅行 {} 次。", self.journeys - pet.journeys));
        }
        if let Some(route) = self.route {
            if pet.memory.visits.get(&route).copied().unwrap_or(0) == 0 {
                return Err(format!("还需要到访{}。", route.name()));
            }
        }
        if self
            .encounter
            .as_ref()
            .is_some_and(|key| !pet.memory.encounters.contains(key))
        {
            return Err("还没有遇见对应的旅行事件。".into());
        }
        if let Some([start, end]) = self.hours {
            let hour = crate::clock::civil(at, offset).3 as u8;
            let outside = if start < end {
                hour < start || hour >= end
            } else {
                hour < start && hour >= end
            };
            if outside {
                return Err(format!("适合进化的时间是 {start} 点至 {end} 点。"));
            }
        }
        Ok(())
    }
}
