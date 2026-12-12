use crate::{
    content::Content,
    game::World,
    storage::{Settings, Store},
    theme::Themes,
};
use std::{
    collections::BTreeMap,
    io,
    time::{Duration, Instant},
};

pub(crate) const DITTO: &str = "ditto";
pub(crate) const EEVEE: &str = "eevee";
const IMITATION_DURATION: Duration = Duration::from_secs(30);

pub(crate) struct Session {
    pub store: Store,
    pub world: World,
    pub settings: Settings,
    pub content: Content,
    pub themes: Themes,
    pub notice: String,
    pub asset_notices: Vec<String>,
    imitations: BTreeMap<u64, Instant>,
}

impl Session {
    pub fn open(store: Store) -> io::Result<Self> {
        let (world, recovered) = store.load()?;
        let settings = store.settings()?;
        let (mut content, warnings) = Content::with_packs(&store.root.join("packs"));
        content.utc_offset = crate::clock::local_offset();
        let (themes, theme_warnings) = Themes::with_user(&store.root.join("themes"));
        let notice = if recovered {
            "已恢复上一次有效的存档。".to_owned()
        } else {
            String::new()
        };
        let mut asset_notices = warnings
            .into_iter()
            .map(|warning| format!("资源包未加载：{warning}"))
            .collect::<Vec<_>>();
        asset_notices.extend(theme_warnings);
        if world
            .pets
            .iter()
            .any(|p| !content.species.contains_key(&p.species))
        {
            asset_notices.push("部分宠物的资源包不可用，先用露芽外观显示。".into());
        }
        Ok(Self {
            store,
            world,
            settings,
            content,
            themes,
            notice,
            asset_notices,
            imitations: BTreeMap::new(),
        })
    }

    pub fn adoptable_species(&self, eevee_ready: bool) -> Vec<String> {
        use crate::game::eggs::{MYSTERY, STARTERS};
        if self.world.pets.is_empty() {
            return STARTERS
                .into_iter()
                .chain([MYSTERY])
                .map(str::to_owned)
                .collect();
        }
        self.content
            .species
            .keys()
            .filter(|id| match id.as_str() {
                "bloom" => false,
                key if self
                    .content
                    .items
                    .values()
                    .any(|item| item.stone.as_ref().is_some_and(|e| e.into == key)) =>
                {
                    false
                }
                EEVEE => eevee_ready,
                key if self.content.species[key].sprite.starts_with("companion_") => false,
                _ => true,
            })
            .cloned()
            .collect()
    }

    pub fn imitate_eevee(
        &mut self,
        id: u64,
        eevee_ready: bool,
        now: Instant,
    ) -> Result<(), String> {
        if self.world.pet(id)?.species != DITTO {
            return Err("百变怪可以模仿伊布。".into());
        }
        if self.world.away(id) {
            return Err("旅行回家后就可以变身。".into());
        }
        if !eevee_ready {
            return Err("伊布动画不可用，暂时无法变身。".into());
        }
        if !self.is_imitating(id, now) {
            self.imitations.insert(id, now + IMITATION_DURATION);
        }
        Ok(())
    }

    pub fn is_imitating(&self, id: u64, now: Instant) -> bool {
        self.imitations.get(&id).is_some_and(|&until| now < until)
    }

    pub fn restore_form(&mut self, id: u64) {
        self.imitations.remove(&id);
    }

    pub fn expire_imitations(&mut self, now: Instant) -> bool {
        let before = self.imitations.len();
        self.imitations.retain(|_, until| now < *until);
        self.imitations.len() != before
    }

    #[cfg(windows)]
    pub fn next_appearance_change(&self) -> Option<Instant> {
        self.imitations.values().copied().min()
    }

    fn restore_unavailable_pets(&mut self) {
        let world = &self.world;
        self.imitations.retain(|&id, _| {
            !world.away(id) && world.pet(id).is_ok_and(|pet| pet.species == DITTO)
        });
    }

    pub fn change<T>(
        &mut self,
        f: impl FnOnce(&mut World, &Content) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut updated = self.world.clone();
        let value = f(&mut updated, &self.content)?;
        self.store
            .save(&updated)
            .map_err(|e| format!("保存失败：{e}"))?;
        self.world = updated;
        self.restore_unavailable_pets();
        Ok(value)
    }

    pub fn advance(
        &mut self,
        to: i64,
        offline: bool,
        travel_secs: i64,
        busy: Option<u64>,
    ) -> io::Result<()> {
        if to > self.world.cursor {
            let mut updated = self.world.clone();
            let critical = updated.advance(
                to,
                &self.content,
                self.settings.weather,
                offline,
                travel_secs,
                busy,
            );
            if critical || offline {
                self.store.save(&updated)?;
            }
            if self.world.trip.as_ref().map(|trip| trip.id)
                != updated.trip.as_ref().map(|trip| trip.id)
            {
                self.notice.clear();
            }
            self.world = updated;
            self.restore_unavailable_pets();
        }
        Ok(())
    }

    pub fn setting(&mut self, f: impl FnOnce(&mut Settings)) -> io::Result<()> {
        let mut settings = self.settings.clone();
        f(&mut settings);
        self.store.save_settings(&settings)?;
        self.settings = settings;
        Ok(())
    }
}
