use super::{constrain, Duration, Instant, RECT};
use crate::sprite::Pose;
use windows_sys::Win32::{
    Foundation::{BOOL, HWND, LPARAM},
    Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS},
    System::{
        StationsAndDesktops::{EnumDesktopWindows, GetThreadDesktop},
        Threading::GetCurrentThreadId,
    },
    UI::WindowsAndMessaging::*,
};

type Point = (i32, i32);

#[derive(Clone, Copy)]
pub(super) struct Ledge {
    window: usize,
    origin: i32,
    left: i32,
    right: i32,
    y: i32,
}

#[derive(Default)]
struct Scene {
    covers: Vec<RECT>,
    ledges: Vec<Ledge>,
}

unsafe extern "system" fn collect(window: HWND, data: LPARAM) -> BOOL {
    let scene = &mut *(data as *mut Scene);
    if IsWindowVisible(window) == 0 || IsIconic(window) != 0 || window == GetShellWindow() {
        return 1;
    }
    let ex = GetWindowLongW(window, GWL_EXSTYLE) as u32;
    let mut class = [0; 64];
    let len = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
    let name = String::from_utf16_lossy(&class[..len as usize]);
    if matches!(name.as_str(), "PokeLifePet" | "WorkerW" | "Progman") || ex & WS_EX_TRANSPARENT != 0
    {
        return 1;
    }
    let mut cloaked = 0u32;
    DwmGetWindowAttribute(
        window,
        DWMWA_CLOAKED as u32,
        (&mut cloaked as *mut u32).cast(),
        4,
    );
    if cloaked != 0 {
        return 1;
    }
    let mut rect: RECT = std::mem::zeroed();
    let size = std::mem::size_of::<RECT>() as u32;
    if DwmGetWindowAttribute(
        window,
        DWMWA_EXTENDED_FRAME_BOUNDS as u32,
        (&mut rect as *mut RECT).cast(),
        size,
    ) < 0
        && GetWindowRect(window, &mut rect) == 0
    {
        return 1;
    }
    if ex & WS_EX_TOOLWINDOW == 0
        && name != super::CONTROL_CLASS
        && !name.contains("TrayWnd")
        && rect.bottom - rect.top >= 60
        && rect.right - rect.left >= 110
    {
        // EnumDesktopWindows returns topmost first. Remove spans covered by higher windows.
        let mut spans = vec![(rect.left, rect.right)];
        for cover in &scene.covers {
            if cover.top <= rect.top && cover.bottom > rect.top {
                spans = spans
                    .into_iter()
                    .flat_map(|(l, r)| [(l, r.min(cover.left)), (l.max(cover.right), r)])
                    .filter(|(l, r)| r - l >= 60)
                    .collect();
            }
        }
        for (left, right) in spans {
            scene.ledges.push(Ledge {
                window: window as usize,
                origin: rect.left,
                left: left + 24,
                right: right - 24,
                y: rect.top,
            });
        }
    }
    scene.covers.push(rect);
    1
}

pub(super) fn visible_edges() -> Vec<Ledge> {
    let mut scene = Scene::default();
    unsafe {
        EnumDesktopWindows(
            GetThreadDesktop(GetCurrentThreadId()),
            Some(collect),
            (&mut scene as *mut Scene) as LPARAM,
        );
    }
    scene.ledges
}

#[derive(Clone, Copy)]
enum Destination {
    Desktop(Point),
    Window { window: usize, offset: i32 },
}

#[derive(Clone, Copy)]
enum Phase {
    Rest(Instant),
    Stroll(Point),
    Run(Point),
    Approach(Instant),
    ToEdge(Point),
    Climb(Point),
    Jump {
        from: Point,
        to: Destination,
        start: Instant,
    },
    Watch {
        window: usize,
        offset: i32,
        until: Instant,
        stroll_to: i32,
    },
    Fall,
}

#[derive(Clone, Copy)]
pub(super) struct Outing<'a> {
    pub area: RECT,
    pub home: i32,
    pub range: i32,
    pub curiosity: u8,
    pub walking: bool,
    pub edges: &'a [Ledge],
    pub owner: Option<Point>,
    pub sociability: u8,
    pub vigor: u8,
}

pub(super) struct Explorer {
    phase: Phase,
    seed: u64,
    next_visit: Instant,
}

pub(super) fn towards(from: Point, to: Point, speed: f64) -> Point {
    let (dx, dy) = (f64::from(to.0 - from.0), f64::from(to.1 - from.1));
    let step = (speed / dx.hypot(dy).max(1.0)).min(1.0);
    (
        from.0 + (dx * step).round() as i32,
        from.1 + (dy * step).round() as i32,
    )
}

impl Explorer {
    pub(super) fn new(id: u64, now: Instant) -> Self {
        Self {
            phase: Phase::Rest(now + Duration::from_millis(800 + id % 7 * 420)),
            seed: id,
            next_visit: now + Duration::from_secs(12),
        }
    }

    fn roll(&mut self, n: u64) -> u64 {
        self.seed = self
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.seed >> 24) % n
    }

    pub(super) fn interrupt(&mut self, now: Instant) {
        self.phase = Phase::Rest(now + Duration::from_secs(2));
    }

    pub(super) fn drop_pet(&mut self) {
        self.phase = Phase::Fall;
    }

    pub(super) fn animating(&self) -> bool {
        matches!(
            self.phase,
            Phase::Stroll(_)
                | Phase::Run(_)
                | Phase::Approach(_)
                | Phase::ToEdge(_)
                | Phase::Climb(_)
                | Phase::Jump { .. }
                | Phase::Fall
        ) || matches!(self.phase,Phase::Watch{offset,stroll_to,..} if offset!=stroll_to)
    }

    pub(super) fn can_greet(&self) -> bool {
        matches!(self.phase, Phase::Rest(_) | Phase::Stroll(_))
    }

    pub(super) fn seeking(&self) -> bool {
        matches!(
            self.phase,
            Phase::Stroll(_)
                | Phase::Jump {
                    to: Destination::Window { .. },
                    ..
                }
        )
    }

    pub(super) fn arrived(&self) -> bool {
        matches!(self.phase, Phase::Rest(_) | Phase::Watch { .. })
    }

    pub(super) fn display(&self) -> (&'static str, Pose) {
        match self.phase {
            Phase::Rest(_) => ("停下来张望", Pose::Idle),
            Phase::Stroll(_) => ("探索桌面", Pose::Walk),
            Phase::Run(_) => ("小跑着探路", Pose::Walk),
            Phase::ToEdge(_) => ("走向屏幕边缘", Pose::Walk),
            Phase::Climb(_) => ("沿着屏幕攀爬", Pose::Walk),
            Phase::Approach(_) => ("过来看看你", Pose::Walk),
            Phase::Jump { .. } => ("跳跃中", Pose::Hop),
            Phase::Watch {
                offset, stroll_to, ..
            } if offset != stroll_to => ("沿着窗沿散步", Pose::Walk),
            Phase::Watch { .. } => ("坐在窗沿看风景", Pose::Idle),
            Phase::Fall => ("落回桌面", Pose::Idle),
        }
    }

    pub(super) fn running(&self) -> bool {
        matches!(self.phase, Phase::Run(_))
    }
    pub(super) fn following(&self) -> bool {
        matches!(self.phase, Phase::Approach(_))
    }

    pub(super) fn step(&mut self, now: Instant, foot: Point, outing: Outing<'_>) -> Point {
        let Outing {
            area,
            home,
            range,
            curiosity,
            walking,
            edges,
            owner,
            sociability,
            vigor,
        } = outing;
        let (mut left, top) = constrain((area.left, area.top), area);
        let (mut right, bottom) = constrain((area.right, area.bottom), area);
        if range > 0 {
            left = (home - range).clamp(left, right);
            right = (home + range).clamp(left, right);
        }
        let usable = |edge: &Ledge| {
            edge.y >= top && edge.y < bottom - 30 && edge.left.max(left) <= edge.right.min(right)
        };
        let point_on = |window, offset: i32| {
            edges.iter().find_map(|e| {
                let x = e.origin + offset;
                (e.window == window
                    && usable(e)
                    && (e.left.max(left)..=e.right.min(right)).contains(&x))
                .then_some((x, e.y))
            })
        };
        match self.phase {
            Phase::Rest(until) if now < until || !walking => foot,
            Phase::Rest(_) => {
                let roll = self.roll(100);
                if now >= self.next_visit
                    && roll < u64::from(sociability) / 3
                    && owner.is_some_and(|(x, y)| {
                        (left..=right).contains(&x) && (top..=bottom).contains(&y)
                    })
                {
                    self.phase = Phase::Approach(now + Duration::from_secs(6));
                    self.next_visit = now + Duration::from_secs(90);
                    return foot;
                }
                if vigor > 0 && roll >= 100 - u64::from(curiosity) / 4 {
                    let side = if foot.0 - left < right - foot.0 {
                        left
                    } else {
                        right
                    };
                    if side == constrain((area.left, top), area).0
                        || side == constrain((area.right, top), area).0
                    {
                        self.phase = Phase::ToEdge((side, foot.1));
                        return foot;
                    }
                }
                let edges: Vec<_> = edges.iter().filter(|e| usable(e)).collect();
                if !edges.is_empty() && self.roll(100) < 50 + u64::from(curiosity) / 2 {
                    let e = edges[self.roll(edges.len() as u64) as usize];
                    let l = left.max(e.left);
                    let r = right.min(e.right);
                    let x = l + self.roll((r - l + 1) as u64) as i32;
                    self.phase = Phase::Jump {
                        from: foot,
                        to: Destination::Window {
                            window: e.window,
                            offset: x - e.origin,
                        },
                        start: now,
                    };
                } else {
                    let x = left + self.roll((right - left + 1) as u64) as i32;
                    let y = top + self.roll((bottom - top + 1) as u64) as i32;
                    self.phase = if self.roll(100) < u64::from(vigor) / 2 {
                        Phase::Run((x, y))
                    } else {
                        Phase::Stroll((x, y))
                    };
                }
                foot
            }
            Phase::Approach(until) => {
                let Some((x, y)) = owner.filter(|&(x, y)| {
                    now < until && (left..=right).contains(&x) && (top..=bottom).contains(&y)
                }) else {
                    self.rest(now, curiosity);
                    return foot;
                };
                let gap = 88;
                if (foot.0 - x).abs() <= gap && (foot.1 - y).abs() <= gap {
                    self.rest(now, curiosity);
                    return foot;
                }
                towards(foot, (x, y), 5.0)
            }
            Phase::ToEdge(goal) => {
                let target = (goal.0.clamp(left, right), goal.1.clamp(top, bottom));
                let pos = towards(foot, target, 6.0);
                if pos == target {
                    let direction = if pos.1 - top > bottom - pos.1 { -1 } else { 1 };
                    self.phase =
                        Phase::Climb((pos.0, (pos.1 + direction * 240).clamp(top, bottom)));
                }
                pos
            }
            Phase::Climb(goal) => {
                let target = (goal.0.clamp(left, right), goal.1.clamp(top, bottom));
                let pos = towards(foot, target, 3.0);
                if pos == target {
                    self.rest(now, curiosity);
                }
                pos
            }
            Phase::Stroll(goal) | Phase::Run(goal) => {
                let goal = (goal.0.clamp(left, right), goal.1.clamp(top, bottom));
                let pos = towards(foot, goal, if self.running() { 8.0 } else { 4.0 });
                if pos == goal {
                    self.rest(now, curiosity);
                }
                pos
            }
            Phase::Jump { from, to, start } => {
                let goal = match to {
                    Destination::Window { window, offset } => point_on(window, offset),
                    Destination::Desktop(p) => {
                        Some((p.0.clamp(left, right), p.1.clamp(top, bottom)))
                    }
                };
                let Some(goal) = goal else {
                    self.phase = Phase::Fall;
                    return foot;
                };
                let t = (now.saturating_duration_since(start).as_secs_f64() / 1.15).min(1.0);
                if t >= 1.0 {
                    if let Destination::Window { window, offset } = to {
                        let e = edges
                            .iter()
                            .find(|e| e.window == window && goal.0 >= e.left && goal.0 <= e.right)
                            .unwrap();
                        let target = if goal.0 - e.left < e.right - goal.0 {
                            goal.0 + 84
                        } else {
                            goal.0 - 84
                        };
                        let until = now + Duration::from_secs(6 + self.roll(8));
                        self.phase = Phase::Watch {
                            window,
                            offset,
                            until,
                            stroll_to: target.clamp(e.left.max(left), e.right.min(right))
                                - e.origin,
                        };
                    } else {
                        self.rest(now, curiosity);
                    }
                    return goal;
                }
                let x = f64::from(from.0) + f64::from(goal.0 - from.0) * t;
                let y = f64::from(from.1) + f64::from(goal.1 - from.1) * t - 180.0 * t * (1.0 - t);
                constrain((x.round() as i32, y.round() as i32), area)
            }
            Phase::Watch {
                window,
                offset,
                until,
                stroll_to,
            } => {
                let Some(pos) = point_on(window, offset) else {
                    self.phase = Phase::Fall;
                    return foot;
                };
                if now >= until {
                    let other = edges.iter().find(|e| e.window != window && usable(e));
                    let to = match other.filter(|_| self.roll(2) == 0) {
                        Some(e) => Destination::Window {
                            window: e.window,
                            offset: pos.0.clamp(left.max(e.left), right.min(e.right)) - e.origin,
                        },
                        None => Destination::Desktop((
                            (pos.0 + if self.roll(2) == 0 { 90 } else { -90 }).clamp(left, right),
                            bottom,
                        )),
                    };
                    self.phase = Phase::Jump {
                        from: pos,
                        to,
                        start: now,
                    };
                    return pos;
                }
                let next = offset + (stroll_to - offset).clamp(-2, 2);
                if let Some(p) = point_on(window, next) {
                    self.phase = Phase::Watch {
                        window,
                        offset: next,
                        until,
                        stroll_to,
                    };
                    p
                } else {
                    self.phase = Phase::Watch {
                        window,
                        offset,
                        until,
                        stroll_to: offset,
                    };
                    pos
                }
            }
            Phase::Fall => {
                let y = (foot.1 + 12).min(bottom);
                if y == bottom {
                    self.rest(now, curiosity);
                }
                (foot.0, y)
            }
        }
    }

    fn rest(&mut self, now: Instant, curiosity: u8) {
        self.phase = Phase::Rest(
            now + Duration::from_millis(1800 + self.roll(3800) + u64::from(100 - curiosity) * 35),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pets_choose_independent_two_dimensional_paths_without_windows() {
        let area = RECT {
            left: -1920,
            top: -120,
            right: 0,
            bottom: 960,
        };
        let start = Instant::now();
        let home = -930;
        let mut paths = Vec::new();
        for id in [1, 2] {
            let mut pet = Explorer::new(id, start);
            let mut pos = (home, 958);
            let mut path = Vec::new();
            for tick in 0..1100 {
                pos = pet.step(
                    start + Duration::from_millis(33 * tick),
                    pos,
                    Outing {
                        area,
                        home,
                        range: 300,
                        curiosity: 60,
                        walking: true,
                        edges: &[],
                        owner: None,
                        sociability: 0,
                        vigor: 0,
                    },
                );
                assert!((home - 300..=home + 300).contains(&pos.0));
                assert!((-30..=958).contains(&pos.1));
                path.push(pos);
            }
            assert!(path.iter().any(|p| p.1 < 650));
            assert!(path.iter().any(|p| (p.0 - home).abs() > 80));
            paths.push(path);
        }
        assert_ne!(paths[0], paths[1]);
    }

    #[test]
    fn approach_respects_distance_and_switch_and_edges_stay_in_bounds() {
        let start = Instant::now();
        let area = RECT {
            left: 0,
            top: 0,
            right: 900,
            bottom: 640,
        };
        let mut outing = Outing {
            area,
            home: 440,
            range: 0,
            curiosity: 80,
            walking: true,
            edges: &[],
            owner: Some((700, 360)),
            sociability: 95,
            vigor: 95,
        };
        let mut e = Explorer::new(8, start);
        e.phase = Phase::Approach(start + Duration::from_secs(6));
        let mut foot = (460, 360);
        for i in 1..70 {
            foot = e.step(start + Duration::from_millis(i * 33), foot, outing);
            if !e.following() {
                break;
            }
        }
        assert!((80..=88).contains(&(700 - foot.0)));
        e.phase = Phase::Approach(start + Duration::from_secs(6));
        outing.owner = None;
        assert_eq!(e.step(start, foot, outing), foot);
        assert!(!e.following());
        let mut climbed = false;
        let mut ran = false;
        for i in 0..12000 {
            foot = e.step(start + Duration::from_millis(i * 33), foot, outing);
            assert_eq!(constrain(foot, area), foot);
            if matches!(e.phase, Phase::Climb(_)) {
                climbed = true;
                assert!(matches!(foot.0, 45 | 855));
            }
            ran |= e.running();
        }
        assert!(climbed && ran);
    }

    #[test]
    fn a_second_window_can_be_reached_from_a_perch() {
        let area = RECT {
            left: 0,
            top: 0,
            right: 1200,
            bottom: 900,
        };
        let edges = [
            Ledge {
                window: 1,
                origin: 80,
                left: 110,
                right: 380,
                y: 200,
            },
            Ledge {
                window: 2,
                origin: 620,
                left: 650,
                right: 900,
                y: 360,
            },
        ];
        let start = Instant::now();
        let mut crossed = false;
        for id in 1..12 {
            let mut pet = Explorer::new(id, start);
            pet.phase = Phase::Watch {
                window: 1,
                offset: 60,
                stroll_to: 60,
                until: start,
            };
            let outing = Outing {
                area,
                home: 600,
                range: 0,
                curiosity: 70,
                walking: true,
                edges: &edges,
                owner: None,
                sociability: 0,
                vigor: 0,
            };
            let mut foot = pet.step(start, (140, 200), outing);
            foot = pet.step(start + Duration::from_secs(2), foot, outing);
            if matches!(pet.phase, Phase::Watch { window: 2, .. }) {
                assert_eq!(foot.1, 360);
                crossed = true;
                break;
            }
        }
        assert!(crossed);
    }
}
