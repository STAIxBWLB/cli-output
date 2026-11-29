use crate::{
    cell_width, terminal_text, text::js_whitespace, tokens, tokens::marker, wrap, MarkerName, Role,
    WrapOptions, SGR_RESET,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type Styles = BTreeMap<String, String>;

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
}
impl Span {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
    pub fn role(text: impl Into<String>, role: Role) -> Self {
        Self {
            role: Some(role),
            ..Self::plain(text)
        }
    }
    pub(crate) fn style_name(&self) -> Option<&str> {
        self.style.as_deref().filter(|name| !name.is_empty())
    }

    pub fn styled(text: impl Into<String>, style: impl Into<String>) -> Self {
        Self {
            style: Some(style.into()),
            ..Self::plain(text)
        }
    }
}

pub fn paint(spans: &[Span], color: bool, styles: &Styles) -> Result<String, String> {
    let mut out = String::new();
    for span in spans {
        let text = terminal_text(&span.text, false);
        let custom = span
            .style_name()
            .and_then(|name| styles.get(name))
            .filter(|s| !s.is_empty());
        if let Some(sgr) = custom {
            let valid = sgr
                .strip_prefix("\x1b[")
                .and_then(|s| s.strip_suffix('m'))
                .is_some_and(|s| {
                    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit() || b == b';')
                });
            if !valid {
                return Err(format!(
                    "invalid SGR for style {}",
                    span.style.as_deref().unwrap_or_default()
                ));
            }
        }
        if color && !text.is_empty() {
            if let Some(role) = span.role {
                let sgr = &tokens().roles[&role];
                if !sgr.is_empty() {
                    out.push_str(&format!("\x1b[{sgr}m{text}{SGR_RESET}"));
                    continue;
                }
            } else if let Some(sgr) = custom {
                out.push_str(&format!("{sgr}{text}{SGR_RESET}"));
                continue;
            }
        }
        out.push_str(&text);
    }
    Ok(out)
}

pub fn wrap_spans(
    spans: &[Span],
    columns: Option<usize>,
    hang: usize,
) -> Result<Vec<Vec<Span>>, String> {
    let whole = terminal_text(
        &spans
            .iter()
            .map(|span| span.text.as_str())
            .collect::<String>(),
        false,
    );
    let mut clean: Vec<_> = spans
        .iter()
        .map(|span| Span {
            text: terminal_text(&span.text, false),
            ..span.clone()
        })
        .collect();
    if clean
        .iter()
        .map(|span| span.text.as_str())
        .collect::<String>()
        != whole
    {
        clean = vec![Span::plain(whole)];
    }
    if columns.is_none() {
        return Ok(vec![clean]);
    }
    for span in &mut clean {
        span.text = span.text.replace('\t', " ");
    }
    let text = clean
        .iter()
        .map(|span| span.text.as_str())
        .collect::<String>();
    let mut cursor = 0;
    wrap(
        &text,
        columns,
        WrapOptions {
            hang,
            ..WrapOptions::default()
        },
    )?
    .into_iter()
    .map(|line| {
        let content = line.trim_start_matches(js_whitespace);
        if content.is_empty() {
            return Ok(vec![Span::plain(line)]);
        }
        let start = cursor
            + text[cursor..]
                .find(content)
                .ok_or("wrapped span text could not be mapped to its source")?;
        let end = start + content.len();
        cursor = end;
        let mut result = Vec::new();
        let indent = &line[..line.len() - content.len()];
        if !indent.is_empty() {
            result.push(Span::plain(indent));
        }
        let mut offset = 0;
        for span in &clean {
            let next = offset + span.text.len();
            if next > start && offset < end {
                result.push(Span {
                    text: span.text
                        [start.saturating_sub(offset)..(end - offset).min(span.text.len())]
                        .to_owned(),
                    ..span.clone()
                });
            }
            offset = next;
            if offset >= end {
                break;
            }
        }
        Ok(result)
    })
    .collect()
}

pub fn line_spans(text: &str, columns: Option<usize>) -> Result<Vec<Vec<Span>>, String> {
    Ok(wrap(
        text,
        columns,
        WrapOptions {
            hang: 0,
            ..WrapOptions::default()
        },
    )?
    .into_iter()
    .map(|line| vec![Span::plain(line)])
    .collect())
}

fn command_words(command: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let mut start = None;
    let mut quote = None;
    let mut escaped = false;
    for (index, ch) in command.char_indices() {
        if escaped {
            escaped = false;
        } else if ch == '\\' && quote != Some('\'') {
            escaped = true;
        } else if let Some(active) = quote {
            if ch == active {
                quote = None;
            }
        } else if matches!(ch, '\'' | '"') || ch == char::from(96) {
            quote = Some(ch);
        } else if ch == '#' && start.is_none() {
            words.push(&command[index..]);
            return words;
        } else if matches!(ch, ' ' | '\t') {
            if let Some(start) = start.take() {
                words.push(&command[start..index]);
            }
            continue;
        }
        start.get_or_insert(index);
    }
    if let Some(start) = start {
        words.push(&command[start..]);
    }
    words
}

pub(crate) fn next_step_spans(
    text: &str,
    marker: &str,
    indent: usize,
    columns: Option<usize>,
) -> Vec<Vec<Span>> {
    let prefix = " ".repeat(indent);
    let plain = || {
        vec![vec![
            Span::plain(&prefix),
            Span::role(format!("{marker}{text}"), Role::Accent),
        ]]
    };
    let Some(columns) = columns else {
        return plain();
    };
    if text.contains('\n') || cell_width(&format!("{prefix}{marker}{text}")) <= columns {
        return plain();
    }
    let words = command_words(text);
    if words.is_empty() {
        return plain();
    }
    let room = columns.saturating_sub(indent + cell_width(marker)).max(1);
    let mut parts = Vec::new();
    let mut line = String::new();
    for word in words {
        let candidate = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if !line.is_empty() && cell_width(&candidate).saturating_add(2) > room {
            parts.push(format!("{line} \\"));
            line = word.to_owned();
        } else {
            line = candidate;
        }
    }
    parts.push(line);
    parts
        .into_iter()
        .enumerate()
        .map(|(i, part)| {
            if i == 0 {
                vec![
                    Span::plain(&prefix),
                    Span::role(format!("{marker}{part}"), Role::Accent),
                ]
            } else {
                vec![
                    Span::plain(" ".repeat(indent + cell_width(marker))),
                    Span::role(part, Role::Accent),
                ]
            }
        })
        .collect()
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct ErrorOptions {
    pub next: Option<String>,
    pub tty: bool,
    pub ascii: bool,
}

pub fn error_spans(
    tool: &str,
    what: &str,
    why: &str,
    options: &ErrorOptions,
    columns: Option<usize>,
) -> Result<Vec<Vec<Span>>, String> {
    let mut message = format!(
        "{}: {}",
        terminal_text(tool, false),
        terminal_text(what, false)
    );
    if !why.is_empty() {
        message.push_str(&format!(": {}", terminal_text(why, false)));
    }
    let mut first = Vec::new();
    if options.tty {
        let name = MarkerName::Fail;
        first.push(Span::role(
            format!("{} ", marker(name, options.ascii)),
            tokens().markers[&name].role,
        ));
    }
    first.push(Span::plain(message));
    let mut lines = wrap_spans(&first, columns, 0)?;
    if let Some(next) = options.next.as_deref().filter(|text| !text.is_empty()) {
        let marker = format!("{} ", marker(MarkerName::Next, options.ascii));
        lines.extend(next_step_spans(
            &terminal_text(next, false),
            &marker,
            2,
            columns,
        ));
    }
    Ok(lines)
}

pub fn error_line(
    tool: &str,
    what: &str,
    why: &str,
    options: &ErrorOptions,
    columns: Option<usize>,
) -> Result<Vec<String>, String> {
    let styles = Styles::new();
    error_spans(tool, what, why, options, columns)?
        .iter()
        .map(|line| paint(line, false, &styles))
        .collect()
}
