use staix_cli_output::{Counts, MarkerName, Report};

fn main() -> Result<(), String> {
    let mut report = Report::default();
    report
        .header("consumer", "Check", None)
        .section("Status", None)
        .bullet(MarkerName::Ok, "crate loaded", false)
        .summary(&Counts {
            ok: 1,
            ..Counts::default()
        });
    for line in report.render(false)? {
        println!("{line}");
    }
    Ok(())
}
