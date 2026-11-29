use crate::{cell_width, width::graphemes};

#[doc(hidden)]
pub fn js_whitespace(ch: char) -> bool {
    matches!(ch as u32, 0x9..=0xd | 0x20 | 0xa0 | 0x1680 | 0x2000..=0x200a | 0x2028..=0x2029 | 0x202f | 0x205f | 0x3000 | 0xfeff)
}

pub(crate) fn remove_sequences(text: &str, sequence: impl Fn(&str) -> Option<usize>) -> String {
    let mut result = String::new();
    let mut rest = text;
    while let Some(ch) = rest.chars().next() {
        if let Some(len) = sequence(rest) {
            rest = &rest[len..];
        } else {
            result.push(ch);
            rest = &rest[ch.len_utf8()..];
        }
    }
    result
}

pub fn terminal_text(text: &str, single_line: bool) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let esc = char::from(27);
    let text = if text.contains(esc) {
        let osc = remove_sequences(&text, |rest| {
            let payload = rest.strip_prefix("\x1b]")?;
            let end = payload.find([char::from(7), esc]).unwrap_or(payload.len());
            let suffix = &payload[end..];
            let terminator = if suffix.starts_with("\x1b\\") {
                2
            } else if suffix.starts_with(char::from(7)) {
                1
            } else if suffix.is_empty() {
                0
            } else {
                return None;
            };
            Some(2 + end + terminator)
        });
        remove_sequences(&osc, |rest| {
            let payload = rest.strip_prefix(esc)?;
            payload
                .starts_with(['P', '_', 'X', '^'])
                .then(|| payload.find("\x1b\\").map_or(rest.len(), |end| 3 + end))
        })
    } else {
        text
    };
    let csi = remove_sequences(&text, |rest| {
        let payload = rest
            .strip_prefix("\x1b[")
            .or_else(|| rest.strip_prefix(char::from(155)))?;
        let mut bytes = payload.bytes().peekable();
        let mut len = rest.len() - payload.len();
        while bytes.next_if(|byte| (b'0'..=b'?').contains(byte)).is_some() {
            len += 1;
        }
        while bytes.next_if(|byte| (b' '..=b'/').contains(byte)).is_some() {
            len += 1;
        }
        match bytes.next() {
            Some(b'@'..=b'~') => Some(len + 1),
            None | Some(b'\n') => Some(len),
            _ => None,
        }
    });
    let text = remove_sequences(&csi, |rest| {
        let tail = rest.strip_prefix(esc)?;
        Some(
            1 + tail
                .chars()
                .next()
                .filter(|&ch| ch != '\n')
                .map_or(0, char::len_utf8),
        )
    });
    text.chars()
        .filter_map(|ch| {
            if !matches!(ch as u32, 0..=31 | 127..=159) {
                Some(ch)
            } else if single_line {
                Some(' ')
            } else {
                matches!(ch, '\t' | '\n').then_some(ch)
            }
        })
        .collect()
}

#[derive(Clone, Copy, Debug, Default, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Split {
    #[default]
    Grapheme,
    Codepoint,
}

pub struct WrapOptions<'a> {
    pub hang: usize,
    pub sanitize_chunk: Option<&'a dyn Fn(&str) -> String>,
    pub keep_tokens_whole: bool,
    pub split: Split,
}

impl Default for WrapOptions<'_> {
    fn default() -> Self {
        Self {
            hang: 4,
            sanitize_chunk: None,
            keep_tokens_whole: false,
            split: Split::Grapheme,
        }
    }
}

pub(crate) fn segments(text: &str, split: Split) -> Box<dyn Iterator<Item = &str> + '_> {
    match split {
        Split::Grapheme => Box::new(graphemes(text)),
        Split::Codepoint => Box::new(
            text.char_indices()
                .map(|(i, ch)| &text[i..i + ch.len_utf8()]),
        ),
    }
}

pub fn wrap(
    text: &str,
    columns: Option<i32>,
    options: WrapOptions<'_>,
) -> Result<Vec<String>, String> {
    let text = terminal_text(text, false).replace('\t', " ");
    let Some(columns) = columns else {
        return Ok(text.split('\n').map(str::to_owned).collect());
    };
    if columns < 0 || (columns == 0 && matches!(options.split, Split::Grapheme)) {
        return Err(match options.split {
            Split::Codepoint => "wrap columns must be non-negative in codepoint mode",
            Split::Grapheme => "wrap columns must be positive",
        }
        .into());
    }
    let columns = columns as usize;
    let chunk = |value: &str| {
        terminal_text(
            &options
                .sanitize_chunk
                .map_or_else(|| value.to_owned(), |f| f(value)),
            false,
        )
    };
    let fits = |left: &str, right: &str| cell_width(&chunk(&format!("{left}{right}"))) <= columns;
    let mut lines = Vec::new();
    for part in text.split('\n') {
        let content = part.trim_start_matches(js_whitespace);
        let lead = cell_width(&part[..part.len() - content.len()]).min(columns / 2);
        let pad = " ".repeat(lead.saturating_add(options.hang).min(columns / 2));
        let mut line = " ".repeat(lead);
        let mut start = line.len();
        let first = lines.len();
        let mut push = |line: &mut String, start: &mut usize| {
            lines.push(chunk(line.trim_end_matches(js_whitespace)));
            line.clone_from(&pad);
            *start = pad.len();
        };
        let mut rest = content;
        while let Some(ch) = rest.chars().next() {
            let whitespace = js_whitespace(ch);
            let end = rest
                .find(|c| js_whitespace(c) != whitespace)
                .unwrap_or(rest.len());
            let token = &rest[..end];
            rest = &rest[end..];
            if fits(&line, token) {
                line.push_str(token);
                continue;
            }
            if line.len() != start {
                push(&mut line, &mut start);
            }
            if whitespace {
                continue;
            }
            if options.keep_tokens_whole {
                line.push_str(token);
                continue;
            }
            for segment in segments(token, options.split) {
                if line.len() != start && !fits(&line, segment) {
                    push(&mut line, &mut start);
                }
                line.push_str(segment);
            }
        }
        if line.len() != start || lines.len() == first {
            lines.push(chunk(line.trim_end_matches(js_whitespace)));
        }
    }
    Ok(lines)
}
