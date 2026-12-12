use super::*;
use crate::game::Trade;

type Picker<'a> = dyn FnMut(HWND, &[(usize, &str)]) -> usize + 'a;

fn pick<T>(owner: HWND, options: Vec<(String, Option<T>)>, choose: &mut Picker) -> Option<T> {
    let rows: Vec<_> = options
        .iter()
        .enumerate()
        .map(|(i, (label, action))| (if action.is_some() { i + 1 } else { 0 }, label.as_str()))
        .collect();
    let index = choose(owner, &rows).checked_sub(1)?;
    options.into_iter().nth(index)?.1
}

impl App {
    pub(super) fn return_menu(
        &mut self,
        mut choose: impl FnMut(HWND, &[(usize, &str)]) -> usize,
    ) -> Result<(), String> {
        let owner = self
            .panel
            .as_ref()
            .map_or(self.controller.0, |p| p.window.0);
        let visits: Vec<_> = self
            .diary_of_selected()
            .into_iter()
            .filter(|e| e.kind == "trip")
            .collect();
        if visits.is_empty() {
            return Err("这只伙伴还没有归来的旅行记录。".into());
        }
        let offset = self.session.content.utc_offset;
        let options = visits
            .into_iter()
            .map(|e| {
                (
                    format!(
                        "{} {} · {}",
                        crate::clock::date(e.at, offset),
                        crate::clock::time(e.at, offset),
                        e.place
                    ),
                    Some(e),
                )
            })
            .collect();
        if let Some(e) = pick(owner, options, &mut choose) {
            let text = e
                .receipt
                .as_deref()
                .or(e.postcard.as_deref())
                .unwrap_or(&e.text);
            let mut rows: Vec<_> = text.lines().map(|line| (0, line)).collect();
            rows.push((1, "读完了"));
            choose(owner, &rows);
        }
        Ok(())
    }

    pub(super) fn item_menu(
        &mut self,
        mut choose: impl FnMut(HWND, &[(usize, &str)]) -> usize,
    ) -> Result<(), String> {
        enum Action {
            Grow,
            Protect,
            Shelf,
            Eat(Food),
            Cook(String),
        }
        let owner = self
            .panel
            .as_ref()
            .map_or(self.controller.0, |p| p.window.0);
        let w = &self.session.world;
        let c = &self.session.content;
        let options = c
            .items
            .iter()
            .map(|(key, item)| {
                let suffix = if key == "kibble" {
                    "常备".into()
                } else if w.quantity(key) > 0 {
                    format!("持有 {}", w.quantity(key))
                } else if w.discoveries.contains_key(key) {
                    "曾经获得".into()
                } else {
                    "尚未获得".into()
                };
                (format!("{} · {suffix}", item.name), Some(key.clone()))
            })
            .collect();
        let Some(key) = pick(owner, options, &mut choose) else {
            return Ok(());
        };
        let item = &c.items[&key];
        let mut actions = vec![
            (
                format!(
                    "{} · {} · 可用 {} 件",
                    item.name,
                    item.rarity,
                    w.available(&key)
                ),
                None,
            ),
            (item.note.clone(), None),
        ];
        if let Some(record) = w.discoveries.get(&key) {
            let date = record
                .at
                .map(|at| crate::clock::date(at, c.utc_offset))
                .unwrap_or_default();
            actions.push((format!("首次获得 · {} {date}", record.place), None));
        }
        if item.travel {
            actions.push(("可装入旅行行囊".into(), None));
        }
        if item.sell > 0 {
            actions.push((format!("收购价 · {} 枚", item.sell), None));
        }
        if let Some(food) = [Food::Berry, Food::Kibble, Food::Rice, Food::Bento]
            .into_iter()
            .find(|f| f.key() == key)
        {
            let pet = self.selected.and_then(|id| w.pet(id).ok());
            let name = pet.map_or("伙伴", |p| p.name.as_str());
            actions.push((
                format!("喂{name} · 饱腹 +{}", item.meal.unwrap_or(0)),
                (pet.is_some() && (key == "kibble" || w.available(&key) > 0))
                    .then_some(Action::Eat(food)),
            ));
        }
        for (dish, recipe) in &c.recipes {
            if recipe.ingredients.contains_key(&key) {
                let cost = recipe
                    .ingredients
                    .iter()
                    .map(|(k, n)| format!("{} ×{n}", c.items[k].name))
                    .collect::<Vec<_>>()
                    .join("、");
                let ready = recipe
                    .ingredients
                    .iter()
                    .all(|(k, n)| k == "kibble" || w.available(k) >= *n);
                actions.push((
                    format!("制作{} · {cost}", c.items[dish].name),
                    ready.then(|| Action::Cook(dish.clone())),
                ));
            }
        }
        if item.growth > 0 || item.stone.is_some() {
            let effect = if let Some(rule) = &item.stone {
                let form = c
                    .species
                    .get(&rule.into)
                    .map_or("对应伊布形态", |s| s.name.as_str());
                format!(
                    "进化为{form} · 成长 {} / 亲密 {}",
                    rule.experience, rule.bond
                )
            } else {
                format!("成长 +{}", item.growth)
            };
            actions.push((
                format!("选择伙伴 · {effect}"),
                (w.available(&key) > 0).then_some(Action::Grow),
            ));
        }
        if item.souvenir {
            let featured = w.display_case.as_ref() == Some(&key);
            actions.push((
                (if featured {
                    "从展示柜取下"
                } else {
                    "摆进展示柜"
                })
                .into(),
                (featured || w.quantity(&key) > 0).then_some(Action::Shelf),
            ));
        }
        if key != "kibble" {
            actions.push((
                (if w.protected.contains(&key) {
                    "解除收藏保护"
                } else {
                    "保留一件作收藏"
                })
                .into(),
                (w.quantity(&key) > 0).then_some(Action::Protect),
            ));
        }
        let Some(action) = pick(owner, actions, &mut choose) else {
            return Ok(());
        };
        if let Action::Grow = action {
            let options = w
                .pets
                .iter()
                .map(|p| {
                    (
                        format!(
                            "交给{} · {} · 成长 {} / 亲密 {}",
                            p.name,
                            c.species
                                .get(&p.species)
                                .map_or("伙伴", |s| s.name.as_str()),
                            p.experience,
                            p.bond
                        ),
                        Some(p.id),
                    )
                })
                .collect();
            if let Some(id) = pick(owner, options, &mut choose) {
                self.session.notice = self.session.change(|w, c| w.grow_with(id, &key, c))?;
            }
            return Ok(());
        }
        let pet = self.selected;
        if let Action::Eat(food) = action {
            return self.start_care(Care::Feed(food));
        }
        self.session.notice = self.session.change(|w, c| match action {
            Action::Protect => w.protect(&key, c),
            Action::Shelf => w.set_display(
                if w.display_case.as_ref() == Some(&key) {
                    None
                } else {
                    Some(&key)
                },
                pet,
                c,
            ),
            Action::Cook(dish) => {
                w.cook(&dish, c)?;
                Ok(format!("做好了一份{}。", c.items[&dish].name))
            }
            Action::Eat(_) | Action::Grow => unreachable!(),
        })?;
        Ok(())
    }

    pub(super) fn market_menu(
        &mut self,
        mut choose: impl FnMut(HWND, &[(usize, &str)]) -> usize,
    ) -> Result<(), String> {
        let owner = self
            .panel
            .as_ref()
            .map_or(self.controller.0, |p| p.window.0);
        let w = &self.session.world;
        let c = &self.session.content;
        let mut list = vec![(format!("零钱 · {} 枚", w.coins), None)];
        for (key, item) in &c.items {
            if let Some(price) = item.buy {
                list.push((
                    format!("买{} · 每份 {price} 枚", item.name),
                    Some((Trade::Buy, key.clone(), price)),
                ));
            }
        }
        for (key, item) in &c.items {
            if w.quantity(key) == 0 {
                continue;
            }
            let available = w.available(key);
            if item.sell == 0 {
                list.push((format!("{} · 摊主不收", item.name), None));
                continue;
            }
            if available == 0 {
                list.push((format!("{} · 已为收藏或展示保留", item.name), None));
                continue;
            }
            list.push((
                format!("卖{} · 每件 {} 枚 · 可售 {available}", item.name, item.sell),
                Some((Trade::Sell, key.clone(), item.sell)),
            ));
        }
        let Some((side, key, price)) = pick(owner, list, &mut choose) else {
            return Ok(());
        };
        let (verb, max) = match side {
            Trade::Buy => (
                "买入",
                (w.coins / price).min(
                    1_000_000u32
                        .saturating_sub(w.quantity(&key))
                        .saturating_sub(u32::from(w.packed.as_ref() == Some(&key))),
                ),
            ),
            Trade::Sell => ("售出", w.available(&key)),
        };
        if max == 0 {
            return Err(if w.coins < price {
                format!(
                    "还差 {} 枚才能购买一份{}。",
                    price - w.coins,
                    c.items[&key].name
                )
            } else {
                "背包空间不足。".into()
            });
        }
        let mut counts = vec![1, 2, 5, 10, max];
        counts.sort_unstable();
        counts.dedup();
        let options = counts
            .into_iter()
            .filter(|n| *n <= max)
            .map(|n| {
                (
                    format!(
                        "确认{verb}{} ×{n} · 共 {} 枚",
                        c.items[&key].name,
                        u64::from(n) * u64::from(price)
                    ),
                    Some(n),
                )
            })
            .collect();
        if let Some(count) = pick(owner, options, &mut choose) {
            self.session.notice = self.session.change(|w, c| w.trade(side, &key, count, c))?;
        }
        Ok(())
    }
}
