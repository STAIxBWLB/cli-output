use crate::{
    cell_width, marker_cell, paint,
    spans::next_step_spans,
    terminal_text,
    text::{js_whitespace, segments},
    tokens,
    tokens::marker,
    wrap, MarkerName, Role, Span, Split, Styles, WrapOptions, MARKER_COLUMN,
};
use serde::Deserialize;

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ReportOptions<'a> {
    #[serde(skip)]
    pub sanitize: Option<&'a dyn Fn(&str) -> String>,
    pub styles: Styles,
    pub wrap_next: Option<bool>,
    pub sanitize_first: bool,
    pub sanitize_chunks: bool,
    pub keep_tokens_whole: bool,
    pub split: Split,
}

#[derive(Clone, Deserialize)]
#[serde(untagged)]
pub enum TableCell {
    Text(String),
    Span(Span),
}
impl From<&str> for TableCell {
    fn from(value: &str) -> Self {
        Self::Text(value.into())
    }
}
impl From<String> for TableCell {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}
impl From<Span> for TableCell {
    fn from(value: Span) -> Self {
        Self::Span(value)
    }
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum HeaderCase {
    Upper,
    Preserve,
}
#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum EmptyCell {
    Dash,
    Blank,
}
#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SeparatorStyle {
    Plain,
    Preceding,
}
#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Prewrapped {
    Body,
    All,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(untagged)]
pub enum ColumnCap {
    Cells(usize),
    Relative(RelativeCap),
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RelativeCap {
    Third,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TableOptions {
    pub indent: Option<usize>,
    pub drop_empty_columns: Option<bool>,
    pub header_case: Option<HeaderCase>,
    pub empty_cell: Option<EmptyCell>,
    pub widths: Option<Vec<usize>>,
    pub column_caps: Option<Vec<Option<ColumnCap>>>,
    pub clip: bool,
    pub heading_style: Option<String>,
    pub separator_style: Option<SeparatorStyle>,
    pub raw_last_cell: bool,
    pub prewrapped: Option<Prewrapped>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct KvOptions {
    pub colon: Option<bool>,
    pub omit_empty: bool,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Counts {
    pub failed: i64,
    pub warnings: i64,
    pub unknown: i64,
    pub ok: i64,
}

#[derive(Default)]
pub struct Report<'a> {
    pub columns: Option<i32>,
    pub ascii: bool,
    pub options: ReportOptions<'a>,
    out: Vec<Vec<Span>>,
}

impl<'a> Report<'a> {
    pub fn new(columns: Option<i32>, ascii: bool, options: ReportOptions<'a>) -> Self {
        Self {
            columns,
            ascii,
            options,
            out: Vec::new(),
        }
    }

    fn clean(&self, raw: &str) -> String {
        match self.options.sanitize {
            Some(sanitize) if self.options.sanitize_first => terminal_text(&sanitize(raw), false),
            Some(sanitize) => terminal_text(&sanitize(&terminal_text(raw, false)), false),
            None => terminal_text(raw, false),
        }
    }

    fn clean_line(&self, mut line: Vec<Span>) -> Vec<Span> {
        if self.options.sanitize.is_none() {
            return line;
        }
        if !self.options.sanitize_first {
            for span in &mut line {
                span.text = terminal_text(&span.text, false);
            }
        }
        let text = line
            .iter()
            .map(|span| span.text.as_str())
            .collect::<String>();
        let result = self.clean(&text);
        if result != text {
            return vec![Span::plain(result)];
        }
        for span in &mut line {
            span.text = terminal_text(&span.text, false);
        }
        line
    }

    fn wrap_text(
        &self,
        text: &str,
        columns: Option<i32>,
        keep_tokens_whole: bool,
    ) -> Result<Vec<String>, String> {
        let chunk = |value: &str| {
            let mut result = self.clean(&format!("{value} "));
            result.pop();
            result
        };
        wrap(
            text,
            columns,
            WrapOptions {
                hang: 0,
                sanitize_chunk: (self.options.sanitize_chunks && self.options.sanitize.is_some())
                    .then_some(&chunk),
                keep_tokens_whole,
                split: self.options.split,
            },
        )
    }

    fn fit(&self, text: &str, reserved: usize) -> Vec<String> {
        let text = self.clean(text);
        match self.columns {
            None => text
                .split('\n')
                .map(|line| line.replace('\t', " "))
                .collect(),
            Some(columns) => self
                .wrap_text(
                    &text,
                    Some(
                        columns
                            .saturating_sub(reserved.min(i32::MAX as usize) as i32)
                            .max(10),
                    ),
                    self.options.keep_tokens_whole,
                )
                .expect("fit has a positive width"),
        }
    }

    fn push(&mut self, line: Vec<Span>) {
        self.out.push(self.clean_line(line));
    }

    pub fn header(&mut self, tool: &str, name: &str, context: Option<&str>) -> &mut Self {
        let mut line = vec![Span::role(format!(" {tool} {name}"), Role::Header)];
        if let Some(context) = context.filter(|s| !s.is_empty()) {
            line.push(Span::role(format!("  {context}"), Role::Hint));
        }
        self.push(line);
        self
    }

    pub fn section(&mut self, name: &str, count: Option<&str>) -> &mut Self {
        if self.out.last().is_some_and(|line| !line.is_empty()) {
            self.push(Vec::new());
        }
        let section = &tokens().section_marker;
        let marker = if self.ascii {
            &section.ascii
        } else {
            &section.glyph
        };
        let mut line = vec![Span::role(format!("{marker} {name}"), Role::Section)];
        if let Some(count) = count.filter(|s| !s.is_empty()) {
            line.push(Span::role(format!(" ({count})"), Role::Hint));
        }
        self.push(line);
        self
    }

    pub fn kv<K: AsRef<str>, V: AsRef<str>>(
        &mut self,
        rows: &[(K, V)],
        indent: usize,
        options: &KvOptions,
    ) -> &mut Self {
        let suffix = if options.colon == Some(false) {
            ""
        } else {
            ":"
        };
        let entries: Vec<_> = rows
            .iter()
            .filter_map(|(key, raw)| {
                let text = self.clean(raw.as_ref());
                let text = text.trim_matches(js_whitespace).to_owned();
                if options.omit_empty && text.is_empty() {
                    return None;
                }
                let label = format!("{}{suffix}", self.clean(key.as_ref()));
                let width = cell_width(&label);
                Some((label, text, width))
            })
            .collect();
        let pad = entries
            .iter()
            .map(|entry| entry.2)
            .filter(|width| *width <= 28)
            .max()
            .unwrap_or(0);
        let lead = " ".repeat(indent);
        for (label, text, width) in entries {
            let value = |line| {
                if text.is_empty() {
                    Span::role("(unset)", Role::Hint)
                } else {
                    Span::role(line, Role::Value)
                }
            };
            if width > 28 {
                self.push(vec![Span::role(format!("{lead}{label}"), Role::Key)]);
                for line in self.fit(&text, indent + 2) {
                    self.push(vec![Span::plain(format!("{lead}  ")), value(line)]);
                }
                continue;
            }
            let reserved = indent + pad + 2;
            let mut lines = self.fit(&text, reserved).into_iter();
            let first = lines.next().unwrap_or_default();
            self.push(vec![
                Span::plain(&lead),
                Span::role(label, Role::Key),
                Span::plain(" ".repeat(pad - width + 2)),
                value(first),
            ]);
            for line in lines {
                self.push(vec![Span::plain(" ".repeat(reserved)), value(line)]);
            }
        }
        self
    }

    pub fn bullet(&mut self, name: MarkerName, text: &str, nested: bool) -> &mut Self {
        let indent = if nested { "    " } else { "  " };
        let lead = indent.len() + MARKER_COLUMN + 1;
        let mut lines = self.fit(text, lead).into_iter();
        self.push(vec![
            Span::plain(indent),
            Span::role(marker_cell(name, self.ascii), tokens().markers[&name].role),
            Span::plain(" "),
            Span::plain(lines.next().unwrap_or_default()),
        ]);
        for line in lines {
            self.push(vec![Span::plain(format!("{}{line}", " ".repeat(lead)))]);
        }
        self
    }

    pub fn append(&mut self, lines: &[Vec<Span>]) -> &mut Self {
        for line in lines {
            self.push(line.clone());
        }
        self
    }

    pub fn line(&mut self, text: &str) -> Result<&mut Self, String> {
        for line in self.wrap_text(
            &self.clean(text),
            self.columns,
            self.options.keep_tokens_whole,
        )? {
            self.push(vec![Span::plain(line)]);
        }
        Ok(self)
    }

    pub fn note(&mut self, text: &str, role: Option<Role>) -> &mut Self {
        for line in self.fit(text, 2) {
            self.push(vec![
                Span::plain("  "),
                Span::role(line, role.unwrap_or(Role::Hint)),
            ]);
        }
        self
    }

    pub fn next(&mut self, command: &str) -> &mut Self {
        let text = self.clean(command);
        let marker = format!("{} ", marker_cell(MarkerName::Next, self.ascii));
        let columns = self
            .columns
            .filter(|_| self.options.wrap_next != Some(false));
        for line in next_step_spans(&text, &marker, 4, columns) {
            self.push(line);
        }
        self
    }

    pub fn summary(&mut self, counts: &Counts) -> &mut Self {
        let mut parts = Vec::new();
        let warnings = if counts.warnings == 1 {
            "warning"
        } else {
            "warnings"
        };
        for (count, name, word) in [
            (counts.failed, MarkerName::Fail, "failed"),
            (counts.warnings, MarkerName::Warn, warnings),
            (counts.unknown, MarkerName::Unknown, "unknown"),
            (counts.ok, MarkerName::Ok, "ok"),
        ] {
            if count == 0 {
                continue;
            }
            if !parts.is_empty() {
                parts.push(Span::plain("  "));
            }
            parts.push(Span::role(
                format!("{} {count} {word}", marker(name, self.ascii)),
                tokens().markers[&name].role,
            ));
        }
        if !parts.is_empty() {
            if !self.out.is_empty() {
                self.push(Vec::new());
            }
            self.push(parts);
        }
        self
    }

    pub fn lines(&self) -> &[Vec<Span>] {
        &self.out
    }

    pub fn render(&self, color: bool) -> Result<Vec<String>, String> {
        self.out
            .iter()
            .map(|line| paint(&self.clean_line(line.clone()), color, &self.options.styles))
            .collect()
    }

    pub fn table(
        &mut self,
        head: &[impl AsRef<str>],
        rows: &[Vec<TableCell>],
        flexible: Option<usize>,
        options: &TableOptions,
    ) -> Result<&mut Self, String> {
        if head.is_empty() {
            return Ok(self);
        }
        let flexible = flexible.unwrap_or(head.len() - 1);
        if flexible >= head.len() {
            return Err(format!(
                "flexible column {flexible} must be between 0 and {}",
                head.len() - 1
            ));
        }
        let geometry = TableGeometry::new(self, head, rows, flexible, options)?;
        for line in geometry.lines(self, options)? {
            self.push(line);
        }
        Ok(self)
    }
}

struct TableGeometry {
    headings: Vec<String>,
    cells: Vec<Vec<Span>>,
    columns: Vec<usize>,
    widths: Vec<usize>,
    flexible: usize,
    raw_last: bool,
    indent: usize,
}

impl TableGeometry {
    fn new(
        report: &Report<'_>,
        head: &[impl AsRef<str>],
        rows: &[Vec<TableCell>],
        flexible: usize,
        options: &TableOptions,
    ) -> Result<Self, String> {
        let prewrapped = options.prewrapped.is_some();
        if options.widths.as_ref().is_some_and(|widths| {
            widths.len() != head.len()
                || widths
                    .iter()
                    .enumerate()
                    .any(|(i, &width)| width == 0 && !(prewrapped && i == flexible))
        }) {
            return Err(if prewrapped {
                "table widths must contain one positive integer per column, or zero for the flexible column"
            } else {
                "table widths must contain one positive integer per column"
            }.into());
        }
        if options.column_caps.as_ref().is_some_and(|caps| {
            caps.len() != head.len()
                || caps
                    .iter()
                    .any(|cap| matches!(cap, Some(ColumnCap::Cells(0))))
        }) {
            return Err(
                "table columnCaps must contain one positive integer, third, or null per column"
                    .into(),
            );
        }
        let indent = options.indent.unwrap_or(2);
        let raw_last = options.raw_last_cell && flexible == head.len() - 1;
        let headings: Vec<_> = head
            .iter()
            .map(|value| {
                let text = report.clean(value.as_ref());
                if options.header_case == Some(HeaderCase::Preserve) {
                    text
                } else {
                    text.to_uppercase()
                }
            })
            .collect();
        let cells: Vec<Vec<Span>> = rows
            .iter()
            .map(|row| {
                (0..head.len())
                    .map(|i| {
                        let mut span = match row.get(i) {
                            Some(TableCell::Span(value)) => value.clone(),
                            Some(TableCell::Text(value)) => Span::plain(value),
                            None => Span::default(),
                        };
                        span.text = report.clean(&span.text);
                        if !(raw_last && i == flexible) {
                            span.text = flatten(report, &span.text, prewrapped);
                            if span.text.is_empty() && options.empty_cell != Some(EmptyCell::Blank)
                            {
                                span.text.push('-');
                            }
                            if span.text == "-"
                                && span.role.is_none()
                                && span.style.is_none()
                                && !prewrapped
                            {
                                span.role = Some(Role::Hint);
                            }
                        }
                        span
                    })
                    .collect()
            })
            .collect();
        let columns: Vec<_> = (0..head.len())
            .filter(|&i| {
                options.drop_empty_columns == Some(false)
                    || cells
                        .iter()
                        .any(|row| !matches!(row[i].text.as_str(), "" | "-"))
            })
            .collect();
        let mut widths: Vec<_> = columns
            .iter()
            .map(|&i| {
                if let Some(widths) = &options.widths {
                    return widths[i];
                }
                let natural = cells
                    .iter()
                    .map(|row| cell_width(&row[i].text))
                    .chain(std::iter::once(cell_width(&headings[i])))
                    .max()
                    .unwrap_or(0);
                let limit = match options.column_caps.as_ref().and_then(|caps| caps[i]) {
                    Some(ColumnCap::Cells(cells)) => cells,
                    Some(ColumnCap::Relative(RelativeCap::Third)) => {
                        (report.columns.unwrap_or(96) / 3).max(24) as usize
                    }
                    None if i == flexible => natural,
                    None => 32,
                };
                natural.min(limit)
            })
            .collect();
        if let Some(width) = report
            .columns
            .filter(|_| options.widths.is_none() && !columns.is_empty())
        {
            let available = (width.max(0) as usize)
                .saturating_sub(indent.saturating_add(2 * (columns.len() - 1)))
                .max(columns.len());
            let flex_at = columns.iter().position(|&i| i == flexible);
            let minimum = if flex_at.is_some() {
                (available - (columns.len() - 1)).clamp(1, 10)
            } else {
                1
            };
            if let Some(i) = flex_at {
                let other = widths.iter().sum::<usize>() - widths[i];
                widths[i] = widths[i].min(available.saturating_sub(other)).max(minimum);
            }
            let mut total = widths.iter().sum::<usize>();
            while total > available {
                let candidate = widths
                    .iter()
                    .enumerate()
                    .filter(|&(i, &w)| w > if Some(i) == flex_at { minimum } else { 1 })
                    .max_by_key(|&(i, &w)| (w, std::cmp::Reverse(i)));
                let Some((i, _)) = candidate else { break };
                widths[i] -= 1;
                total -= 1;
            }
        }
        Ok(Self {
            headings,
            cells,
            columns,
            widths,
            flexible,
            raw_last,
            indent,
        })
    }

    fn lines(&self, report: &Report<'_>, options: &TableOptions) -> Result<Vec<Vec<Span>>, String> {
        let Some(last) = self.columns.len().checked_sub(1) else {
            return Ok(Vec::new());
        };
        let preceding = options.separator_style == Some(SeparatorStyle::Preceding);
        let prewrapped = options.prewrapped.is_some();
        let format_cell = |value: &str, n: usize| {
            let unpadded =
                n == last && (!prewrapped || (self.raw_last && self.columns[n] == self.flexible));
            let padding = if unpadded {
                0
            } else {
                self.widths[n].saturating_sub(cell_width(value))
            };
            let text = format!(
                "{value}{}",
                " ".repeat(padding + usize::from(preceding && n < last) * 2)
            );
            if preceding {
                report.clean(&text)
            } else {
                text
            }
        };
        let assemble = |cells: &[Vec<String>], source: Option<&[Span]>| {
            let height = cells.iter().map(Vec::len).max().unwrap_or(0);
            (0..height)
                .map(|line| {
                    let mut spans = vec![Span::plain(" ".repeat(self.indent))];
                    for (n, &i) in self.columns.iter().enumerate() {
                        let value = cells[n].get(line).map_or("", String::as_str);
                        let mut text = value.to_owned();
                        if source.is_none() && prewrapped && !(self.raw_last && i == self.flexible)
                        {
                            text = clip(
                                report,
                                &flatten(report, value, prewrapped),
                                self.widths[n],
                                Split::Codepoint,
                            );
                        }
                        let text = format_cell(&text, n);
                        let span = match source {
                            None => {
                                match options.heading_style.as_ref().filter(|s| !s.is_empty()) {
                                    Some(style) => Span::styled(text, style),
                                    None => Span::role(text, Role::Key),
                                }
                            }
                            Some(row)
                                if !value.is_empty() || (preceding && line < cells[n].len()) =>
                            {
                                Span {
                                    text,
                                    ..row[i].clone()
                                }
                            }
                            Some(_) => Span::plain(text),
                        };
                        spans.push(span);
                        if !preceding && n < last {
                            spans.push(Span::plain("  "));
                        }
                    }
                    spans
                })
                .collect::<Vec<_>>()
        };
        let headings = self
            .columns
            .iter()
            .enumerate()
            .map(|(n, &i)| {
                if options.prewrapped == Some(Prewrapped::All) {
                    return Ok(vec![self.headings[i].clone()]);
                }
                let width = if prewrapped {
                    self.widths[n].max(1)
                } else {
                    self.widths[n]
                };
                report.wrap_text(&self.headings[i], Some(table_width(width)?), false)
            })
            .collect::<Result<Vec<_>, String>>()?;
        let mut lines = assemble(&headings, None);
        for row in &self.cells {
            let cells = self
                .columns
                .iter()
                .enumerate()
                .map(|(n, &i)| {
                    let value = &row[i].text;
                    let width = self.widths[n];
                    if self.raw_last && i == self.flexible {
                        return Ok(vec![value.clone()]);
                    }
                    if prewrapped {
                        return Ok(vec![clip(report, value, width, Split::Codepoint)]);
                    }
                    let width = width.max(1);
                    if i != self.flexible && cell_width(value) > width {
                        if options.clip {
                            return Ok(vec![clip(report, value, width, Split::Grapheme)]);
                        }
                        if value.contains('/') && width > 3 {
                            return Ok(vec![clip_path(value, width)]);
                        }
                    }
                    report.wrap_text(
                        value,
                        Some(table_width(width)?),
                        i == self.flexible && report.options.keep_tokens_whole,
                    )
                })
                .collect::<Result<Vec<_>, String>>()?;
            lines.extend(assemble(&cells, Some(row)));
        }
        Ok(lines)
    }
}

fn table_width(width: usize) -> Result<i32, String> {
    i32::try_from(width).map_err(|_| "table width exceeds supported range".into())
}

fn flatten(report: &Report<'_>, text: &str, prewrapped: bool) -> String {
    let flat = text.replace(['\n', '\t'], " ");
    if prewrapped && text.contains('\t') {
        report.clean(&flat)
    } else {
        flat
    }
}

fn clip(report: &Report<'_>, value: &str, width: usize, split: Split) -> String {
    if cell_width(value) <= width {
        return value.to_owned();
    }
    let marker = ".".repeat(width.min(3));
    let mut prefix = String::new();
    for part in segments(value, split) {
        let candidate = format!("{prefix}{part}");
        let fits = match split {
            Split::Codepoint => cell_width(&report.clean(&candidate)) <= width - marker.len(),
            Split::Grapheme => cell_width(&report.clean(&format!("{candidate}{marker}"))) <= width,
        };
        if !fits {
            break;
        }
        prefix = candidate;
    }
    match split {
        Split::Codepoint => format!("{}{marker}", report.clean(&prefix)),
        Split::Grapheme => report.clean(&format!("{prefix}{marker}")),
    }
}

fn clip_path(value: &str, width: usize) -> String {
    let mut chars = value.chars();
    let mut left = String::new();
    while cell_width(&left) < (width - 3) / 2 {
        if let Some(ch) = chars.next() {
            left.push(ch);
        } else {
            break;
        }
    }
    let mut right = String::new();
    for ch in chars.rev() {
        if cell_width(&format!("{left}...{ch}{right}")) > width {
            break;
        }
        right.insert(0, ch);
    }
    format!("{left}...{right}")
}
