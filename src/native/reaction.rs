use super::*;
use icons::Icon;
use paint::{rect, Paint, CENTER};

#[derive(Default)]
pub(super) struct Scrub {
    last: Option<(i32, i32)>,
    washed: [u32; 2],
    rinse: Option<Instant>,
    dried: u32,
}

impl Scrub {
    pub(super) fn touch(
        &mut self,
        point: Option<(i32, i32)>,
        middle: i32,
        scale: i32,
        now: Instant,
    ) {
        let previous = self.last;
        self.last = point;
        let (Some((x, y)), Some((old_x, old_y))) = (point, previous) else {
            return;
        };
        let amount = ((x - old_x).abs() + (y - old_y).abs()).min(12 * scale) as u32;
        if let Some(until) = self.rinse {
            if now >= until {
                self.dried += amount;
            }
        } else {
            self.washed[usize::from(x >= middle)] += amount;
            if self.washed.iter().all(|&d| d >= 18 * scale as u32) {
                self.rinse = Some(now + Duration::from_millis(1200));
                self.last = None;
            }
        }
    }
    pub(super) fn decorate(&self, frame: &mut crate::sprite::Frame, scale: i32, tick: u8) {
        let (cx, foot) = frame.anchor;
        let half = (frame.width - 32) / 2;
        for (index, side) in [-1, 1].into_iter().enumerate() {
            let center = cx + side * (half - 2).max(3);
            if tick >= 18 {
                let x = center + (self.dried / (4 * scale as u32)) as i32 * -side;
                for row in 0..6 {
                    for col in -3..=3 {
                        let color = if row == 1 || row == 4 {
                            0x6da5c3
                        } else {
                            0xfff1cb
                        };
                        mark(frame, x + col, foot - 12 + row, color);
                    }
                }
            } else if self.rinse.is_none() && self.washed[index] < 18 * scale as u32 {
                for (dx, dy) in [(0, 0), (-1, 0), (0, 1), (2, -2)] {
                    mark(frame, center + dx, foot - 10 + dy, 0x926643);
                }
            }
        }
    }
    pub(super) fn complete(&self, scale: i32) -> bool {
        self.dried >= 32 * scale as u32
    }
    pub(super) fn step(&self, now: Instant, scale: i32) -> (u8, &'static str) {
        match self.rinse {
            None => {
                let tick = (self.washed.iter().sum::<u32>() / (4 * scale as u32)).min(8) as u8;
                let label = if self.washed[0] >= 18 * scale as u32 {
                    "搓一搓右边"
                } else if self.washed[1] >= 18 * scale as u32 {
                    "搓一搓左边"
                } else {
                    "按住左右搓洗"
                };
                (4 + tick, label)
            }
            Some(until) if now < until => (
                17 - (until.duration_since(now).as_millis() / 200).min(5) as u8,
                "冲洗中",
            ),
            Some(_) => (
                18 + (self.dried / (6 * scale as u32)).min(5) as u8,
                "按住擦干身体",
            ),
        }
    }
}

fn mark(frame: &mut crate::sprite::Frame, x: i32, y: i32, color: u32) {
    if (0..frame.width).contains(&x) && (0..frame.height).contains(&y) {
        let i = ((y * frame.width + x) * 4) as usize;
        frame.pixels[i..i + 4].copy_from_slice(&(color | 0xff000000).to_le_bytes());
    }
}

pub(super) struct Bubble {
    layer: Layer,
    icon: Icon,
    text: &'static str,
    point: (i32, i32),
    dpi: u32,
}

impl Animal {
    pub(super) fn show_reaction(
        &mut self,
        reaction: Option<(Icon, &'static str)>,
        area: Area,
        topmost: bool,
    ) -> io::Result<()> {
        let Some((icon, text)) = reaction else {
            self.bubble = None;
            return Ok(());
        };
        let dpi = area.dpi.clamp(96, 240);
        let px = |v: i32| (v * dpi as i32 + 48) / 96;
        let size = (px(44 + 13 * text.chars().count() as i32), px(34));
        let x = ((self.body.left + self.body.right - size.0) / 2).clamp(
            area.work.left,
            (area.work.right - size.0).max(area.work.left),
        );
        let y = if self.body.top - size.1 - 8 >= area.work.top {
            self.body.top - size.1 - 8
        } else {
            self.body.bottom + 6
        };
        let point = (x, y.min(area.work.bottom - size.1));
        if let Some(b) = &mut self.bubble {
            if (icon, text, dpi) == (b.icon, b.text, b.dpi) {
                if b.point != point {
                    b.layer.relocate(point.0, point.1)?;
                    b.point = point;
                }
                return b.layer.set_topmost(topmost);
            }
        }
        let mut layer = Layer::new(point)?;
        unsafe {
            let style = GetWindowLongPtrW(layer.hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(layer.hwnd, GWL_EXSTYLE, style | WS_EX_TRANSPARENT as isize);
        }
        layer.set_topmost(topmost)?;
        layer.draw_overlay(size, point, |dc| unsafe {
            let p = Paint::new(dc);
            p.round(rect(0, 0, size.0 - 1, size.1 - 1), px(15), 0x25413e);
            let d = px(2);
            p.round(
                rect(d, d, size.0 - 1 - 2 * d, size.1 - 1 - 2 * d),
                px(13),
                0xfff9e9,
            );
            let scale = px(2);
            p.icon(
                icon,
                px(17) - 5 * scale,
                px(17) - 5 * scale,
                scale,
                0x25413e,
            );
            p.text(
                text,
                rect(px(28), 0, size.0 - px(34), size.1),
                px(12),
                600,
                0x25413e,
                CENTER,
            );
        })?;
        layer.show(true)?;
        self.bubble = Some(Bubble {
            layer,
            icon,
            text,
            point,
            dpi,
        });
        Ok(())
    }
}

impl App {
    // Use the same pair and visibility rules for the rendezvous and the ball.
    fn pair_on_screen(&self, id: u64) -> Option<(u64, (i32, i32), (i32, i32))> {
        let other = self.session.world.companion(id)?.id;
        if other < id || self.session.settings.paused || self.smoke.is_some() {
            return None;
        }
        let foot = |key| {
            let pet = self.animals.get(&key)?;
            (pet.visible
                && !self.hovering(key)
                && self.drag.as_ref().is_none_or(|d| d.id != key)
                && self.gesture.as_ref().is_none_or(|g| g.id != key)
                && self.effect.as_ref().is_none_or(|e| e.id() != key))
            .then_some(pet.foot)
        };
        let (a, b) = (foot(id)?, foot(other)?);
        let area = work_area(a).work;
        ((area.left..area.right).contains(&b.0) && (area.top..area.bottom).contains(&b.1))
            .then_some((other, a, b))
    }

    pub(super) fn move_companions(&mut self) {
        for pet in &self.session.world.pets {
            let Some((other, a, b)) = self.pair_on_screen(pet.id) else {
                continue;
            };
            let area = work_area(a).work;
            let mid = ((a.0 + b.0) / 2, (a.1 + b.1) / 2);
            let gap = if pet.activity == Activity::Play {
                72
            } else {
                44
            };
            let range = self.session.settings.range;
            for (id, left) in [(pet.id, a.0 <= b.0), (other, a.0 > b.0)] {
                let animal = self.animals.get_mut(&id).unwrap();
                let mut x = mid.0 + if left { -gap } else { gap };
                if range > 0 {
                    x = x.clamp(animal.home - range, animal.home + range);
                }
                let goal = constrain((x, mid.1), area);
                animal.foot = explore::towards(animal.foot, goal, 10.);
                animal.direction = if left { 2 } else { 6 };
            }
        }
    }

    pub(super) fn sync_balls(&mut self, now: Instant) -> io::Result<()> {
        let mut active = Vec::new();
        for pet in self
            .session
            .world
            .pets
            .iter()
            .filter(|p| p.activity == Activity::Play)
        {
            let Some((_, a, b)) = self.pair_on_screen(pet.id) else {
                continue;
            };
            if (a.0 - b.0).abs() > 175 || (a.1 - b.1).abs() > 16 {
                continue;
            }
            let phase = now
                .saturating_duration_since(self.started)
                .as_secs_f64()
                .rem_euclid(1.6)
                / 0.8;
            let t = 1. - (phase - 1.).abs();
            let x = a.0 as f64 + (b.0 - a.0) as f64 * (0.2 + 0.6 * t);
            let y = a.1 as f64 + (b.1 - a.1) as f64 * t - 156. * t * (1. - t);
            let point = (x.round() as i32 - 10, y.round() as i32 - 30);
            let layer = match self.balls.entry(pet.id) {
                std::collections::btree_map::Entry::Occupied(entry) => {
                    entry.get().relocate(point.0, point.1)?;
                    entry.into_mut()
                }
                std::collections::btree_map::Entry::Vacant(entry) => {
                    let mut layer = Layer::new(point)?;
                    unsafe {
                        let style = GetWindowLongPtrW(layer.hwnd, GWL_EXSTYLE);
                        SetWindowLongPtrW(
                            layer.hwnd,
                            GWL_EXSTYLE,
                            style | WS_EX_TRANSPARENT as isize,
                        );
                    }
                    layer.draw_overlay((20, 20), point, |dc| unsafe {
                        Paint::new(dc).icon(Icon::Toy, 0, 0, 2, 0x403548)
                    })?;
                    layer.show(true)?;
                    entry.insert(layer)
                }
            };
            layer.set_topmost(self.session.settings.topmost)?;
            active.push(pet.id);
        }
        self.balls.retain(|id, _| active.contains(id));
        Ok(())
    }
}
