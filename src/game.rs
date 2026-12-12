pub(crate) use crate::travel::{Route, WallGift};
#[cfg(any(windows, test))]
use crate::{content::Content, sprite::Pose};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[cfg(any(windows, test))]
const OFFLINE_LIMIT: i64 = 8 * 3600;
const MAX_PETS: usize = 8;
const MAX_MESS: usize = 5;
#[cfg(any(windows, test))]
const MAX_NOTES: usize = 400;
pub(crate) const SAVE_VERSION: u32 = 8;
pub(crate) mod eggs;
mod life;
pub(crate) use life::Memory;
#[cfg(any(windows, test))]
pub(crate) use life::Together;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub(crate) enum Activity {
    #[default]
    Idle,
    Walk,
    Groom,
    Drink,
    Play,
    Rest,
    Home,
    Sleep,
    Wake,
}

#[cfg(any(windows, test))]
impl Activity {
    pub fn pose(self) -> Pose {
        match self {
            Self::Idle => Pose::Idle,
            Self::Walk => Pose::Walk,
            Self::Groom | Self::Drink => Pose::Eat,
            Self::Play => Pose::Hop,
            Self::Rest | Self::Home => Pose::Idle,
            Self::Sleep => Pose::Sleep,
            Self::Wake => Pose::Wake,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "待机",
            Self::Walk => "散步",
            Self::Groom => "梳理毛发",
            Self::Drink => "喝水",
            Self::Play => "玩耍",
            Self::Rest => "坐下休息",
            Self::Home => "回小屋休息",
            Self::Sleep => "睡觉",
            Self::Wake => "醒来",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Stats {
    pub satiety: f64,
    pub energy: f64,
    pub cleanliness: f64,
    pub mood: f64,
    pub health: f64,
    pub bowel: f64,
    pub social: f64,
}

pub(crate) fn clamp_stat(value: i32) -> u8 {
    value.clamp(0, 100) as u8
}

impl Stats {
    pub fn status_lines(&self) -> String {
        format!(
            "饱腹 {:.0}    体力 {:.0}\r\n清洁 {:.0}    心情 {:.0}",
            self.satiety, self.energy, self.cleanliness, self.mood
        )
    }
}

impl Default for Stats {
    fn default() -> Self {
        Self {
            satiety: 64.0,
            energy: 72.0,
            cleanliness: 76.0,
            mood: 74.0,
            health: 95.0,
            bowel: 24.0,
            social: 32.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Pet {
    pub id: u64,
    pub name: String,
    pub species: String,
    pub active: u8,
    pub social: u8,
    pub appetite: u8,
    pub bond: u8,
    pub emotion: f64,
    pub stats: Stats,
    pub activity: Activity,
    pub until: i64,
    pub last_pet: i64,
    #[serde(default)]
    pub last_greeting: Option<i64>,
    pub experience: u32,
    #[serde(default)]
    pub journeys: u32,
    #[serde(default)]
    pub memory: Memory,
    pub response: String,
}

#[cfg(any(windows, test))]
impl Pet {
    fn fit_to_travel(&self) -> Result<(), String> {
        if matches!(
            self.activity,
            Activity::Play | Activity::Rest | Activity::Groom | Activity::Drink | Activity::Home
        ) {
            return Err("正在忙，等这次活动结束再出门吧。".into());
        }
        if self.activity == Activity::Sleep {
            return Err("它睡着了，等醒来再出发。".into());
        }
        if self.stats.energy < 57.0 {
            return Err("体力不足，先休息一会儿。".into());
        }
        if self.stats.health < 65.0 {
            return Err("身体不舒服，先在家休养。".into());
        }
        if self.stats.satiety < 42.0 {
            return Err("肚子饿了，先喂它吃一餐。".into());
        }
        Ok(())
    }

    pub fn curiosity(&self) -> u8 {
        let baseline = if self.species == "eevee" { 76 } else { 52 };
        clamp_stat(baseline + (mix(self.id) % 35) as i32 - 17)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub pet: u64,
    pub at: i64,
    pub kind: String,
    pub place: String,
    pub text: String,
    pub count: u32,
    pub important: bool,
    pub postcard: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipt: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Trip {
    pub id: u64,
    #[serde(default)]
    pub destination: Route,
    #[serde(default = "default_supply")]
    pub supply: String,
    #[serde(default)]
    pub invited_by_player: bool,
    #[serde(default)]
    pub notes_written: u8,
    #[serde(default)]
    pub drawn: Option<crate::travel::Encounter>,
    pub party: Vec<u64>,
    pub departed: i64,
    pub returns: i64,
    pub seed: u64,
    pub rainy: bool,
    pub observed: bool,
}

fn default_supply() -> String {
    "berry".into()
}

#[cfg(any(windows, test))]
impl Trip {
    fn checkpoint(&self, index: u8) -> i64 {
        self.departed + (self.returns - self.departed) * i64::from(index) / 3
    }

    pub fn stage(&self, now: i64) -> u8 {
        if now >= self.checkpoint(2) {
            2
        } else if now >= self.checkpoint(1) {
            1
        } else {
            0
        }
    }

    fn encounter(&self) -> &crate::travel::Encounter {
        self.drawn
            .as_ref()
            .unwrap_or_else(|| self.destination.encounter(self.seed, self.rainy))
    }

    fn note_key(&self, stage: u8) -> &str {
        match stage {
            0 => "trip_depart",
            1 => &self.encounter().note,
            _ => &self.destination.data().home,
        }
    }

    pub fn public_note(&self) -> &'static str {
        if self.observed {
            &self.destination.data().field_message
        } else {
            "它背着行囊出门了。等一等它的消息吧。"
        }
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct Dex {
    pub first_seen: i64,
    #[serde(default)]
    pub place: String,
    pub adopted: bool,
    pub evolved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Discovery {
    pub place: String,
    pub at: Option<i64>,
}

#[derive(Copy, Clone)]
pub(crate) enum Trade {
    Buy,
    Sell,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct World {
    pub schema_version: u32,
    pub pets: Vec<Pet>,
    pub cursor: i64,
    pub serial: u64,
    #[serde(default)]
    pub eggs: Vec<eggs::Egg>,
    #[serde(default)]
    pub egg_misses: u8,
    pub inventory: BTreeMap<String, u32>,
    #[serde(default)]
    pub coins: u32,
    #[serde(default)]
    pub protected: BTreeSet<String>,
    #[serde(default)]
    pub discoveries: BTreeMap<String, Discovery>,
    pub mess: Vec<u64>,
    pub environmental_cleanliness: u8,
    pub packed: Option<String>,
    #[serde(default)]
    pub invited: Option<u64>,
    #[serde(default)]
    pub ready_at: i64,
    #[serde(default)]
    pub visited: BTreeSet<Route>,
    #[serde(default)]
    pub wall: [Option<WallGift>; 2],
    #[serde(default)]
    pub furniture_flipped: bool,
    #[serde(default)]
    pub plant_day: Option<i64>,
    #[serde(default)]
    pub quarrels: BTreeSet<String>,
    pub trip: Option<Trip>,
    pub next_trip: i64,
    pub diary: Vec<Entry>,
    pub dex: BTreeMap<String, Dex>,
    pub relationships: BTreeMap<String, u8>,
    pub display_case: Option<String>,
    #[serde(default)]
    pub last_forage: Option<i64>,
}

#[cfg(any(windows, test))]
#[derive(Debug, Copy, Clone)]
pub(crate) enum Food {
    Berry,
    Kibble,
    Bento,
    Rice,
}
#[cfg(any(windows, test))]
impl Food {
    pub fn key(self) -> &'static str {
        match self {
            Self::Berry => "berry",
            Self::Kibble => "kibble",
            Self::Bento => "bento",
            Self::Rice => "berry_rice",
        }
    }
}
#[derive(Debug, Copy, Clone)]
#[cfg(any(windows, test))]
pub(crate) enum Care {
    Pet,
    Feed(Food),
    Bath,
    HerbalBath,
    Sleep,
    Toy,
    Bell,
    Drink,
    Plant,
    Home,
}

impl World {
    pub fn new(now: i64) -> Self {
        Self {
            schema_version: SAVE_VERSION,
            pets: Vec::new(),
            cursor: now,
            serial: 0,
            eggs: Vec::new(),
            egg_misses: 0,
            inventory: BTreeMap::new(),
            coins: 0,
            protected: BTreeSet::new(),
            discoveries: BTreeMap::new(),
            mess: Vec::new(),
            environmental_cleanliness: 100,
            packed: None,
            invited: None,
            ready_at: 0,
            visited: BTreeSet::new(),
            wall: [None; 2],
            furniture_flipped: false,
            plant_day: None,
            quarrels: BTreeSet::new(),
            trip: None,
            next_trip: now,
            diary: Vec::new(),
            dex: BTreeMap::new(),
            relationships: BTreeMap::new(),
            display_case: None,
            last_forage: None,
        }
    }
}

#[cfg(any(windows, test))]
impl World {
    pub fn pet(&self, id: u64) -> Result<&Pet, String> {
        self.pets
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| "找不到这只宠物。".into())
    }

    fn id(&mut self) -> u64 {
        self.serial += 1;
        self.serial
    }

    pub fn adopt(&mut self, name: &str, species: &str, content: &Content) -> Result<u64, String> {
        self.welcome(name, species, content, None)
    }

    fn welcome(
        &mut self,
        name: &str,
        species: &str,
        content: &Content,
        origin: Option<&str>,
    ) -> Result<u64, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 24 || name.chars().any(char::is_control) {
            return Err("请输入 1–24 个字符作为名字。".into());
        }
        if self.pets.len() + self.eggs.len() >= MAX_PETS {
            return Err("小屋的 8 个位置已满，孵化中的蛋也会预留位置。".into());
        }
        let species_data = content.species.get(species).ok_or("找不到物种配置。")?;
        if self.pets.is_empty() {
            self.receive("berry", 3, "领养礼物", self.cursor);
        }
        let id = self.id();
        let seed = mix(id ^ self.cursor as u64);
        let trait_at =
            |base, offset| clamp_stat(i32::from(base) + ((seed >> offset) % 31u64) as i32 - 15);
        let pet = Pet {
            id,
            name: name.into(),
            species: species.into(),
            stats: Stats::default(),
            active: trait_at(species_data.activity, 0),
            social: trait_at(species_data.sociability, 12),
            appetite: trait_at(species_data.appetite, 24),
            bond: 0,
            emotion: 0.0,
            experience: 0,
            journeys: 0,
            activity: Activity::Idle,
            until: self.cursor + 2,
            last_pet: 0,
            last_greeting: None,
            memory: Memory::default(),
            response: if species == "ditto" {
                format!("{name} 已加入你的桌面。")
            } else {
                "第一次见面。".into()
            },
        };
        self.pets.push(pet);
        self.dex
            .entry(species.into())
            .or_insert(Dex {
                first_seen: self.cursor,
                place: origin.unwrap_or("桌面").into(),
                ..Dex::default()
            })
            .adopted = true;
        if let Some(place) = origin {
            self.record(content, id, "hatch", place, true, None, self.cursor);
        } else {
            self.record(content, id, "adopt", "桌面", true, None, self.cursor);
        }
        Ok(id)
    }

    pub fn away(&self, id: u64) -> bool {
        self.trip.as_ref().is_some_and(|t| t.party.contains(&id))
    }

    pub fn arrival(&self, id: u64, action: Care, content: &Content) -> Result<(), String> {
        let pet = self.pet(id)?;
        if self.away(id) {
            return Err("宠物还在旅行。".into());
        }
        if pet.activity == Activity::Sleep && !matches!(action, Care::Sleep) {
            return Err("睡着了，醒来再试。".into());
        }
        match action {
            Care::Feed(food) => {
                let key = food.key();
                let favorite = key == pet.favorite_food();
                if pet.stats.health < 40.0 && pet.stats.satiety > 45.0 && key != "kibble" {
                    return Err("不太舒服，想先吃些清淡的基础口粮。".into());
                }
                if !favorite && pet.emotion < -35.0 && pet.stats.satiety > 60.0 {
                    return Err(format!(
                        "心情不太好，想吃{}。",
                        content.items[pet.favorite_food()].name
                    ));
                }
                if pet.stats.satiety
                    >= (82.0 + f64::from(pet.appetite) / 12.0 + if favorite { 3.0 } else { 0.0 })
                        .min(93.0)
                {
                    return Err("已经吃饱了。".into());
                }
                if content.items.get(key).and_then(|item| item.meal).is_none()
                    || (key != "kibble" && self.available(key) == 0)
                {
                    return Err("没有这份食物。".into());
                }
            }
            Care::Bath | Care::HerbalBath if pet.stats.cleanliness >= 91.0 && pet.social < 65 => {
                return Err("身上还干净，暂时不想洗澡。".into())
            }
            Care::Pet if pet.emotion < -40. && pet.memory.trust < 10 => {
                return Err("有点不高兴，想先安静一会儿。".into())
            }
            Care::Drink
                if self.cursor.saturating_sub(pet.memory.last_drink) < 60
                    && pet.memory.last_drink > 0 =>
            {
                return Err("刚喝过水，先歇一会儿。".into())
            }
            Care::Plant
                if self.plant_day == Some(crate::clock::day(self.cursor, content.utc_offset)) =>
            {
                return Err("今天已经浇过水了，明天再来看它吧。".into())
            }
            Care::Toy | Care::Bell if pet.stats.energy < 15.0 => {
                return Err("太累了，想先休息。".into())
            }
            _ => {}
        }
        Ok(())
    }

    pub fn care(&mut self, id: u64, action: Care, content: &Content) -> Result<(), String> {
        self.arrival(id, action, content)?;
        let index = self.pets.iter().position(|p| p.id == id).unwrap();
        let now = self.cursor;
        let pet = &mut self.pets[index];
        let before: Vec<_> = Route::all().filter(|r| r.accessible(pet)).collect();
        let kind;
        let mut place = "家";
        match action {
            Care::Pet => {
                if now - pet.last_pet < 2 {
                    return Err("让它歇一会儿。".into());
                }
                let gain = if now - pet.last_pet < 22 { 1 } else { 4 };
                pet.last_pet = now;
                pet.bond = pet.bond.saturating_add(gain).min(100);
                pet.emotion = (pet.emotion
                    + f64::from(gain) * (2. + f64::from(pet.sensitivity()) / 50.))
                    .min(100.0);
                pet.stats.mood = (pet.stats.mood + f64::from(gain)).min(100.0);
                pet.stats.social = (pet.stats.social - f64::from(gain) * 3.0).max(0.0);
                pet.response = if pet.social < 42 {
                    "有点害羞，耳朵动了动。"
                } else {
                    "眯起眼睛，觉得很舒服。"
                }
                .into();
                kind = "pet";
            }
            Care::Feed(food) => {
                let item = food.key();
                if item != "kibble" {
                    *self.inventory.entry(item.into()).or_default() -= 1;
                }
                pet.stats.satiety =
                    (pet.stats.satiety + f64::from(content.items[item].meal.unwrap())).min(100.0);
                pet.stats.bowel = (pet.stats.bowel
                    + f64::from(content.items[item].meal.unwrap()) * 0.7)
                    .min(100.0);
                let favorite = pet.favorite_food() == item;
                let times = pet.memory.meals.entry(item.into()).or_default();
                *times = times.saturating_add(1);
                place = &content.items[item].name;
                if favorite {
                    pet.stats.mood = (pet.stats.mood + 5.).min(100.);
                    pet.emotion = (pet.emotion + 9.).min(100.);
                    pet.response = format!("最喜欢的{place}！吃得一点也没剩。");
                    kind = "favorite_meal";
                } else {
                    pet.response = format!("吃完了一份{place}。");
                    kind = "feed";
                }
            }
            Care::Bath | Care::HerbalBath => {
                let herbal = matches!(action, Care::HerbalBath);
                pet.stats.cleanliness =
                    (pet.stats.cleanliness + if herbal { 28. } else { 37. }).min(100.0);
                pet.emotion =
                    (pet.emotion + if pet.social >= 50 { 8.0 } else { -3.0 }).clamp(-100.0, 100.0);
                pet.response = if herbal {
                    pet.stats.mood = (pet.stats.mood + 8.).min(100.);
                    "草木的清香让它放松了下来。"
                } else if pet.social >= 50 {
                    "洗好啦，抖了抖水珠。"
                } else {
                    "洗好啦，想自己待一会儿。"
                }
                .into();
                kind = "bath";
            }
            Care::Sleep => {
                pet.memory.in_bed = true;
                pet.activity = Activity::Sleep;
                pet.until = now + 30;
                pet.response = "在床上睡下了。".into();
                return Ok(());
            }
            Care::Toy | Care::Bell => {
                let bell = matches!(action, Care::Bell);
                let favorite = bell == pet.likes_bell();
                pet.stats.energy = (pet.stats.energy - if bell { 4. } else { 8. }).max(0.0);
                let joy = if bell { 8. } else { 12. };
                pet.stats.mood = (pet.stats.mood + joy + if favorite { 3. } else { 0. }).min(100.0);
                pet.stats.social = (pet.stats.social - 10.0).max(0.0);
                pet.memory.partner = None;
                pet.activity = Activity::Play;
                pet.until = now + 6;
                if bell {
                    pet.memory.bell_plays = pet.memory.bell_plays.saturating_add(1);
                    pet.response = "轻轻拨了一下铃铛，又凑过去听了听。".into();
                    kind = "bell";
                } else {
                    pet.memory.toy_plays = pet.memory.toy_plays.saturating_add(1);
                    pet.response = "追着玩具球转了好几圈。".into();
                    kind = "toy";
                }
            }
            Care::Drink => {
                pet.drink(now);
                kind = "drink";
            }
            Care::Plant => {
                self.plant_day = Some(crate::clock::day(now, content.utc_offset));
                pet.stats.mood = (pet.stats.mood + 6.).min(100.);
                pet.response = "一起给窗边的盆栽浇了水，叶子又挺起来了。".into();
                kind = "plant";
            }
            Care::Home => {
                if pet.activity == Activity::Home {
                    pet.activity = Activity::Idle;
                    pet.until = now + 2;
                    pet.response = "回到桌面，准备出发探索。".into();
                } else {
                    pet.go_home(now);
                }
                return Ok(());
            }
        }
        pet.experience = pet.experience.saturating_add(3);
        if pet.memory.last_care == 0 || now.saturating_sub(pet.memory.last_care) >= 60 {
            pet.memory.trust = pet.memory.trust.saturating_add(1).min(100);
            pet.memory.last_care = now;
        }
        self.record(content, id, kind, place, false, None, now);
        self.evolve(id, content);
        let unlocked: Vec<_> = Route::all()
            .filter(|r| r.accessible(&self.pets[index]) && !before.contains(r))
            .collect();
        for route in unlocked {
            self.record(
                content,
                id,
                "map_discovery",
                &route.data().region,
                true,
                None,
                now,
            );
        }
        Ok(())
    }

    fn evolve(&mut self, id: u64, content: &Content) {
        let pet = self.pets.iter_mut().find(|p| p.id == id).unwrap();
        if let Some(rule) = content
            .species
            .get(&pet.species)
            .and_then(|s| s.evolution.as_ref())
        {
            if rule.check(pet, self.cursor, content.utc_offset).is_ok() {
                self.change_form(id, &rule.into, content);
            }
        }
    }

    fn change_form(&mut self, id: u64, into: &str, content: &Content) {
        let pet = self.pets.iter_mut().find(|p| p.id == id).unwrap();
        let target = &content.species[into].name;
        pet.species = into.into();
        pet.response = format!("成长为了{target}！");
        self.dex
            .entry(into.into())
            .or_insert(Dex {
                first_seen: self.cursor,
                place: "进化".into(),
                ..Dex::default()
            })
            .evolved = true;
        self.record(content, id, "evolve", target, true, None, self.cursor);
    }

    pub fn grow_with(&mut self, id: u64, key: &str, content: &Content) -> Result<String, String> {
        let pet = self.pet(id)?;
        let name = pet.name.clone();
        if self.away(id) || pet.activity == Activity::Sleep {
            return Err(format!("等{name}回家、醒来后再用吧。"));
        }
        if self.available(key) == 0 {
            return Err("没有可用的成长物品，先检查库存和收藏保护。".into());
        }
        let item = content.items.get(key).ok_or("找不到物品。")?;
        let message = if let Some(rule) = &item.stone {
            if pet.species != "eevee" {
                return Err("这块进化石需要交给伊布。".into());
            }
            rule.check(pet, self.cursor, content.utc_offset)?;
            let target = content
                .species
                .get(&rule.into)
                .ok_or("请先安装对应伊布进化形态的本地资源包。")?;
            self.change_form(id, &rule.into, content);
            format!("{name}用{}进化成了{}。", item.name, target.name)
        } else {
            if item.growth == 0 {
                return Err("这件物品不能用于成长。".into());
            }
            let before: Vec<_> = Route::all().filter(|r| r.accessible(pet)).collect();
            let experience = pet
                .experience
                .checked_add(item.growth)
                .ok_or("成长值已到上限。")?;
            self.pets
                .iter_mut()
                .find(|p| p.id == id)
                .unwrap()
                .experience = experience;
            self.record(content, id, "grow", &item.name, false, None, self.cursor);
            self.evolve(id, content);
            let unlocked: Vec<_> = Route::all()
                .filter(|r| r.accessible(self.pet(id).unwrap()) && !before.contains(r))
                .collect();
            for route in unlocked {
                self.record(
                    content,
                    id,
                    "map_discovery",
                    &route.data().region,
                    true,
                    None,
                    self.cursor,
                );
            }
            format!("{name}用了{}，成长 +{}。", item.name, item.growth)
        };
        *self.inventory.get_mut(key).unwrap() -= 1;
        Ok(message)
    }

    pub fn quantity(&self, key: &str) -> u32 {
        self.inventory.get(key).copied().unwrap_or(0)
    }

    pub fn ready_to_greet(&self, id: u64) -> bool {
        !self.away(id)
            && self.pet(id).is_ok_and(|p| {
                matches!(p.activity, Activity::Idle | Activity::Walk)
                    && p.stats.energy >= 35.0
                    && p.stats.satiety >= 30.0
                    && p.last_greeting
                        .is_none_or(|last| self.cursor.saturating_sub(last) >= 180)
            })
    }

    pub fn greet(&mut self, a: u64, b: u64, content: &Content) -> Result<(), String> {
        if a == b || !self.ready_to_greet(a) || !self.ready_to_greet(b) {
            return Err("现在不方便打招呼。".into());
        }
        let key = format!("{}:{}", a.min(b), a.max(b));
        if self.quarrels.contains(&key) {
            return self.together(a, b, Together::MakeUp, content).map(|_| ());
        }
        if self.relationships.get(&key).copied().unwrap_or(0) > 0 {
            let (first, second) = (self.pet(a)?, self.pet(b)?);
            let roll = mix(a ^ b.rotate_left(23) ^ self.cursor as u64) % 100;
            let social = (u64::from(first.social) + u64::from(second.social)) / 2;
            let action = if first.stats.energy.min(second.stats.energy) < 46. {
                Some(Together::Rest)
            } else if first.stats.mood.min(second.stats.mood) < 30. && roll < 18 {
                Some(Together::Quarrel)
            } else if first.stats.health.min(second.stats.health) >= 40. && roll < social {
                Some(Together::Play)
            } else {
                None
            };
            if let Some(action) = action {
                return self.together(a, b, action, content).map(|_| ());
            }
        }
        let affinity = self.relationships.entry(key).or_default();
        let first = *affinity == 0;
        *affinity = affinity.saturating_add(if first { 1 } else { 2 }).min(100);
        let kind = if first { "first_greeting" } else { "greeting" };
        for (id, other) in [(a, b), (b, a)] {
            let name = self.pet(other)?.name.clone();
            let pet = self.pets.iter_mut().find(|p| p.id == id).unwrap();
            pet.last_greeting = Some(self.cursor);
            pet.stats.social = (pet.stats.social - 8.0).max(0.0);
            pet.stats.mood = (pet.stats.mood + 2.0).min(100.0);
            pet.experience = pet.experience.saturating_add(1);
            pet.response = format!("和{name}碰了碰鼻尖。");
            self.record(content, id, kind, &name, first, None, self.cursor);
            self.evolve(id, content);
        }
        Ok(())
    }

    pub fn closest_friend(&self, id: u64) -> Option<(&str, u8)> {
        self.pets
            .iter()
            .filter(|p| p.id != id)
            .filter_map(|p| {
                let key = format!("{}:{}", id.min(p.id), id.max(p.id));
                self.relationships
                    .get(&key)
                    .copied()
                    .filter(|v| *v > 0)
                    .map(|v| (p.name.as_str(), v))
            })
            .max_by_key(|(_, v)| *v)
    }

    pub fn hang_gift(&mut self, slot: usize, gift: Option<WallGift>) -> Result<String, String> {
        if slot >= self.wall.len() {
            return Err("找不到这个挂位。".into());
        }
        if let Some(g) = gift {
            if !self.visited.contains(&g.route()) {
                return Err(format!("从{}归来后可获得{}。", g.route().name(), g.name()));
            }
            for hook in &mut self.wall {
                if *hook == gift {
                    *hook = None;
                }
            }
        }
        self.wall[slot] = gift;
        Ok(match gift {
            Some(g) => format!("{}已挂好。", g.name()),
            None => "挂饰已收好。".into(),
        })
    }

    pub fn can_forage(&self, content: &Content) -> bool {
        self.quantity("berry") == 0
            && self.packed.is_none()
            && self.trip.is_none()
            && self.last_forage.is_none_or(|prev| {
                crate::clock::day(prev, content.utc_offset)
                    < crate::clock::day(self.cursor, content.utc_offset)
            })
    }

    pub fn forage(&mut self, id: u64, content: &Content) -> Result<(), String> {
        self.pet(id)?;
        if self.can_forage(content) {
            self.receive("berry", 1, "桌面拾取", self.cursor);
            self.last_forage = Some(self.cursor);
            self.record(content, id, "forage", "桌面", false, None, self.cursor);
        }
        Ok(())
    }

    pub fn available(&self, key: &str) -> u32 {
        self.quantity(key).saturating_sub(u32::from(
            self.protected.contains(key) || self.display_case.as_deref() == Some(key),
        ))
    }

    fn receive(&mut self, key: &str, count: u32, place: &str, at: i64) {
        *self.inventory.entry(key.into()).or_default() += count;
        self.discoveries
            .entry(key.into())
            .or_insert_with(|| Discovery {
                place: place.into(),
                at: Some(at),
            });
    }

    pub fn protect(&mut self, key: &str, content: &Content) -> Result<String, String> {
        let item = content.items.get(key).ok_or("找不到物品。")?;
        if self.protected.remove(key) {
            return Ok(format!("已解除{}的收藏保护。", item.name));
        }
        if self.quantity(key) == 0 {
            return Err("背包里没有可保留的实物。".into());
        }
        self.protected.insert(key.into());
        Ok(format!("已留下一件{}作为收藏。", item.name))
    }

    pub fn trade(
        &mut self,
        side: Trade,
        key: &str,
        count: u32,
        content: &Content,
    ) -> Result<String, String> {
        let item = content.items.get(key).ok_or("找不到物品。")?;
        if count == 0 {
            return Err("请选择交易数量。".into());
        }
        match side {
            Trade::Sell => {
                if item.sell == 0 {
                    return Err("收购摊不收这件物品。".into());
                }
                if count > self.available(key) {
                    return Err("可出售的数量不足；展示或收藏的一件会留下。".into());
                }
                let total = item.sell.checked_mul(count).ok_or("交易数量过大。")?;
                let coins = self.coins.checked_add(total).ok_or("余额已到上限。")?;
                *self.inventory.get_mut(key).unwrap() -= count;
                self.coins = coins;
                Ok(format!("售出{} ×{count}，收入 {total} 枚。", item.name))
            }
            Trade::Buy => {
                let price = item.buy.ok_or("摊位没有这种商品。")?;
                let total = price.checked_mul(count).ok_or("交易数量过大。")?;
                if self.coins < total {
                    return Err(format!("还差 {} 枚。", total - self.coins));
                }
                let room = 1_000_000u32
                    .saturating_sub(self.quantity(key))
                    .saturating_sub(u32::from(self.packed.as_deref() == Some(key)));
                if count > room {
                    return Err("背包空间不足。".into());
                }
                self.receive(key, count, "食材摊", self.cursor);
                self.coins -= total;
                Ok(format!("买入{} ×{count}，花费 {total} 枚。", item.name))
            }
        }
    }

    pub fn cook(&mut self, dish: &str, content: &Content) -> Result<(), String> {
        let recipe = content.recipes.get(dish).ok_or("找不到食谱。")?;
        for (key, count) in &recipe.ingredients {
            if key != "kibble" && self.available(key) < *count {
                return Err(format!(
                    "还缺 {} 份{}。{}",
                    count - self.available(key),
                    content.items[key].name,
                    recipe.hint
                ));
            }
        }
        if self.quantity(dish) >= 1_000_000 {
            return Err("背包里的料理已满。".into());
        }
        for (key, count) in &recipe.ingredients {
            if key != "kibble" {
                *self.inventory.get_mut(key).expect("verified ingredients") -= count;
            }
        }
        self.receive(dish, 1, "小屋厨房", self.cursor);
        Ok(())
    }

    pub fn pack_meal(&mut self, key: &str, content: &Content) -> Result<String, String> {
        if self.trip.is_some() {
            return Err("旅行归来后才能整理行囊。".into());
        }
        if !content.items.get(key).is_some_and(|i| i.travel) || self.available(key) == 0 {
            return Err("没有这份旅行食物，可以先备餐。".into());
        }
        if let Some(old) = self.packed.replace(key.into()) {
            *self.inventory.entry(old).or_default() += 1;
        }
        *self.inventory.get_mut(key).unwrap() -= 1;
        self.invited = None;
        self.ready_at = self.cursor + 5 + (mix(self.serial ^ self.cursor as u64) % 24) as i64;
        Ok(format!(
            "已装入{}，等它自己出发，也可以送它出门。",
            content.items[key].name
        ))
    }

    pub fn unpack(&mut self) -> Result<String, String> {
        let key = self.packed.take().ok_or("行囊是空的。")?;
        *self.inventory.entry(key).or_default() += 1;
        self.invited = None;
        self.ready_at = 0;
        Ok("已撤回行囊，食物已放回背包。".into())
    }

    pub fn invite(&mut self, id: u64) -> Result<String, String> {
        if self.trip.is_some() {
            return Err("已有伙伴在旅途中。".into());
        }
        if self.packed.is_none() {
            return Err("先给它装一份旅行食物。".into());
        }
        if self.cursor < self.next_trip {
            return Err("刚从旅途回来，还想休息一会儿。".into());
        }
        let pet = self.pet(id)?;
        pet.fit_to_travel()?;
        if self.invited == Some(id) {
            return Ok("它正在整理行囊。".into());
        }
        let message = format!("{}正整理行囊，准备出发。", pet.name);
        self.invited = Some(id);
        self.ready_at = self.cursor + 2 + (mix(id ^ self.cursor as u64) % 5) as i64;
        Ok(message)
    }

    fn choose_route(&self, seed: u64, party: &[u64], wildlife_bias: u8) -> Route {
        let open: Vec<_> = Route::all()
            .filter(|r| {
                party
                    .iter()
                    .all(|id| self.pet(*id).is_ok_and(|p| r.accessible(p)))
            })
            .collect();
        let weight = |r: Route| -> u64 {
            let familiar = party
                .iter()
                .any(|id| self.pet(*id).is_ok_and(|p| p.favorite_place() == Some(r)));
            let base = if familiar { 2 } else { 1 };
            if r.data().sunny.iter().any(|e| e.species.is_some()) {
                base + u64::from(wildlife_bias)
            } else {
                base
            }
        };
        let mut draw = mix(seed) % open.iter().map(|r| weight(*r)).sum::<u64>();
        for r in open {
            if draw < weight(r) {
                return r;
            }
            draw -= weight(r);
        }
        unreachable!("initial forest is always accessible")
    }

    /// Puts the next owned souvenir in the display case and lets the pet remember it.
    pub fn cycle_display(&mut self, pet: Option<u64>, content: &Content) -> Result<String, String> {
        let owned: Vec<_> = content
            .souvenirs()
            .filter(|(key, _)| self.quantity(key) > 0)
            .map(|(key, _)| key.clone())
            .collect();
        if owned.is_empty() {
            return Err("旅行带回纪念品后，就能摆进小屋的展示柜。".into());
        }
        let next = self
            .display_case
            .as_ref()
            .and_then(|key| owned.iter().position(|item| item == key))
            .map_or(0, |i| (i + 1) % owned.len());
        self.set_display(Some(&owned[next]), pet, content)
    }

    pub fn set_display(
        &mut self,
        key: Option<&str>,
        pet: Option<u64>,
        content: &Content,
    ) -> Result<String, String> {
        let Some(key) = key else {
            self.display_case = None;
            return Ok("已将纪念品从展示柜取下。".into());
        };
        let item = content.items.get(key).ok_or("找不到纪念品。")?;
        if !item.souvenir || self.quantity(key) == 0 {
            return Err("背包里没有这件纪念品。".into());
        }
        let name = item.name.clone();
        self.display_case = Some(key.into());
        if let Some(id) = pet.filter(|id| self.pet(*id).is_ok() && !self.away(*id)) {
            self.record(content, id, "memory", &name, false, None, self.cursor);
        }
        Ok(format!("展示柜里摆上了{name}。"))
    }

    pub fn clear_mess(&mut self, id: u64) -> bool {
        let old = self.mess.len();
        self.mess.retain(|item| *item != id);
        if self.mess.len() != old {
            self.environmental_cleanliness = (100 - self.mess.len() * 12) as u8;
            true
        } else {
            false
        }
    }

    pub fn advance(
        &mut self,
        to: i64,
        content: &Content,
        weather: bool,
        offline: bool,
        travel_secs: i64,
        busy: Option<u64>,
    ) -> bool {
        if to <= self.cursor {
            return false;
        }
        let was = self.cursor;
        let elapsed = (to - was).min(OFFLINE_LIMIT);
        self.cursor = to;
        let mut critical = self.settle_trip(to, content);
        let rates = &content.rates;
        let mut deposits = 0;
        let mut events = Vec::new();
        for pet in &mut self.pets {
            // Travel time counts as light activity and regular needs continue.
            let nap_threshold = 53. + f64::from(pet.laziness()) / 10.;
            let hours = elapsed as f64 / 3600.0;
            let stats = &mut pet.stats;
            stats.satiety = (stats.satiety - rates.satiety * hours).clamp(8.0, 100.0);
            if pet.activity == Activity::Home {
                let rest = (pet.until.min(to) - was).clamp(0, 45) as f64;
                stats.energy = (stats.energy + rest / 15.).min(100.);
                if pet.until <= to {
                    pet.response = "从小屋回到桌面，伸了个懒腰。".into();
                }
            }
            let awake_rate = if pet.activity == Activity::Walk {
                rates.walk_energy
            } else {
                rates.idle_energy
            };
            let recovery = rates.sleep * if pet.memory.in_bed { 1.25 } else { 1.0 };
            let hours_to_recover = ((84.0 - stats.energy) / recovery).max(0.0);
            let recovered_during_sleep =
                pet.activity == Activity::Sleep && hours >= hours_to_recover;
            let sleep_hours = if pet.activity == Activity::Sleep && offline {
                hours.min(hours_to_recover)
            } else if pet.activity == Activity::Sleep {
                hours
            } else {
                0.0
            };
            stats.energy = (stats.energy + recovery * sleep_hours
                - awake_rate * (hours - sleep_hours))
                .clamp(5.0, 100.0);
            stats.cleanliness = (stats.cleanliness - rates.cleanliness * hours).clamp(8.0, 100.0);
            stats.mood = (stats.mood
                - (rates.mood + f64::from(100 - self.environmental_cleanliness) / 50.0) * hours)
                .clamp(10.0, 100.0);
            let healthy = stats.satiety > 25.0 && stats.cleanliness > 30.0;
            stats.health = (stats.health
                + if healthy { rates.health } else { -rates.health } * hours)
                .clamp(25.0, 100.0);
            stats.bowel = (stats.bowel + rates.bowel * hours).min(100.0);
            stats.social = (stats.social + rates.social * hours).min(100.0);
            pet.emotion *= 0.5_f64.powf(elapsed as f64 / 900.0);
            let away = self
                .trip
                .as_ref()
                .is_some_and(|t| t.party.contains(&pet.id));
            if stats.bowel >= 73.0 && !away {
                stats.bowel -= 53.0;
                deposits += 1;
                pet.response = "留下了一点需要清扫的东西。".into();
            }
            if to < pet.until || away || busy == Some(pet.id) {
                continue;
            }
            if pet.activity == Activity::Sleep {
                if recovered_during_sleep || (stats.energy > 20.0 && stats.satiety < 13.0) {
                    pet.memory.in_bed = false;
                    pet.activity = Activity::Wake;
                    pet.response = "伸了个懒腰，醒来了。".into();
                    pet.until = to + 1;
                } else {
                    pet.until = to + 15;
                }
            } else if stats.energy <= 31.0 || (stats.energy < nap_threshold && stats.satiety > 40.0)
            {
                pet.activity = Activity::Sleep;
                pet.until = to + 30;
                pet.response = "觉得困了，睡一会儿。".into();
            } else {
                if !offline && self.packed.is_none() {
                    if let Some(kind) = pet.daily_activity(to) {
                        events.push((pet.id, kind));
                        continue;
                    }
                }
                let stats = &pet.stats;
                let roll = (mix(pet.id ^ to as u64) % 100) as f64;
                let walk_score = (f64::from(pet.active) + pet.emotion * 0.25 + stats.social * 0.12)
                    .clamp(12.0, 92.0);
                pet.activity = if roll < walk_score {
                    Activity::Walk
                } else {
                    Activity::Idle
                };
                pet.until = to
                    + if pet.activity == Activity::Walk {
                        4 + (roll as i64 % 8)
                    } else {
                        5 + (roll as i64 % 9)
                    };
                if stats.satiety < 25.0 + f64::from(pet.appetite) / 10.0 {
                    pet.response = "饿了，正在留意哪里有食物。".into();
                }
            }
        }
        // A time window can open even if there has been no new interaction.
        if crate::clock::civil(was, content.utc_offset).3
            != crate::clock::civil(to, content.utc_offset).3
            || offline
        {
            let timed: Vec<_> = self
                .pets
                .iter()
                .filter(|p| {
                    !self.away(p.id)
                        && content
                            .species
                            .get(&p.species)
                            .and_then(|s| s.evolution.as_ref())
                            .is_some_and(|r| {
                                r.hours.is_some() && r.check(p, to, content.utc_offset).is_ok()
                            })
                })
                .map(|p| p.id)
                .collect();
            for id in timed {
                self.evolve(id, content);
                critical = true;
            }
        }
        for (id, kind) in events {
            self.record(content, id, kind, "小屋", false, None, to);
            critical = true;
        }
        for _ in 0..deposits.min(MAX_MESS - self.mess.len()) {
            let id = self.id();
            self.mess.push(id);
            critical = true;
        }
        self.environmental_cleanliness = (100 - self.mess.len() * 12) as u8;
        if !offline
            && self.trip.is_none()
            && self.packed.is_some()
            && to >= self.next_trip.max(self.ready_at)
        {
            let party: Vec<u64> = self
                .pets
                .iter()
                .filter(|p| {
                    Some(p.id) != busy
                        && p.fit_to_travel().is_ok()
                        && match self.invited {
                            Some(id) => p.id == id,
                            None => {
                                mix(to as u64 ^ p.id) % 100
                                    < ((f64::from(p.active) + f64::from(p.curiosity())) / 2.
                                        + f64::from(p.independence()) * 0.16
                                        + p.emotion * 0.12)
                                        .clamp(5., 95.) as u64
                            }
                        }
                })
                .take(2)
                .map(|p| p.id)
                .collect();
            if !party.is_empty() {
                let id = self.id();
                let seed = mix(id ^ to as u64);
                let supply = self.packed.take().expect("trip requires food");
                let food = content.items.get(&supply);
                let bias = food.map_or(0, |i| i.wildlife_bias);
                let destination = self.choose_route(seed, &party, bias);
                let duration = (travel_secs * destination.data().minutes / 30
                    * (75
                        + (mix(seed ^ 73) % 51) as i64
                        + food.map_or(0, |i| i64::from(i.duration_bonus)))
                    / 100)
                    .max(3);
                let invited_by_player = self.invited.take().is_some();
                let rainy = weather && rain_event(seed);
                let seed = if bias > 0 && destination.encounter(seed, rainy).species.is_none() {
                    mix(seed ^ 319)
                } else {
                    seed
                };
                self.ready_at = 0;
                self.trip = Some(Trip {
                    id,
                    destination,
                    supply,
                    invited_by_player,
                    notes_written: 0,
                    drawn: Some(destination.encounter(seed, rainy).clone()),
                    party,
                    departed: to,
                    returns: to + duration,
                    seed,
                    rainy,
                    observed: false,
                });
                self.settle_trip(to, content);
                critical = true;
            }
        }
        critical
    }

    fn settle_trip(&mut self, now: i64, content: &Content) -> bool {
        let Some(active) = self.trip.as_ref() else {
            return false;
        };
        let due = active.stage(now) + 1;
        if active.notes_written >= due && now < active.returns {
            return false;
        }
        let mut trip = self.trip.take().unwrap();
        for stage in trip.notes_written..due {
            for &id in &trip.party {
                let card = (stage == 1).then(|| {
                    format!(
                        "途中来信\n{}——{}",
                        trip.destination.data().field_message,
                        self.pet(id).expect("validated travel party").name
                    )
                });
                self.record(
                    content,
                    id,
                    trip.note_key(stage),
                    "旅途中",
                    true,
                    card,
                    trip.checkpoint(stage),
                );
            }
        }
        trip.notes_written = due;
        trip.observed = due >= 2;
        if now < trip.returns {
            self.trip = Some(trip);
            return true;
        }
        let reward = trip.encounter().reward.as_str();
        if let Some(species) = &trip.encounter().species {
            self.dex.entry(species.clone()).or_insert(Dex {
                first_seen: trip.checkpoint(1),
                place: trip.destination.name().into(),
                ..Dex::default()
            });
        }
        let reward_name = content
            .items
            .get(reward)
            .map_or(reward, |item| item.name.as_str());
        let first_visit = !self.visited.contains(&trip.destination);
        self.visited.insert(trip.destination);
        self.receive(reward, 1, trip.destination.name(), trip.returns);
        self.receive("berry", 1, trip.destination.name(), trip.returns);
        let found_egg = self.find_egg(&trip, content);
        for id in &trip.party {
            let Ok(pet) = self.pet(*id) else { continue };
            let d = trip.destination.data();
            let key = if trip.rainy {
                d.rainy_postcard.as_ref().unwrap_or(&d.postcard)
            } else {
                &d.postcard
            };
            let postcard = content.entry(key, &pet.name, trip.destination.name(), trip.returns);
            let (_, body) = postcard.split_once('\n').unwrap_or(("", postcard.as_str()));
            let minutes = ((trip.returns - trip.departed + 59) / 60).max(1);
            let keepsakes = if reward == "berry" {
                "树果 ×2".into()
            } else {
                format!("{reward_name} ×1，树果 ×1")
            };
            let mut text = format!(
                "{} · {} · {}分钟\n{}",
                d.region,
                trip.destination.name(),
                minutes,
                body
            );
            if trip.party.len() > 1 {
                text.push_str(" 今天有朋友同行。");
            }
            let extra = if found_egg { "，旅行蛋 ×1" } else { "" };
            text.push_str(&format!("\n带回：{keepsakes}{extra}。"));
            let encounter = content.entry(
                &trip.encounter().note,
                &pet.name,
                trip.destination.name(),
                trip.checkpoint(1),
            );
            let mut receipt = format!(
                "{} · {} · {}分钟\n{}",
                d.region,
                trip.destination.name(),
                minutes,
                encounter
            );
            if reward == "berry" {
                receipt.push_str(&format!("\n{}", content.loot_label("berry", 2)));
            } else {
                receipt.push_str(&format!(
                    "\n{}\n{}",
                    content.loot_label(reward, 1),
                    content.loot_label("berry", 1)
                ));
            }
            if found_egg {
                receipt.push_str("\n旅行蛋 ×1 · 去小屋的孵蛋屋看看");
            }
            self.record(
                content,
                *id,
                "trip",
                trip.destination.name(),
                true,
                Some(text),
                trip.returns,
            );
            self.diary.last_mut().expect("recorded return").receipt = Some(receipt);
            let pet = self.pets.iter_mut().find(|p| p.id == *id).unwrap();
            pet.stats.energy = (pet.stats.energy - 12.0).max(5.0);
            let before: Vec<_> = Route::all().filter(|r| r.accessible(pet)).collect();
            pet.experience = pet.experience.saturating_add(12);
            pet.journeys = pet.journeys.saturating_add(1);
            let visits = pet.memory.visits.entry(trip.destination).or_default();
            *visits = visits.saturating_add(1);
            pet.memory.encounters.insert(trip.encounter().note.clone());
            let newly_opened: Vec<_> = Route::all()
                .filter(|r| r.accessible(pet) && !before.contains(r))
                .collect();
            pet.response = format!(
                "从{}带回了{}{extra}。",
                trip.destination.name(),
                reward_name
            );
            self.evolve(*id, content);
            if let Some(gift) = WallGift::ALL
                .into_iter()
                .find(|g| first_visit && g.route() == trip.destination)
            {
                self.record(
                    content,
                    *id,
                    "room_gift",
                    gift.name(),
                    true,
                    None,
                    trip.returns,
                );
            }
            for route in &newly_opened {
                self.record(
                    content,
                    *id,
                    "map_discovery",
                    &route.data().region,
                    true,
                    None,
                    trip.returns,
                );
            }
        }
        if let [a, b] = trip.party.as_slice() {
            let bond = self
                .relationships
                .entry(format!("{}:{}", a.min(b), a.max(b)))
                .or_default();
            *bond = bond.saturating_add(4).min(100);
        }
        self.next_trip = trip.returns + 30 * 60;
        true
    }

    fn record(
        &mut self,
        content: &Content,
        id: u64,
        kind: &str,
        place: &str,
        important: bool,
        postcard: Option<String>,
        at: i64,
    ) {
        if !important {
            if let Some(e) = self.diary.iter_mut().rev().find(|e| {
                !e.important
                    && e.pet == id
                    && e.kind == kind
                    && (kind == "memory" || e.place == place)
                    && crate::clock::day(at, content.utc_offset)
                        == crate::clock::day(e.at, content.utc_offset)
            }) {
                e.count = e.count.saturating_add(1);
                return;
            }
        }
        let name = &self.pet(id).expect("entry belongs to an existing pet").name;
        self.diary.push(Entry {
            pet: id,
            at,
            kind: kind.into(),
            place: place.into(),
            text: content.entry(kind, name, place, at),
            count: 1,
            important,
            postcard,
            receipt: None,
        });
        if self.diary.iter().filter(|e| !e.important).count() > 100 {
            if let Some(index) = self.diary.iter().position(|e| !e.important) {
                self.diary.remove(index);
            }
        }
        // Milestones stay forever; other important notes (trip stages, postcards) are capped.
        let keep = |e: &Entry| matches!(e.kind.as_str(), "adopt" | "hatch" | "evolve");
        let excess = self
            .diary
            .iter()
            .filter(|e| e.important && !keep(e))
            .count()
            .saturating_sub(MAX_NOTES);
        for _ in 0..excess {
            if let Some(index) = self.diary.iter().position(|e| e.important && !keep(e)) {
                self.diary.remove(index);
            }
        }
    }
}

#[cfg(any(windows, test))]
fn rain_event(seed: u64) -> bool {
    seed % 100 < 35
}

#[cfg(any(windows, test))]
fn mix(mut n: u64) -> u64 {
    n ^= n >> 30;
    n = n.wrapping_mul(0xbf58476d1ce4e5b9);
    n ^= n >> 27;
    n = n.wrapping_mul(0x94d049bb133111eb);
    n ^ (n >> 31)
}

pub(crate) fn valid_pet_limit() -> usize {
    MAX_PETS
}
pub(crate) fn valid_mess_limit() -> usize {
    MAX_MESS
}
