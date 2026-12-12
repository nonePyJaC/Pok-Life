//! One non-activating, per-pixel desktop window follows the hovered pet.
use super::*;
use icons::Icon;
use paint::{rect, Paint, CENTER};

const DWELL: Duration = Duration::from_millis(140);
const OPEN: Duration = Duration::from_millis(160);
const LEAVE: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Feed,
    Pet,
    Bath,
    Status,
}

const BUTTONS: [(Action, Icon, &str, u32); 4] = [
    (Action::Feed, Icon::Bowl, "喂食", 0xffddb0),
    (Action::Pet, Icon::Heart, "抚摸", 0xffc9d5),
    (Action::Bath, Icon::Bath, "洗澡", 0xbfe6ff),
    (Action::Status, Icon::Book, "状态", 0xc4ebcf),
];

struct Arc {
    origin: (i32, i32),
    size: (i32, i32),
    buttons: [RECT; 4],
    dpi: i32,
}

fn contains(r: RECT, (x, y): (i32, i32)) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

impl Arc {
    fn new(body: RECT, area: Area) -> Self {
        let work = area.work;
        let dpi = (area.dpi as i32)
            .clamp(96, 288)
            .min(((work.right - work.left) * 96 / 220).max(1));
        let px = |n: i32| (n * dpi + 48) / 96;
        let size = (px(216), px(90));
        let x = ((body.left + body.right - size.0) / 2)
            .clamp(work.left, (work.right - size.0).max(work.left));
        let above = body.top - size.1 - px(5);
        let below = above < work.top;
        let y = if below {
            (body.bottom + px(5))
                .min(work.bottom - size.1)
                .max(work.top)
        } else {
            above
        };
        let buttons = std::array::from_fn(|i| {
            let outer = matches!(i, 0 | 3);
            let top = if outer == below { 4 } else { 33 };
            rect(px(3 + i as i32 * 54), px(top), px(48), px(54))
        });
        Arc {
            origin: (x, y),
            size,
            buttons,
            dpi,
        }
    }

    fn hit(&self, point: (i32, i32)) -> Option<Action> {
        self.buttons
            .iter()
            .position(|r| contains(*r, point))
            .map(|i| BUTTONS[i].0)
    }

    fn draw(&self, layer: &mut Layer, step: u8, hot: Option<Action>) -> io::Result<()> {
        let t = 1.0 - (1.0 - f32::from(step) / 10.0).powi(3);
        let px = |n: i32| (n * self.dpi + 48) / 96;
        layer.draw_overlay(self.size, self.origin, |dc| unsafe {
            let p = Paint::new(dc);
            for (r, (action, icon, label, tint)) in self.buttons.iter().zip(BUTTONS) {
                let w = r.right - r.left;
                let h = r.bottom - r.top;
                let middle = (self.size.0 - w) / 2;
                let x = middle + ((r.left - middle) as f32 * t).round() as i32;
                let start_y = if self.buttons[0].top > self.buttons[1].top {
                    self.size.1 - h
                } else {
                    0
                };
                let y = start_y + ((r.top - start_y) as f32 * t).round() as i32;
                let active = hot == Some(action);
                let ink = 0x243b3a;
                let face = if active { tint } else { 0xfffcf2 };
                let inset = px(2);
                p.round(rect(x, y, w - 1, h - 1), px(15), ink);
                p.round(
                    rect(x + inset, y + inset, w - 2 * inset - 1, h - 2 * inset - 1),
                    px(13),
                    paint::mix(tint, ink, 45),
                );
                p.round(
                    rect(
                        x + inset,
                        y + inset,
                        w - 2 * inset - 1,
                        h - 2 * inset - px(3) - 1,
                    ),
                    px(13),
                    face,
                );
                let scale = px(2).max(2);
                let cx = x + w / 2;
                let cy = y + px(17);
                p.ellipse(
                    rect(cx - px(13), cy - px(13), px(26), px(26)),
                    if active { 0xfffcf2 } else { tint },
                );
                p.icon(icon, cx - 5 * scale, cy - 5 * scale, scale, ink);
                p.text(
                    label,
                    rect(x, y + px(29), w, px(19)),
                    px(13),
                    700,
                    ink,
                    CENTER,
                );
            }
        })
    }
}

struct Menu {
    layer: Layer,
    arc: Arc,
    step: u8,
    hot: Option<Action>,
    pressed: Option<Action>,
}

pub(super) struct Hover {
    pub(super) pet: u64,
    open_at: Instant,
    last_inside: Instant,
    menu: Option<Menu>,
}

impl Hover {
    pub(super) fn owns(&self, window: HWND) -> bool {
        self.menu.as_ref().is_some_and(|m| m.layer.hwnd == window)
    }

    pub(super) fn next_tick(&self, now: Instant) -> Instant {
        match &self.menu {
            None => self.open_at,
            Some(m) if m.step < 10 => now + Duration::from_millis(16),
            _ => now + Duration::from_millis(50),
        }
    }

    fn update(
        &mut self,
        now: Instant,
        body: RECT,
        area: Area,
        point: (i32, i32),
        on_pet: bool,
    ) -> io::Result<bool> {
        if self.menu.is_none() {
            if !on_pet {
                return Ok(false);
            }
            if now < self.open_at {
                return Ok(true);
            }
            let arc = Arc::new(body, area);
            self.menu = Some(Menu {
                layer: Layer::new(arc.origin)?,
                arc,
                step: 0,
                hot: None,
                pressed: None,
            });
        }
        let menu = self.menu.as_mut().unwrap();
        let arc = &menu.arc;
        let local = (point.0 - arc.origin.0, point.1 - arc.origin.1);
        // Keep a path across transparent gaps, without capturing input there.
        let corridor = RECT {
            left: arc.origin.0.min(body.left),
            right: (arc.origin.0 + arc.size.0).max(body.right),
            top: arc.origin.1.min(body.top),
            bottom: (arc.origin.1 + arc.size.1).max(body.bottom),
        };
        let beside_body = point.1 >= body.top
            && point.1 < body.bottom
            && (point.0 < body.left - 12 || point.0 >= body.right + 12);
        if on_pet || (contains(corridor, point) && !beside_body) {
            self.last_inside = now;
        } else if now.saturating_duration_since(self.last_inside) >= LEAVE {
            return Ok(false);
        }
        let elapsed = now.saturating_duration_since(self.open_at);
        let step = (1 + elapsed.as_millis() * 10 / OPEN.as_millis()).min(10) as u8;
        let hot = if step == 10 { arc.hit(local) } else { None };
        if step != menu.step || hot != menu.hot {
            arc.draw(&mut menu.layer, step, hot)?;
            if menu.step == 0 {
                menu.layer.show(true)?;
            }
            menu.step = step;
            menu.hot = hot;
        }
        Ok(true)
    }
}

impl App {
    pub(super) fn hovering(&self, id: u64) -> bool {
        self.shortcuts.as_ref().is_some_and(|h| h.pet == id)
    }

    pub(super) fn can_hover(&self, id: u64) -> bool {
        self.smoke.is_none()
            && !self.moving
            && self.drag.is_none()
            && !self.session.settings.hidden
            && !self.session.settings.focus
            && self.effect.as_ref().is_none_or(|e| e.id() != id)
            && self
                .animals
                .get(&id)
                .is_some_and(|a| a.visible && !a.away && a.journey_started.is_none())
    }

    pub(super) fn hover_pet(&mut self, id: u64, now: Instant) {
        if !self.hovering(id) {
            self.shortcuts = Some(Hover {
                pet: id,
                open_at: now + DWELL,
                last_inside: now,
                menu: None,
            });
        }
    }

    pub(super) fn tick_hover(&mut self, now: Instant) -> io::Result<()> {
        let Some(hover) = &self.shortcuts else {
            return Ok(());
        };
        let id = hover.pet;
        if !self.can_hover(id) || unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE)) } < 0 {
            self.shortcuts = None;
            return Ok(());
        }
        let animal = &self.animals[&id];
        let point = cursor_position();
        let on_pet = unsafe {
            WindowFromPoint(POINT {
                x: point.0,
                y: point.1,
            })
        } == animal.layer.hwnd;
        let hover = self.shortcuts.as_mut().unwrap();
        if !hover.update(now, animal.body, work_area(animal.foot), point, on_pet)? {
            self.shortcuts = None;
        } else if let Some(menu) = &hover.menu {
            menu.layer.set_topmost(self.session.settings.topmost)?;
        }
        Ok(())
    }

    pub(super) fn shortcut_input(&mut self, message: u32, detail: LPARAM) -> io::Result<()> {
        let Some(hover) = &mut self.shortcuts else {
            return Ok(());
        };
        let Some(menu) = &mut hover.menu else {
            return Ok(());
        };
        let local = (detail as i16 as i32, (detail >> 16) as i16 as i32);
        let action = menu.arc.hit(local);
        match message {
            WM_LBUTTONDOWN if menu.step == 10 => menu.pressed = action,
            WM_LBUTTONUP => {
                let Some(action) = menu.pressed.take().filter(|a| action == Some(*a)) else {
                    return Ok(());
                };
                let id = hover.pet;
                self.shortcuts = None;
                if !self.can_hover(id) {
                    return Ok(());
                }
                self.selected = Some(id);
                let care = match action {
                    Action::Feed => Care::Feed(Food::Kibble),
                    Action::Bath => Care::Bath,
                    Action::Status => return self.command(STATUS),
                    Action::Pet => Care::Pet,
                };
                let result = self.care_for(id, care, CareOrigin::Shortcut);
                if action == Action::Pet && result.is_ok() {
                    self.animals.get_mut(&id).unwrap().feedback =
                        Instant::now() + Duration::from_millis(600);
                }
                return self.finish_command(result);
            }
            WM_CANCELMODE | WM_RBUTTONUP => self.shortcuts = None,
            _ => {}
        }
        Ok(())
    }
}

#[test]
fn arc_stays_on_screen_at_corners_and_high_dpi() {
    let work = rect(-1600, 32, 1600, 900);
    for dpi in [96, 120, 144, 192] {
        for x in [work.left, work.right - 56] {
            for y in [work.top, work.bottom - 72] {
                let body = rect(x, y, 56, 72);
                let arc = Arc::new(
                    body,
                    Area {
                        work,
                        screen: work,
                        dpi,
                    },
                );
                let (left, top) = arc.origin;
                assert!(left >= work.left && left + arc.size.0 <= work.right);
                assert!(top >= work.top && top + arc.size.1 <= work.bottom);
                assert!(top >= body.bottom || top + arc.size.1 <= body.top);
                for (i, r) in arc.buttons.iter().enumerate() {
                    assert_eq!(
                        arc.hit(((r.left + r.right) / 2, (r.top + r.bottom) / 2)),
                        Some(BUTTONS[i].0)
                    );
                }
                assert_eq!(arc.hit((arc.size.0 / 2, arc.size.1 / 2)), None);
            }
        }
    }
}

// Runs inside the existing private Win32 desktop test with the real message queue.
#[cfg(test)]
pub(super) fn exercise_shortcuts() -> io::Result<()> {
    let temp = crate::regression::Temp::new();
    let mut session = Session::open(Store::open(&temp.0)?)?;
    let first = session.change(|w, c| w.adopt("一号", "sprout", c)).unwrap();
    let second = session.change(|w, c| w.adopt("二号", "sprout", c)).unwrap();
    session.settings.visible_pets = 2;
    session.settings.hide_fullscreen = false;
    session.world.pets[1].stats.satiety = 40.;
    session.world.pets[1].stats.cleanliness = 45.;
    let mut app = App::start(
        control_window(TITLE, WS_OVERLAPPED, 1, 1)?,
        session,
        Some(Smoke::Static),
        &temp.0,
    )?;
    app.smoke = None;
    app.sync_animals(Instant::now())?;
    for (index, (action, ..)) in BUTTONS.iter().enumerate() {
        app.selected = Some(first);
        let pet = &app.animals[&second];
        let foot = pet.foot;
        let body = pet.body;
        let point = ((body.left + body.right) / 2, (body.top + body.bottom) / 2);
        unsafe {
            SendMessageW(pet.layer.hwnd, WM_MOUSEMOVE, 0, 0);
        }
        app.inputs()?;
        let hover = app.shortcuts.as_mut().unwrap();
        let at = hover.open_at;
        let area = work_area(foot);
        assert!(hover.update(at - Duration::from_millis(1), body, area, point, true)?);
        assert!(hover.menu.is_none());
        assert!(hover.update(at, body, area, point, true)?);
        assert!(hover.update(at + OPEN, body, area, point, true)?);
        let menu = hover.menu.as_ref().unwrap();
        let button = menu.arc.buttons[index];
        let detail = (((button.top + button.bottom) / 2) << 16 | ((button.left + button.right) / 2))
            as LPARAM;
        let hwnd = menu.layer.hwnd;
        let gap = (
            menu.arc.origin.0 + menu.arc.size.0 / 2,
            menu.arc.origin.1 + menu.arc.size.1 / 2,
        );
        assert!(hover.update(at + Duration::from_secs(1), body, area, gap, false)?);
        app.motion(at + OPEN)?;
        assert_eq!(app.animals[&second].foot, foot);
        unsafe {
            SendMessageW(hwnd, WM_LBUTTONDOWN, 0, detail);
            SendMessageW(hwnd, WM_LBUTTONUP, 0, detail);
        }
        app.inputs()?;
        assert_eq!(app.selected, Some(second));
        assert!(app.shortcuts.is_none());
        match action {
            Action::Feed => {
                assert!(matches!(app.effect,Some(Effect::Feeding{id,..}) if id==second))
            }
            Action::Bath => assert!(matches!(app.effect,Some(Effect::Bath{id,..}) if id==second)),
            Action::Pet => assert!(app.session.world.pet(second).unwrap().bond > 0),
            Action::Status => assert_eq!(app.panel.as_ref().unwrap().view.head.title, "二号"),
        }
        app.effect = None;
    }
    let now = Instant::now();
    app.hover_pet(first, now);
    app.hover_pet(second, now);
    assert!(app.hovering(second));
    let h = app.shortcuts.as_mut().unwrap();
    let body = app.animals[&second].body;
    let area = work_area(app.animals[&second].foot);
    assert!(h.update(now + DWELL, body, area, (body.left, body.top), true)?);
    assert!(!h.update(
        now + DWELL + LEAVE,
        body,
        area,
        (area.work.left - 10, area.work.top),
        false
    )?);
    app.session.settings.focus = true;
    app.sync_animals(now)?;
    assert!(app.shortcuts.is_none());
    Ok(())
}
