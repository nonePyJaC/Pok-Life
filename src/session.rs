use crate::{
    content::Content,
    game::World,
    storage::{Settings, Store},
};
use std::io;

pub(crate) struct Session {
    pub store: Store,
    pub world: World,
    pub settings: Settings,
    pub content: Content,
    pub notice: String,
}

impl Session {
    pub fn open(store: Store) -> io::Result<Self> {
        let (world, recovered) = store.load()?;
        let settings = store.settings()?;
        let (content, warnings) = Content::with_packs(&store.root.join("packs"));
        let mut notice = if recovered {
            "已恢复上一次有效的存档。".to_owned()
        } else {
            String::new()
        };
        if !warnings.is_empty() {
            notice.push_str(&format!("部分资源包未加载：{}", warnings.join(" / ")));
        }
        if world
            .pets
            .iter()
            .any(|p| !content.species.contains_key(&p.species))
        {
            notice.push_str("部分宠物的资源包不可用，先用露芽外观显示。");
        }
        Ok(Self {
            store,
            world,
            settings,
            content,
            notice,
        })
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
            self.world = updated;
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
