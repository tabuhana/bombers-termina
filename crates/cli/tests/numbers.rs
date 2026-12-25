//! That the real `tatl` prints data alone, and says beside it what it left out.

use std::process::{Command, Output};

#[test]
fn what_is_left_out_is_told_apart_from_the_data() {
    let dir = tempfile::tempdir().unwrap();
    let tatl = |words: &[&str]| -> Output {
        let out = Command::new(env!("CARGO_BIN_EXE_tatl"))
            .env("TATL_HOME", dir.path())
            .args(words)
            .output()
            .unwrap();
        assert!(out.status.success(), "{words:?}");
        out
    };
    let said = |out: &Output| {
        (
            String::from_utf8(out.stdout.clone()).unwrap(),
            String::from_utf8(out.stderr.clone()).unwrap(),
        )
    };
    tatl(&["weight", "80.5"]);
    tatl(&["weight", "79.5"]);
    let sum = ["get", "weight", "--sum"];
    assert_eq!(said(&tatl(&sum)), ("160.0\n".into(), String::new()));

    tatl(&["weight", "80 kg"]);

    assert_eq!(
        said(&tatl(&sum)),
        (
            "160.0\n".into(),
            "Left out 1 piece that isn't a number\n".into()
        )
    );

    tatl(&["log", "calm", "why", "rain"]);
    let (table, beside) = said(&tatl(&["get", "log", "--csv"]));
    assert_eq!((&*table, &*beside), ("date,text\n", "Left out 1 section\n"));
}
