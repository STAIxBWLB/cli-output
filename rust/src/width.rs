#[path = "width_data.rs"]
mod data;

use data::*;

const ZERO_WIDTH_JOINER: char = '‍'; // U+200D
const TEXT_VARIATION_SELECTOR: char = '︎'; // U+FE0E
const EMOJI_VARIATION_SELECTOR: char = '️'; // U+FE0F
const COMBINING_KEYCAP: char = '⃣'; // U+20E3

const INDIC_MASK: u16 = 3;
const INDIC_CONSONANT: u16 = 1;
const INDIC_LINKER: u16 = 2;
const INDIC_EXTEND: u16 = 3;

#[derive(Clone, Copy)]
struct Properties {
    width: usize,
    flags: u16,
}

impl Properties {
    fn of(ch: char) -> Self {
        let cp = ch as u32;
        let index = RANGES.partition_point(|&(start, _, _, _)| start <= cp);
        let (_, _, width, flags) = RANGES[index - 1];
        Self {
            width: width.into(),
            flags,
        }
    }

    fn class(self) -> u8 {
        (self.flags & 15) as u8
    }

    fn indic_class(self, shift: u32) -> u16 {
        (self.flags >> shift) & INDIC_MASK
    }

    fn pictographic(self) -> bool {
        self.flags & 16 != 0
    }
}

pub(crate) fn graphemes(text: &str) -> impl Iterator<Item = &str> {
    clusters(text, false)
}

fn skin_tone(ch: char) -> bool {
    (0x1f3fb..=0x1f3ff).contains(&(ch as u32))
}

// Bun's width engine joins a skin tone only immediately after a modifier base.
// Intl.Segmenter keeps attached modifiers intact when wrapping.
fn clusters(text: &str, for_width: bool) -> impl Iterator<Item = &str> {
    let indic_shift = if for_width { 10 } else { 8 };
    let mut rest = text;
    std::iter::from_fn(move || {
        let mut chars = rest.char_indices();
        let (_, first) = chars.next()?;
        let mut left = Properties::of(first);
        let mut regional_count = usize::from(left.class() == REGIONAL);
        let mut pictographic_tail = left.pictographic();
        let mut pictographic_zwj = false;
        // GB9c needs a consonant followed by at least one linker.
        // Extend characters preserve the state but cannot start the sequence.
        let mut indic_consonant = left.indic_class(indic_shift) == INDIC_CONSONANT;
        let mut indic_linker = false;
        for (index, ch) in chars {
            let right = Properties::of(ch);
            let indic_class = right.indic_class(indic_shift);
            let (a, b) = (left.class(), right.class());
            let joined = if a == CR && b == LF {
                true
            } else if matches!(a, CR | LF | CONTROL) || matches!(b, CR | LF | CONTROL) {
                false
            } else {
                (a == L && matches!(b, L | V | LV | LVT))
                    || (matches!(a, LV | V) && matches!(b, V | T))
                    || (matches!(a, LVT | T) && b == T)
                    || (matches!(b, EXTEND | ZWJ | SPACING)
                        && (!for_width || !skin_tone(ch) || left.flags & 64 != 0))
                    || a == PREPEND
                    || (indic_linker && indic_class == INDIC_CONSONANT)
                    || (pictographic_zwj && a == ZWJ && right.pictographic())
                    || (a == REGIONAL && b == REGIONAL && regional_count % 2 == 1)
            };
            if !joined {
                let (head, tail) = rest.split_at(index);
                rest = tail;
                return Some(head);
            }
            regional_count = if b == REGIONAL { regional_count + 1 } else { 0 };
            pictographic_zwj = b == ZWJ && pictographic_tail;
            pictographic_tail = right.pictographic() || (b == EXTEND && pictographic_tail);
            match indic_class {
                INDIC_LINKER => indic_linker = indic_consonant,
                INDIC_EXTEND => {}
                _ => {
                    indic_consonant = indic_class == INDIC_CONSONANT;
                    indic_linker = false;
                }
            }
            left = right;
        }
        Some(std::mem::take(&mut rest))
    })
}

pub fn cell_width(text: &str) -> usize {
    let clean;
    let text =
        if text.contains(|ch: char| matches!(ch as u32, 0x1b | 0x90 | 0x98 | 0x9b | 0x9d..=0x9f)) {
            clean = crate::text::remove_sequences(text, width_escape);
            &clean
        } else {
            text
        };
    if text.is_ascii() {
        return text.bytes().filter(|b| (b' '..=b'~').contains(b)).count();
    }
    clusters(text, true).map(cluster_width).sum()
}

// Width ignores ECMA-48 escapes with Bun's recognizer. Report sanitization
// uses terminal_text's separate grammar and should run before report layout.
fn width_escape(rest: &str) -> Option<usize> {
    enum State {
        Escape,
        Intermediate,
        Csi,
        Osc,
        ControlString,
    }
    use State::*;
    let mut chars = rest.char_indices();
    let (_, first) = chars.next()?;
    let mut state = match first as u32 {
        0x1b => Escape,
        0x9b => Csi,
        0x9d => Osc,
        0x90 | 0x98 | 0x9e | 0x9f => ControlString,
        _ => return None,
    };
    for (index, ch) in chars {
        let cp = ch as u32;
        if cp == 0x1b {
            state = Escape;
            continue;
        }
        let after = index + ch.len_utf8();
        if matches!(cp, 0x18 | 0x1a | 0x9c) {
            return Some(after);
        }
        match state {
            Escape => {
                state = match ch {
                    '[' => Csi,
                    ']' => Osc,
                    'P' | 'X' | '^' | '_' => ControlString,
                    ' '..='/' => Intermediate,
                    '0'..='~' => return Some(after),
                    _ => return Some(index),
                }
            }
            Intermediate => return Some(after),
            Csi if ('@'..='~').contains(&ch) => return Some(after),
            Osc if cp == 0x07 => return Some(after),
            Csi | Osc | ControlString => (),
        }
    }
    Some(rest.len())
}

// Width rules follow the Bun 1.4.4 grapheme accumulator:
// https://github.com/oven-sh/bun/blob/bun-v1.4.4/src/jsc/bindings/stringWidth.cpp
fn cluster_width(cluster: &str) -> usize {
    let mut chars = cluster.chars();
    let first = chars.next().expect("nonempty cluster");
    let base = Properties::of(first);
    let remaining = chars.as_str();
    if first == COMBINING_KEYCAP
        || remaining.contains(COMBINING_KEYCAP)
        || (base.class() == REGIONAL && !remaining.is_empty())
    {
        return 2;
    }
    if base.flags & 128 != 0 && cluster.contains(|ch| skin_tone(ch) || ch == ZERO_WIDTH_JOINER) {
        return 2;
    }
    if remaining.contains([TEXT_VARIATION_SELECTOR, EMOJI_VARIATION_SELECTOR]) {
        return if base.flags & 32 != 0 && remaining.contains(EMOJI_VARIATION_SELECTOR) {
            2
        } else {
            base.width
        };
    }
    // The reference bounds the sum for an exceptionally long cluster.
    (base.width + chars.map(|ch| Properties::of(ch).width).sum::<usize>()).min(1023)
}
