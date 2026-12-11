/// Desktop items, painted on a 16-pixel grid. The layers preserve transparent hit areas.
#[derive(Clone, Copy)]
pub(crate) enum Prop {
    Berry,
    Bowl,
    Dropping,
}

const BERRY: [&str; 16] = [
    "................",
    "........ss..gg..",
    ".....gg.s..gGg..",
    ".....gGgsgGGg...",
    "......ggsGgg....",
    "....KKKssKKK....",
    "...KLLRRRRrrK...",
    "..KLLhLRRrrrRK..",
    "..KLhhLRrrRLRK..",
    "..KLLRRKrrLRrK..",
    "...KRRrKRRRrK...",
    "...KrrKKKrrrK...",
    "....KKRRLRKK....",
    ".....KrRRrK.....",
    "......KrrK......",
    ".......KK.......",
];
const BOWL: [&str; 16] = [
    "................",
    "................",
    "................",
    "................",
    ".......oOO......",
    "....oOOoCooOo...",
    "...oCOooOcoCOo..",
    "..oOoCoOooOoCo..",
    ".KttttttttttttK.",
    ".KtmmmmmmmmmmtK.",
    ".KmmTmmmmmmTmmK.",
    ".KmmTTTTTTTTmmK.",
    "..KmmTTTTTTmmK..",
    "..KmmmmmmmmmmK..",
    "...KKKKKKKKKK...",
    "................",
];
const DROPPING: [&str; 16] = [
    "................",
    "................",
    "........kk......",
    ".......kAk......",
    "......kaAAk.....",
    "......kAAakk....",
    "....kkaaaaaak...",
    "...kaAAaaabbbk..",
    "....kaabbbbk....",
    "..kkkaaaaaaakk..",
    ".kaAAAaaaaabbbk.",
    ".kaaaaaabbbbbbK.",
    "..kbbbbbbbbbbk..",
    "...kkkkkkkkkk...",
    "................",
    "................",
];
pub(crate) const SIZE: i32 = 32;

pub(crate) fn pixels(prop: Prop, bite: u8) -> Vec<u8> {
    let rows = match prop {
        Prop::Berry => &BERRY,
        Prop::Bowl => &BOWL,
        Prop::Dropping => &DROPPING,
    };
    let mut out = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (col, row) = ((x / 2) as usize, (y / 2) as usize);
            let mut mark = rows[row].as_bytes()[col];
            match prop {
                Prop::Berry if bite > 0 && col >= 11 && row >= 5 => mark = b'.',
                Prop::Berry if bite > 1 && col >= 7 && row >= 4 => mark = b'.',
                Prop::Bowl if row < 8 && (bite == 2 || bite == 1 && (row < 6 || col > 9)) => {
                    mark = b'.'
                }
                _ => {}
            }
            let color: u32 = match mark {
                b'.' => {
                    out.extend_from_slice(&[0; 4]);
                    continue;
                }
                b'K' => 0x473b42,
                b's' => 0x725134,
                b'g' => 0x446e45,
                b'G' => 0x96bb64,
                b'R' => 0xd95161,
                b'r' => 0xad394f,
                b'L' => 0xf48781,
                b'h' => 0xffd2ae,
                b'o' => 0x8f552e,
                b'O' => 0xe9b86b,
                b'C' => 0xf4d79b,
                b'c' => 0xac7139,
                b't' => 0xd5f2e6,
                b'm' => 0x689ba0,
                b'T' => 0x8fc1bc,
                b'k' => 0x684632,
                b'A' => 0xcc9a65,
                b'a' => 0xaf794e,
                b'b' => 0x8c5b40,
                _ => unreachable!("unmapped prop colour"),
            };
            let [b, g, r, _] = color.to_le_bytes();
            out.extend_from_slice(&[b, g, r, 255]);
        }
    }
    out
}
