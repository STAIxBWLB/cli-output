use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};
use staix_cli_output::*;
use std::{fs, path::Path};

fn decode<T: DeserializeOwned>(value: &Value) -> Result<T, String> {
    serde_json::from_value(value.clone()).map_err(|err| err.to_string())
}

fn check(actual: impl Serialize, expected: &Value) -> Result<(), String> {
    let actual = serde_json::to_value(actual).map_err(|err| err.to_string())?;
    if actual == *expected {
        Ok(())
    } else {
        Err(format!("expected {expected}\n  actual {actual}"))
    }
}

fn js_string(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Array(values) => values.iter().map(js_string).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".into(),
        Value::Number(number) => number.as_f64().map_or_else(
            || number.to_string(),
            |n| {
                if n == 0.0 {
                    "0".into()
                } else if !(1e-6..1e21).contains(&n.abs()) {
                    let rendered = format!("{n:e}");
                    let (digits, exponent) = rendered.split_once('e').expect("scientific notation");
                    let sign = if exponent.starts_with('-') { "" } else { "+" };
                    format!("{digits}e{sign}{exponent}")
                } else {
                    n.to_string()
                }
            },
        ),
        _ => value.to_string(),
    }
}

fn str_at<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

fn defaulted<T: DeserializeOwned + Default>(value: &Value) -> Result<T, String> {
    if value.is_null() {
        Ok(T::default())
    } else {
        decode(value)
    }
}

fn painted(lines: &[Vec<Span>], color: bool, styles: &Styles) -> Result<Vec<String>, String> {
    lines
        .iter()
        .map(|line| paint(line, color, styles))
        .collect()
}

fn check_case(kind: &str, case: &Value) -> Result<(), String> {
    let columns = decode(&case["columns"])?;
    let input = &case["input"];
    let expected = &case["expected"];
    let styles = Styles::new();
    match kind {
        "color" => {
            let result = resolve_color(case["flag"].as_str(), &decode(&case["env"])?, "tool");
            if let Some(expected) = case["expectedError"].as_str() {
                if result.as_ref().err().map(String::as_str) == Some(expected) {
                    Ok(())
                } else {
                    Err(format!("expected {expected}, got {result:?}"))
                }
            } else {
                check(result?, expected)
            }
        }
        "markers" => {
            let name = decode(&case["name"])?;
            check(marker_cell(name, false), &case["utf8"])?;
            check(marker_cell(name, true), &case["ascii"])
        }
        "error-line" => {
            let (tool, what, why) = (
                str_at(case, "tool"),
                str_at(case, "what"),
                str_at(case, "why"),
            );
            let options = decode(&case["options"])?;
            check(error_line(tool, what, why, &options, columns)?, expected)?;
            let lines = error_spans(tool, what, why, &options, columns)?;
            check(&lines, &case["spans"])?;
            check(painted(&lines, true, &styles)?, &case["colored"])
        }
        "text" => check(
            terminal_text(&js_string(input), case["options"]["singleLine"] == true),
            expected,
        ),
        "wrap" => check(
            wrap(
                &js_string(input),
                columns,
                WrapOptions {
                    hang: decode(&case["hang"]).unwrap_or(4),
                    split: defaulted(&case["split"])?,
                    ..WrapOptions::default()
                },
            )?,
            expected,
        ),
        "span-wrap" => {
            let spans: Vec<Span> = decode(input)?;
            let lines = wrap_spans(&spans, columns, decode(&case["hang"]).unwrap_or(4))?;
            check(&lines, expected)?;
            check(
                painted(&lines, true, &defaulted(&case["styles"])?)?,
                &case["colored"],
            )
        }
        "width" => check(cell_width(str_at(case, "text")), &case["cells"]),
        "report" => check_report(case),
        _ => Err(format!("unknown fixture group {kind}")),
    }
}

// Mirrors the fixture driver's line-start check, including ECMAScript whitespace.
fn quote_headers(text: &str) -> String {
    let mut result = String::new();
    let mut at_line_start = true;
    for (i, ch) in text.char_indices() {
        if at_line_start {
            let rest = text[i..].trim_start_matches(js_whitespace);
            let tag = rest
                .get(..10)
                .is_some_and(|s| s.eq_ignore_ascii_case("[agent-hub"))
                && rest[10..]
                    .chars()
                    .next()
                    .is_none_or(|ch| !ch.is_ascii_alphanumeric() && ch != '_');
            if tag
                || rest
                    .get(..9)
                    .is_some_and(|s| s.eq_ignore_ascii_case("--- from "))
            {
                result.push_str("> ");
            }
        }
        result.push(ch);
        at_line_start = matches!(ch as u32, 0x0a | 0x0d | 0x2028 | 0x2029);
    }
    result
}

fn check_report(case: &Value) -> Result<(), String> {
    let input = &case["input"];
    let mut options: ReportOptions = defaulted(&input["reportOptions"])?;
    options.styles = defaulted(&input["styles"])?;
    options.sanitize = match input["sanitizer"].as_str() {
        Some("quote-headers") => Some(Box::new(quote_headers)),
        Some("drop-cr") => Some(Box::new(|text| text.replace('\r', ""))),
        None => None,
        Some(name) => return Err(format!("unknown sanitizer {name}")),
    };
    let columns = decode(&input["columns"])?;
    let mut report = Report::new(columns, input["ascii"] == true, options);
    for op in input["operations"]
        .as_array()
        .ok_or("missing report operations")?
    {
        let text = str_at(op, "text");
        match str_at(op, "op") {
            "note" => {
                report.note(text, decode(&op["role"])?);
            }
            "line" => {
                report.line(text)?;
                if !op["lines"].is_null() {
                    check(
                        painted(&line_spans(text, columns)?, false, &Styles::new())?,
                        &op["lines"],
                    )?;
                }
            }
            "append" => {
                report.append(&decode::<Vec<Vec<Span>>>(&op["lines"])?);
            }
            "header" => {
                report.header(
                    str_at(op, "tool"),
                    str_at(op, "name"),
                    op["context"].as_str(),
                );
            }
            "section" => {
                report.section(str_at(op, "name"), op["count"].as_str());
            }
            "kv" => {
                let rows = decode::<Vec<(String, Value)>>(&op["rows"])?;
                let rows: Vec<_> = rows
                    .into_iter()
                    .map(|(key, value)| (key, js_string(&value)))
                    .collect();
                report.kv(
                    &rows,
                    decode(&op["indent"]).unwrap_or(2),
                    &defaulted(&op["options"])?,
                );
            }
            "bullet" => {
                report.bullet(decode(&op["marker"])?, text, op["nested"] == true);
            }
            "next" => {
                report.next(str_at(op, "command"));
            }
            "table" => {
                let head: Vec<String> = decode(&op["head"])?;
                let rows: Vec<Vec<TableCell>> = decode(&op["rows"])?;
                report.table(
                    &head,
                    &rows,
                    decode(&op["flexible"])?,
                    &defaulted(&op["options"])?,
                )?;
            }
            "summary" => {
                report.summary(&decode(&op["counts"])?);
            }
            name => return Err(format!("unknown report operation {name}")),
        }
    }
    check(report.render(false)?, &case["plain"])?;
    check(report.render(true)?, &case["colored"])
}

#[test]
fn shared_fixtures() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/v1");
    let mut groups = fs::read_dir(&root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect::<Vec<_>>();
    groups.sort();
    let mut cases = Vec::new();
    for path in groups {
        let kind = path.file_stem().unwrap().to_str().unwrap().to_owned();
        let entries: Vec<Value> = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
        cases.extend(entries.into_iter().map(|entry| (kind.clone(), entry)));
    }
    let mut reports = fs::read_dir(root.join("report"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect::<Vec<_>>();
    reports.sort();
    for path in reports {
        let report = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
        cases.push(("report".to_owned(), report));
    }
    println!("fixture cases: {}", cases.len());
    let mut failures = Vec::new();
    for (kind, case) in cases {
        let outcome = std::panic::catch_unwind(|| check_case(&kind, &case));
        if let Err(error) = outcome.unwrap_or_else(|_| Err("panicked".into())) {
            failures.push(format!("{kind} {}: {error}", case["id"]));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn stream_and_layout_errors() {
    let env = |key: &str| match key {
        "COLUMNS" => Some("90".into()),
        "LANG" => Some("ko_KR.UTF-8".into()),
        _ => None,
    };
    assert!(resolve_color(None, &stream_env(true, env), "tool").unwrap());
    assert!(!resolve_color(None, &stream_env(false, env), "tool").unwrap());
    assert_eq!(stream_width(false, Some(40), env), Some(90));
    assert_eq!(stream_width(true, Some(40), env), Some(40));
    assert!(!ascii_markers(env, false));
    assert!(ascii_markers(env, true));
    assert!(wrap("abc", Some(0), WrapOptions::default()).is_err());
    let mut report = Report::default();
    assert!(report
        .table(
            &["one"],
            &[vec!["value".into()]],
            None,
            &TableOptions {
                widths: Some(vec![0]),
                ..TableOptions::default()
            }
        )
        .is_err());
    assert_eq!(
        json!([EXIT.ok, EXIT.fail, EXIT.usage, EXIT.tempfail]),
        json!([0, 1, 2, 75])
    );
}
