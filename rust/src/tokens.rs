use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::OnceLock};

macro_rules! names {
    ($name:ident: $($variant:ident),+) => {
        #[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
        #[serde(rename_all = "lowercase")]
        pub enum $name { $($variant),+ }
        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
        }
    };
}

names!(Role: Header, Section, Key, Value, Success, Warning, Error, Hint, Accent);
names!(MarkerName: Ok, Fail, Warn, Absent, Unknown, Pending, Active, Next);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    pub roles: BTreeMap<Role, String>,
    pub markers: BTreeMap<MarkerName, Marker>,
    pub section_marker: SectionMarker,
    pub marker_column: usize,
}

#[derive(Deserialize)]
pub struct Marker {
    pub glyph: String,
    pub ascii: String,
    pub role: Role,
}

#[derive(Deserialize)]
pub struct SectionMarker {
    pub glyph: String,
    pub ascii: String,
}

pub const MARKER_COLUMN: usize = 2;
pub const SGR_RESET: &str = "\x1b[0m";

pub fn tokens() -> &'static Tokens {
    static TOKENS: OnceLock<Tokens> = OnceLock::new();
    TOKENS.get_or_init(|| {
        serde_json::from_str(include_str!("../../tokens/v1.json")).expect("valid v1 tokens")
    })
}

pub(crate) fn marker(name: MarkerName, ascii: bool) -> &'static str {
    let value = &tokens().markers[&name];
    if ascii {
        &value.ascii
    } else {
        &value.glyph
    }
}

pub fn marker_cell(name: MarkerName, ascii: bool) -> String {
    let text = marker(name, ascii);
    format!(
        "{text}{}",
        " ".repeat(MARKER_COLUMN.saturating_sub(crate::cell_width(text)))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_and_token_parity() {
        let tokens = tokens();
        assert_eq!(tokens.roles.keys().copied().collect::<Vec<_>>(), Role::ALL);
        assert_eq!(
            tokens.markers.keys().copied().collect::<Vec<_>>(),
            MarkerName::ALL
        );
        assert_eq!(tokens.marker_column, MARKER_COLUMN);
    }
}
