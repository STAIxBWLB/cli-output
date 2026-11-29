use staix_cli_output::{
    ascii_markers, resolve_color, stream_env, stream_width, Counts, MarkerName, Report,
    ReportOptions,
};
use std::{env, io::IsTerminal};

fn main() -> Result<(), String> {
    let tty = std::io::stdout().is_terminal();
    let env = |key: &str| env::var(key).ok();
    let color = resolve_color(None, &stream_env(tty, env), "consumer")?;
    let columns = stream_width(tty, None, env);
    let mut report = Report::new(columns, ascii_markers(env, false), ReportOptions::default());
    report
        .header("consumer", "Check", None)
        .section("Status", None)
        .bullet(MarkerName::Ok, "crate loaded", false)
        .summary(&Counts {
            ok: 1,
            ..Counts::default()
        });
    for line in report.render(color)? {
        println!("{line}");
    }
    Ok(())
}
