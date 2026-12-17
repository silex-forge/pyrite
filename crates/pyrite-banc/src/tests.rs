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
        "--processeur-emule",
        "max,vendor=GenuineIntel",
        "--memoire",
        "1024",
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
            relay: None,
            emulated_cpu: Some("max,vendor=GenuineIntel".into()),
            memory_mib: Some(1024),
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
    assert_eq!(options.emulated_cpu, None);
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

#[test]
fn relayed_keeps_the_service_lines_and_reads_the_exit_code() {
    let log = "init: started\nrun: running 2 tests\nfs: serving home\nrun: test a ... ok\n\
               run:  indented\nrunner: not mine\nrun: pyrite-run: exit 101\ninit: all checks passed\n";
    let got = relayed(log, "run");
    assert_eq!(
        got.lines,
        strings(&["running 2 tests", "test a ... ok", " indented"])
    );
    assert_eq!(got.code, Some(101));
}

#[test]
fn relayed_without_an_exit_line_has_no_code() {
    let got = relayed("run: test a ... ok\nrun: pyrite-run: exit x\n", "run");
    assert_eq!(got.lines, strings(&["test a ... ok", "pyrite-run: exit x"]));
    assert_eq!(got.code, None);
    assert_eq!(
        relayed("", "run"),
        Relayed {
            lines: vec![],
            code: None
        }
    );
}

#[test]
fn parse_reads_the_relay_option() {
    let options = Options::parse(strings(&[
        "--esp",
        "e",
        "--travail",
        "w",
        "--sortie",
        "33",
        "--relais",
        "run",
    ]))
    .unwrap();
    assert_eq!(options.relay.as_deref(), Some("run"));
}

#[test]
fn parse_refuses_a_memory_that_is_not_a_size() {
    for bad in ["x", "0", "-5"] {
        let err = Options::parse(strings(&[
            "--esp",
            "e",
            "--travail",
            "w",
            "--sortie",
            "1",
            "--memoire",
            bad,
        ]))
        .unwrap_err();
        assert!(err.contains("--memoire"), "{err}");
    }
}
