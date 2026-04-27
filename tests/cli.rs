use assert_cmd::Command;
use predicates::str::contains;

#[test]
fn test_help_mentions_visual_search() {
    let mut cmd = Command::cargo_bin("saccada").unwrap();
    cmd.arg("--help");
    cmd.assert()
        .success()
        .stdout(contains("Visual-search rule engine"));
}

#[test]
fn test_runs_default_plan() {
    let mut cmd = Command::cargo_bin("saccada").unwrap();
    cmd.assert()
        .success()
        .stdout(contains("Saccada search pathway"))
        .stdout(contains("Next moves"))
        .stdout(contains("principle"));
}

#[test]
fn test_medication_cli_prints_escalation() {
    let mut cmd = Command::cargo_bin("saccada").unwrap();
    cmd.args(["--item", "medication", "--urgency", "medication"]);
    cmd.assert()
        .success()
        .stdout(contains("Escalation"))
        .stdout(contains("pharmacy"));
}

#[test]
fn test_example_prints_template_variants() {
    let mut cmd = Command::cargo_bin("saccada").unwrap();
    cmd.args(["--item", "wallet", "--example"]);
    cmd.assert()
        .success()
        .stdout(contains("Template variants"))
        .stdout(contains("partial cue"));
}
