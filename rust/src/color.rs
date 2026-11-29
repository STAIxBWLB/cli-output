use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct ColorEnv {
    #[serde(rename = "isTTY")]
    pub is_tty: bool,
    #[serde(rename = "TERM")]
    pub term: Option<String>,
    #[serde(rename = "NO_COLOR")]
    pub no_color: Option<String>,
    #[serde(rename = "FORCE_COLOR")]
    pub force_color: Option<String>,
    #[serde(rename = "CLICOLOR")]
    pub clicolor: Option<String>,
    #[serde(rename = "CLICOLOR_FORCE")]
    pub clicolor_force: Option<String>,
}

pub fn stream_env(is_tty: bool, env: impl Fn(&str) -> Option<String>) -> ColorEnv {
    ColorEnv {
        is_tty,
        term: env("TERM"),
        no_color: env("NO_COLOR"),
        force_color: env("FORCE_COLOR"),
        clicolor: env("CLICOLOR"),
        clicolor_force: env("CLICOLOR_FORCE"),
    }
}

pub fn resolve_color(flag: Option<&str>, env: &ColorEnv, tool: &str) -> Result<bool, String> {
    match flag {
        Some("always") => return Ok(true),
        Some("never") => return Ok(false),
        None | Some("auto") => (),
        Some(_) => {
            return Err(format!(
                "usage: {tool} <command> [--color=auto|always|never]"
            ))
        }
    }
    if env
        .no_color
        .as_deref()
        .is_some_and(|value| !value.is_empty())
    {
        return Ok(false);
    }
    if [&env.force_color, &env.clicolor_force]
        .into_iter()
        .any(|value| {
            value
                .as_deref()
                .is_some_and(|value| !value.is_empty() && value != "0")
        })
    {
        return Ok(true);
    }
    if env.force_color.as_deref() == Some("0") || env.clicolor.as_deref() == Some("0") {
        return Ok(false);
    }
    Ok(env.is_tty && env.term.as_deref() != Some("dumb"))
}

pub fn stream_width(
    is_tty: bool,
    columns: Option<usize>,
    env: impl Fn(&str) -> Option<String>,
) -> Option<usize> {
    if is_tty && columns.is_some_and(|width| width > 0) {
        return columns;
    }
    let value = env("COLUMNS")?;
    if !value.starts_with(|c: char| matches!(c, '1'..='9'))
        || !value.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    value
        .parse::<usize>()
        .ok()
        .filter(|&width| width as u64 <= 9_007_199_254_740_991)
}

pub fn ascii_markers(env: impl Fn(&str) -> Option<String>, flag: bool) -> bool {
    flag || !["LC_ALL", "LC_CTYPE", "LANG"]
        .into_iter()
        .filter_map(env)
        .find(|value| !value.is_empty())
        .is_some_and(|value| {
            let locale = value.to_ascii_lowercase();
            locale.contains("utf8") || locale.contains("utf-8")
        })
}
