//! That the real `bnb` prints a number alone, and says beside it what it left out.

use std::process::{Command, Output};

#[test]
fn what_is_left_out_is_told_apart_from_the_number() {
    let dir = tempfile::tempdir().unwrap();
    let bnb = |words: &[&str]| -> Output {
        let out = Command::new(env!("CARGO_BIN_EXE_bnb"))
            .env("BNB_HOME", dir.path())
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
    bnb(&["weight", "80.5"]);
    bnb(&["weight", "79.5"]);
    let sum = ["get", "weight", "--sum"];
    assert_eq!(said(&bnb(&sum)), ("160.0\n".into(), String::new()));

    bnb(&["weight", "80 kg"]);

    assert_eq!(
        said(&bnb(&sum)),
        (
            "160.0\n".into(),
            "Left out 1 piece that isn't a number\n".into()
        )
    );
}
