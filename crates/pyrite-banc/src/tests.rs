#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

#[test]
fn parse_reads_every_option() {
    let options = Options::parse(strings(&[
        "--esp",
        "e",
        "--travail",
        "w",
        "--sortie",
        "33",
        "--sans-kvm",
        "--delai",
        "60",
        "--attendu",
        "std: a b",
        "--attendu",
        "init: ok",
        "--interdit",
        "std: after",
        "--smp",
        "4",
    ]))
    .unwrap();
    assert_eq!(
        options,
        Options {
            esp: "e".into(),
            work: "w".into(),
            exit: 33,
            no_kvm: true,
            timeout_s: 60,
            expected: strings(&["std: a b", "init: ok"]),
            refused: strings(&["std: after"]),
            smp: 4,
        }
    );
}

#[test]
fn parse_refuses_a_bad_core_count() {
    for bad in ["0", "x", "-1"] {
        let args = [
            "--esp",
            "e",
            "--travail",
            "w",
            "--sortie",
            "33",
            "--smp",
            bad,
        ];
        assert!(Options::parse(strings(&args)).is_err(), "{bad}");
    }
}

#[test]
fn parse_defaults() {
    let options =
        Options::parse(strings(&["--esp", "e", "--travail", "w", "--sortie", "35"])).unwrap();
    assert!(!options.no_kvm);
    assert_eq!(options.timeout_s, DEFAULT_TIMEOUT_S);
    assert!(options.expected.is_empty() && options.refused.is_empty());
    assert_eq!(options.smp, 1);
}

#[test]
fn parse_refuses_bad_lines() {
    for args in [
        &["--esp", "e", "--travail", "w"][..],
        &["--esp", "e", "--sortie", "1"],
        &["--travail", "w", "--sortie", "1"],
        &["--esp", "e", "--travail", "w", "--sortie", "x"],
        &[
            "--esp",
            "e",
            "--travail",
            "w",
            "--sortie",
            "1",
            "--delai",
            "-1",
        ],
        &["--esp", "e", "--travail", "w", "--sortie", "1", "--attendu"],
        &[
            "--esp",
            "e",
            "--travail",
            "w",
            "--sortie",
            "1",
            "--quoi",
            "x",
        ],
    ] {
        assert!(Options::parse(strings(args)).is_err(), "{args:?}");
    }
}

#[test]
fn verdict_accepts_a_good_run() {
    let log = "kernel: up\nstd: hello\ninit: all checks passed\n";
    let problems = verdict(
        log,
        &strings(&["std: hello", "init: all checks passed"]),
        &strings(&["std: after"]),
        33,
        33,
    );
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn verdict_names_every_problem() {
    let log = "std: before\nstd: after the panic\n";
    let problems = verdict(
        log,
        &strings(&["std: before", "init: check std failed"]),
        &strings(&["std: after the panic"]),
        35,
        33,
    );
    assert_eq!(
        problems,
        strings(&[
            "absent du journal : init: check std failed",
            "interdit au journal : std: after the panic",
            "QEMU a fini avec 33 (35 attendu)",
        ])
    );
}
