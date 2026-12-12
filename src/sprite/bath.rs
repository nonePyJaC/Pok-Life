use super::Frame;
use std::time::Duration;

pub(crate) const DURATION: Duration = Duration::from_millis(2400);
const PAD: i32 = 16;

pub(crate) fn tick(remaining: Duration) -> u8 {
    (DURATION.saturating_sub(remaining).as_millis() / 100).min(23) as u8
}

pub(crate) fn window_origin(point: (i32, i32), scale: i32, bathing: bool) -> (i32, i32) {
    let inset = if bathing { PAD * scale } else { 0 };
    (point.0 - inset, point.1 - inset)
}

// All coordinates are source pixels. Scaling after composition keeps the prop
// and the pet on the same pixel grid at every supported desktop scale.
struct Canvas {
    width: i32,
    pixels: Vec<u8>,
}

impl Canvas {
    fn span(&mut self, y: i32, left: i32, right: i32, rgb: u32) {
        let height = self.pixels.len() as i32 / (4 * self.width);
        if !(0..height).contains(&y) {
            return;
        }
        let [b, g, r, _] = rgb.to_le_bytes();
        for x in left.max(0)..=right.min(self.width - 1) {
            let i = ((y * self.width + x) * 4) as usize;
            self.pixels[i..i + 4].copy_from_slice(&[b, g, r, 255]);
        }
    }

    fn bubble(&mut self, x: i32, y: i32, age: i32) {
        if age == 0 || age >= 8 {
            self.span(y, x, x, 0xb3edea);
        } else {
            self.span(y - 1, x, x + 1, 0xd6f8f6);
            self.span(y, x - 1, x - 1, 0xf7ffff);
            self.span(y, x + 2, x + 2, 0x6eb8cf);
            self.span(y + 1, x, x + 1, 0x84cfd8);
        }
    }

    fn glint(&mut self, x: i32, y: i32, radius: i32) {
        self.span(y, x - radius, x + radius, 0xffefb0);
        for dy in -radius..=radius {
            self.span(y + dy, x, x, 0xfff9df);
        }
    }
}

pub(crate) fn render(base: &Frame, tick: u8, herbal: bool) -> Frame {
    let (width, height) = (base.width + 2 * PAD, base.height + 2 * PAD);
    let mut canvas = Canvas {
        width,
        pixels: vec![0; (width * height * 4) as usize],
    };
    let (cx, foot) = (PAD + base.anchor.0, PAD + base.anchor.1);
    let half = (base.width / 2 + 2).clamp(10, 64);
    let rim = foot - 7;
    let pipe = cx - half + 1;
    let top = PAD + base.visible_bounds.1 - 8;
    for y in top + 2..rim {
        canvas.span(y, pipe - 1, pipe - 1, 0x486d81);
        canvas.span(y, pipe, pipe, 0xa5caca);
    }
    canvas.span(top + 1, pipe, pipe + 1, 0xa5caca);
    canvas.span(top, pipe + 1, pipe + 5, 0xc8e4de);
    canvas.span(top + 1, pipe + 5, pipe + 6, 0x86adae);
    canvas.span(top + 2, pipe + 4, pipe + 8, 0x558394);
    canvas.span(top + 3, pipe + 3, pipe + 9, 0xc3e1dc);
    // Water pulses in short staggered streams and stops for the final rinse-off.
    if tick < 18 {
        for lane in 0..3 {
            for drop in 0..2 {
                let offset = (i32::from(tick) * 2 + lane * 3 + drop * 7) % 14;
                let x = pipe + 3 + lane * 2 + offset / 6;
                let y = top + 5 + offset;
                if y < rim - 2 {
                    canvas.span(y, x, x, 0x7ad1e6);
                    canvas.span(y + 1, x, x, 0xc4f4f4);
                }
            }
        }
    }
    // A dark rear rim and a pale water surface sit behind the bather.
    canvas.span(rim - 3, cx - half + 3, cx + half - 3, 0x426b83);
    canvas.span(rim - 2, cx - half + 1, cx + half - 1, 0xafdfde);
    canvas.span(rim - 1, cx - half, cx + half, 0x6bbecb);
    canvas.span(rim, cx - half, cx + half, 0x83d9db);

    let bob = i32::from((4..16).contains(&tick) && (tick / 3) % 2 == 1);
    for (i, pixel) in base.pixels.chunks_exact(4).enumerate() {
        if pixel[3] == 0 {
            continue;
        }
        let x = PAD + i as i32 % base.width;
        let y = PAD + i as i32 / base.width - 5 + bob;
        let j = ((y * width + x) * 4) as usize;
        canvas.pixels[j..j + 4].copy_from_slice(pixel);
    }

    // The rolled rim, enamel wall and two short feet cover only the lowest rows.
    for (dy, inset, color) in [
        (0, 0, 0x416981),
        (1, 0, 0xe7faf2),
        (2, 1, 0x95d8d6),
        (3, 1, 0x8ccdd0),
        (4, 2, 0x77bec5),
        (5, 3, 0x69a9b6),
        (6, 4, 0x447d94),
    ] {
        canvas.span(rim + dy, cx - half + inset, cx + half - inset, color);
    }
    for x in [cx - half + 4, cx + half - 5] {
        canvas.span(foot, x, x + 1, 0x31576c);
    }
    canvas.span(rim + 2, cx - half + 3, cx - half + 6, 0xc9eee4);

    // Emit from the water at the sides so the face always stays readable.
    let phase = i32::from(tick);
    for (start, side) in [(0, -1), (4, 1), (8, -1), (12, 1)] {
        let age = phase - start;
        if (0..10).contains(&age) {
            let x = cx + side * (half - 2 + age / 4);
            if herbal && start % 8 == 0 {
                // Two pixel leaves float up alongside the foam.
                let y = rim - 2 - age;
                canvas.span(y, x - 1, x + 1, 0x528254);
                canvas.span(y - 1, x, x + 2, 0x99d56d);
                canvas.span(y - 2, x + 2, x + 2, 0xe5f493);
            } else {
                canvas.bubble(x, rim - 2 - age, age);
            }
        }
    }
    if (18..23).contains(&tick) {
        canvas.glint(cx - half + 1, rim - 10, if tick == 20 { 2 } else { 1 });
    }
    if (21..24).contains(&tick) {
        canvas.glint(cx + half - 2, rim - 6, 1);
    }
    Frame::new(width, height, (cx, foot), base.millis, canvas.pixels)
}
