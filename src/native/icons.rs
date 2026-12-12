//! 10 × 10 pixel icons. `k` is the outline (theme ink), `a`/`b`/`c` are the icon colours,
//! `w` is a highlight and `.` is transparent.

use super::paint::{rect, Paint};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Icon {
    Berry,
    Bento,
    Rice,
    Bowl,
    Bath,
    Broom,
    Bed,
    Toy,
    Egg,
    Plant,
    Pack,
    House,
    Book,
    Dex,
    Gear,
    Heart,
    Seed,
    Pebble,
    Glass,
    Stamp,
    Paper,
    Bolt,
    Ember,
    Leaf,
    Shell,
    Postcard,
    Swap,
    Cancel,
    Plus,
    Star,
    Left,
    Right,
}

struct Glyph {
    rows: [&'static str; 10],
    colors: [u32; 3],
}

fn glyph(icon: Icon) -> Glyph {
    use Icon::*;
    let (rows, colors) = match icon {
        Berry => (
            [
                ".....kk...",
                "....kbbk..",
                "..kkkbkk..",
                ".kaaaaaak.",
                "kawaaaaaak",
                "kawaaaaaak",
                "kaaaaaaaak",
                "kaaaaaaaak",
                ".kaaaaaak.",
                "..kkkkkk..",
            ],
            [0xe0605a, 0x6fae5a, 0],
        ),
        Bento => (
            [
                "..........",
                ".kkkkkkkk.",
                "kwwbwbaabk",
                "kwbwwbbaak",
                "kwwbwbaabk",
                "kcccccccck",
                "kaaccccaak",
                "kaaaaaaaak",
                ".kkkkkkkk.",
                "..........",
            ],
            [0xba6048, 0x72934f, 0xe0ac70],
        ),
        Rice => (
            [
                "..........",
                "....kk....",
                "...kwwk...",
                "..kwwawk..",
                "..kwwwwk..",
                ".kwwawwwk.",
                ".kwwbbwwk.",
                "kwwbbbbwwk",
                "kccbbbbcck",
                ".kkkkkkkk.",
            ],
            [0xb85866, 0x3d5f51, 0xddcfaa],
        ),
        Bowl => (
            [
                "..........",
                "..........",
                "...bbbb...",
                "..bbcbbb..",
                ".kbbbbcbk.",
                "kkkkkkkkkk",
                "kaaaaaaaak",
                ".kaawaaak.",
                "..kaaaak..",
                "...kkkk...",
            ],
            [0xc98b4e, 0xe8c27a, 0xb5894f],
        ),
        Bath => (
            [
                "....k.....",
                "...kak..kk",
                "...kak.kwk",
                "..kaaak.kk",
                "..kawak...",
                ".kawaaak..",
                ".kaaaaak..",
                ".kaaaaak..",
                "..kaaak...",
                "...kkk....",
            ],
            [0x5aa6d6, 0, 0],
        ),
        Broom => (
            [
                "........kk",
                ".......kak",
                "......kak.",
                ".....kak..",
                "....kak...",
                "..kkkk....",
                ".kbbbbk...",
                "kbbbbk....",
                "kbkbk.....",
                "kkkk......",
            ],
            [0xb0814a, 0xe3c36d, 0],
        ),
        Bed => (
            [
                "..........",
                "c.........",
                "c.........",
                "cww.......",
                "cwwaaaaaac",
                "caaaaaaaac",
                "cccccccccc",
                "c........c",
                "c........c",
                "..........",
            ],
            [0xc27f8e, 0, 0x8a6440],
        ),
        Egg => (
            [
                "....kk....",
                "...kwwk...",
                "..kwwaak..",
                "..kwwbak..",
                ".kawwwwwk.",
                ".kbwwwaak.",
                ".kwwwaaak.",
                ".kcwwwcbk.",
                "..kcccck..",
                "...kkkk...",
            ],
            [0x53bfa6, 0x388271, 0xf6d494],
        ),
        Toy => (
            [
                "...kkkk...",
                "..kaaaak..",
                ".kawaaaak.",
                "kbbbbbbbbk",
                "kbbbbbbbbk",
                "kaaaaaaaak",
                "kaaaaaaaak",
                ".kbbbbbbk.",
                "..kaaaak..",
                "...kkkk...",
            ],
            [0xe0605a, 0xf2c45e, 0],
        ),
        Plant => (
            [
                "....a.....",
                "...aaa.a..",
                "..aawa.aa.",
                "a.aaa.aaa.",
                "aa.a.aa...",
                ".aaaaa....",
                "..kkkkkk..",
                "..kbbbbk..",
                "...kbbk...",
                "...kkkk...",
            ],
            [0x5f9e5a, 0xc27a4a, 0],
        ),
        Pack => (
            [
                "...kkkk...",
                "..k....k..",
                ".kkkkkkkk.",
                "kaaaaaaaak",
                "kawaaaaaak",
                "kbbbbbbbbk",
                "kaakkkkaak",
                "kaakbbkaak",
                "kaaaaaaaak",
                ".kkkkkkkk.",
            ],
            [0xc98b4e, 0x8a5a32, 0],
        ),
        House => (
            [
                "....kk....",
                "...kaak...",
                "..kaaaak..",
                ".kaaaaaak.",
                "kaaaaaaaak",
                ".kbbbbbbk.",
                ".kbbccbbk.",
                ".kbbccbbk.",
                ".kbbccbbk.",
                ".kkkkkkkk.",
            ],
            [0xd9653a, 0xf3e3c3, 0x8a5a32],
        ),
        Book => (
            [
                "..kkkkkkk.",
                ".kaaaaaaak",
                ".kawwwwaak",
                ".kaaaaaaak",
                ".kaaaaaaak",
                ".kaaabaaak",
                ".kaaabaaak",
                ".kaaabaaak",
                ".kkkkkkkkk",
                "..........",
            ],
            [0x4f8a5e, 0xe9c97e, 0],
        ),
        Dex => (
            [
                "...kkkk...",
                ".kkaaaakk.",
                ".kawaaaak.",
                "kaaakkaaak",
                "kkkkwwkkkk",
                "kwwwkkwwwk",
                "kwwwwwwwwk",
                ".kwwwwwwk.",
                ".kkwwwwkk.",
                "...kkkk...",
            ],
            [0xe0605a, 0, 0],
        ),
        Gear => (
            [
                "...k..k...",
                "..kakkak..",
                ".kaaaaaak.",
                "kaaakkaaak",
                ".kakwwkak.",
                ".kakwwkak.",
                "kaaakkaaak",
                ".kaaaaaak.",
                "..kakkak..",
                "...k..k...",
            ],
            [0x8a9aa0, 0, 0],
        ),
        Heart => (
            [
                "..........",
                ".kk...kk..",
                "kaak.kaak.",
                "kawaakaaak",
                "kaaaaaaaak",
                ".kaaaaaak.",
                "..kaaaak..",
                "...kaak...",
                "....kk....",
                "..........",
            ],
            [0xe07a8a, 0, 0],
        ),
        Seed => (
            [
                "..........",
                "....bb....",
                "...b.bb...",
                "....b.....",
                "...kkkk...",
                "..kaaaak..",
                ".kawaaaak.",
                ".kaaaaaak.",
                "..kaaaak..",
                "...kkkk...",
            ],
            [0xb58a4a, 0x6fae5a, 0],
        ),
        Pebble => (
            [
                "..........",
                "..........",
                "...kkkk...",
                "..kaaaakk.",
                ".kawaaaaak",
                "kaaaaaabak",
                "kaaaaabbak",
                ".kbbbbbbk.",
                "..kkkkkk..",
                "..........",
            ],
            [0xa3abae, 0x7a8386, 0],
        ),
        Shell => (
            [
                "..........",
                "..kk.kk...",
                ".kabkbakk.",
                "kbabababak",
                "kabawabaak",
                "kababababk",
                ".kabbbbak.",
                "..kabbak..",
                "...kkkk...",
                "..........",
            ],
            [0xf1b49b, 0xcd8c80, 0xf5d1ae],
        ),
        Leaf => (
            [
                ".......kk.",
                ".....kkak.",
                "...kkabak.",
                "..kabbbak.",
                ".kababak..",
                ".kabbak...",
                "..kbakk...",
                "..kbk.....",
                ".kk.......",
                "..........",
            ],
            [0x71a468, 0x3d7650, 0x0],
        ),
        Ember => (
            [
                ".....kk...",
                "....kaak..",
                "...kabak..",
                "..kabbabk.",
                ".kaabwabak",
                ".kacabbbak",
                "..kabaakk.",
                "...kbak...",
                "....kk....",
                "..........",
            ],
            [0xe87848, 0xffbf56, 0xb74f38],
        ),
        Bolt => (
            [
                "....kkk...",
                "...kabbk..",
                "..kaabbak.",
                ".kaabbbaak",
                "kaabbbbaak",
                "kaaaabbaak",
                ".kabbbbak.",
                "..kabakk..",
                "...kkk....",
                "..........",
            ],
            [0xdbaa3d, 0xffe680, 0x0],
        ),
        Paper => (
            [
                "..kkkkkk..",
                ".kaaaabkk.",
                ".kawwaabk.",
                ".kacccaak.",
                ".kaacaaak.",
                ".kaccacak.",
                ".kaaacaak.",
                ".kabaaaak.",
                "..kkkkkk..",
                "..........",
            ],
            [0xe4c88e, 0xc29f6d, 0x856c61],
        ),
        Stamp => (
            [
                "...kkkk...",
                "..kabbak..",
                "..kabbak..",
                "...kbbk...",
                "...kaak...",
                ".kkkaakkk.",
                "kaaaaaaaak",
                "kbbbbbbbbk",
                ".kkkkkkkk.",
                "..........",
            ],
            [0xbe8958, 0x97674e, 0x0],
        ),
        Glass => (
            [
                "....kk....",
                "...kwak...",
                "..kwaaak..",
                ".kwaaaabk.",
                "kaaaaaabbk",
                ".kaaaabbk.",
                "..kaabbk..",
                "...kbbk...",
                "....kk....",
                "..........",
            ],
            [0x7fd0d2, 0x4fa3b0, 0],
        ),
        Postcard => (
            [
                "..........",
                "kkkkkkkkkk",
                "kaaaaaabbk",
                "kakkkaabbk",
                "kaaaaaaaak",
                "kakkkkaaak",
                "kaaaaaaaak",
                "kakkkaaaak",
                "kkkkkkkkkk",
                "..........",
            ],
            [0xf6efdc, 0xe0605a, 0],
        ),
        Swap => (
            [
                "......k...",
                "......kk..",
                "kkkkkkkkk.",
                "......kk..",
                "......k...",
                "...k......",
                "..kk......",
                ".kkkkkkkkk",
                "..kk......",
                "...k......",
            ],
            [0, 0, 0],
        ),
        Cancel => (
            [
                "..........",
                ".kk....kk.",
                "..kk..kk..",
                "...kkkk...",
                "....kk....",
                "...kkkk...",
                "..kk..kk..",
                ".kk....kk.",
                "..........",
                "..........",
            ],
            [0, 0, 0],
        ),
        Plus => (
            [
                "..........",
                "....kk....",
                "....kk....",
                "....kk....",
                ".kkkkkkkk.",
                ".kkkkkkkk.",
                "....kk....",
                "....kk....",
                "....kk....",
                "..........",
            ],
            [0, 0, 0],
        ),
        Star => (
            [
                "....kk....",
                "....aa....",
                "...kaak...",
                "kkkaaaakkk",
                ".kaawaaak.",
                "..kaaaak..",
                "..kaaaak..",
                ".kaakkaak.",
                ".kak..kak.",
                ".kk....kk.",
            ],
            [0xf2c45e, 0, 0],
        ),
        Left => (
            [
                "..........",
                ".....k....",
                "....kk....",
                "...kkk....",
                "..kkkk....",
                "..kkkk....",
                "...kkk....",
                "....kk....",
                ".....k....",
                "..........",
            ],
            [0, 0, 0],
        ),
        Right => (
            [
                "..........",
                "....k.....",
                "....kk....",
                "....kkk...",
                "....kkkk..",
                "....kkkk..",
                "....kkk...",
                "....kk....",
                "....k.....",
                "..........",
            ],
            [0, 0, 0],
        ),
    };
    Glyph { rows, colors }
}

pub(super) fn for_item(key: &str) -> Icon {
    match key {
        "berry" => Icon::Berry,
        "bento" => Icon::Bento,
        "berry_rice" => Icon::Rice,
        "bowl" | "kibble" => Icon::Bowl,
        "seed" => Icon::Seed,
        "pebble" => Icon::Pebble,
        "glass" | "river_glass" => Icon::Glass,
        "shell" => Icon::Shell,
        "leaf" => Icon::Leaf,
        "ember" => Icon::Ember,
        "bolt" => Icon::Bolt,
        "paper" => Icon::Paper,
        "stamp" => Icon::Stamp,
        _ => Icon::Star,
    }
}

impl Paint {
    /// Draws an icon at `(x, y)` with each source pixel as a `scale`-sized block.
    pub unsafe fn icon(&self, icon: Icon, x: i32, y: i32, scale: i32, outline: u32) {
        let g = glyph(icon);
        for (row, line) in g.rows.iter().enumerate() {
            let bytes = line.as_bytes();
            let mut col = 0;
            while col < bytes.len() {
                let color = match bytes[col] {
                    b'k' => outline,
                    b'a' => g.colors[0],
                    b'b' => g.colors[1],
                    b'c' => g.colors[2],
                    b'w' => 0xfffdf4,
                    _ => {
                        col += 1;
                        continue;
                    }
                };
                let start = col;
                while col < bytes.len() && bytes[col] == bytes[start] {
                    col += 1;
                }
                self.fill(
                    rect(
                        x + start as i32 * scale,
                        y + row as i32 * scale,
                        (col - start) as i32 * scale,
                        scale,
                    ),
                    color,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_a_ten_by_ten_grid() {
        use Icon::*;
        for icon in [
            Berry, Bento, Rice, Bowl, Bath, Broom, Bed, Toy, Egg, Plant, Pack, House, Book, Dex,
            Gear, Heart, Seed, Pebble, Glass, Shell, Leaf, Ember, Bolt, Paper, Stamp, Postcard,
            Swap, Cancel, Plus, Star, Left, Right,
        ] {
            let g = glyph(icon);
            assert!(
                g.rows
                    .iter()
                    .all(|r| r.len() == 10 && r.bytes().all(|b| b".kabcw".contains(&b))),
                "{icon:?}"
            );
        }
    }
}
