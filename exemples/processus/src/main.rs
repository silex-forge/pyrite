//! Programme `std` pour Silex qui lance `std-enfant` (dans l'image de
//! démarrage, absent du manifeste) par `std::process::Command`.
//!
//! Le scénario `std-process` attend, dans l'ordre :
//!
//! - `self: pid known, no args, cwd /, cores N` ;
//! - `echo: args un deux, env PYRITE=oui, cwd /Documents, relative read, stdin echoed, stderr apart, exit code 7`
//!   (l'enfant lit un fichier par le service que le parent lui transmet,
//!   `endpoint:fs+give` au manifeste ; `no files` à la place de
//!   `relative read` sans `+give`, scénario `std-process-relais`) ;
//! - `cat: 1 MiB through a pipe, same bytes` ;
//! - `fault: vector 14 at 0x10` ;
//! - `overflow: the child aborted` (et, plus haut, la ligne de l'enfant
//!   `thread 'main' has overflowed its stack`) ;
//! - `inherited line, own log: yes` (écrite par l'enfant dans le journal
//!   que le parent lui transmet, `log+give` au manifeste ; `own log: no`
//!   sans `+give` : le parent relaie) puis `inherit: done` ;
//! - `null: nothing written` ;
//! - `kill: killed, stdout ends, stdin broken` ;
//! - `missing: NotFound` ;
//! - `output: … us` (mesure) ;
//!
//! puis `std: bye` sur `stderr` et la fin avec 0. Tout écart finit avec 1,
//! la raison au journal.

#![feature(silex_ext)]

use std::io::{ErrorKind, Read, Write};
use std::os::silex::process::ExitStatusExt;
use std::process::{Command, Stdio};
use std::time::Instant;

const CHILD: &str = "std-enfant";

fn check(ok: bool, what: impl std::fmt::Display) -> Result<(), String> {
    if ok { Ok(()) } else { Err(what.to_string()) }
}

fn myself() -> Result<(), String> {
    let pid = std::process::id();
    let args = std::env::args_os().count();
    let cwd = std::env::current_dir().map_err(|e| format!("cwd {e:?}"))?;
    let cores = std::thread::available_parallelism().map_err(|e| format!("cores {e:?}"))?;
    check(
        pid > 0 && args == 0 && cwd.as_os_str() == "/",
        format!("pid {pid} args {args} cwd {cwd:?}"),
    )?;
    println!("self: pid known, no args, cwd /, cores {cores}");
    Ok(())
}

fn echo() -> Result<(), String> {
    let mut child = Command::new(CHILD)
        .args(["echo", "un", "deux"])
        .env("PYRITE", "oui")
        .current_dir("/Documents")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn echo: {e:?}"))?;
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    stdin
        .write_all(b"bonjour\n")
        .map_err(|e| format!("stdin {e:?}"))?;
    drop(stdin);
    let out = child
        .wait_with_output()
        .map_err(|e| format!("output {e:?}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let lines: Vec<&str> = stdout.lines().collect();
    // Fichiers transmis (`endpoint:fs+give`) : l'enfant lit ; sinon il
    // dit l'erreur, et la sortie le montre.
    let files = lines.get(3).is_some_and(|l| l.starts_with("relative ok "));
    let relative = files
        || lines
            .get(3)
            .is_some_and(|l| l.starts_with("relative error "));
    let expected = [
        "args un deux",
        "env PYRITE=oui",
        "cwd /Documents",
        "",
        "stdin bonjour",
    ];
    let same = lines.len() == 5
        && lines
            .iter()
            .zip(expected)
            .all(|(l, e)| e.is_empty() || *l == e);
    check(
        same && relative && stderr == "to stderr\n" && out.status.code() == Some(7),
        format!("echo: {stdout:?} {stderr:?} {}", out.status),
    )?;
    let read = if files { "relative read" } else { "no files" };
    println!(
        "echo: args un deux, env PYRITE=oui, cwd /Documents, {read}, stdin echoed, stderr apart, exit code 7"
    );
    Ok(())
}

fn cat() -> Result<(), String> {
    let mut child = Command::new(CHILD)
        .arg("cat")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn cat: {e:?}"))?;
    let data: Vec<u8> = (0..1u32 << 20).map(|i| (i % 251) as u8).collect();
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    let mut stdout = child.stdout.take().ok_or("no stdout")?;
    let back = std::thread::scope(|s| {
        let writer = s.spawn(|| {
            let r = stdin.write_all(&data);
            drop(stdin);
            r
        });
        let mut back = Vec::new();
        let read = stdout.read_to_end(&mut back);
        (
            writer.join().map_err(|_| "writer panicked".to_string()),
            read,
            back,
        )
    });
    let (written, read, back) = back;
    let status = child.wait().map_err(|e| format!("wait {e:?}"))?;
    check(
        matches!(written, Ok(Ok(()))) && read.is_ok() && back == data && status.success(),
        format!("cat: {} bytes back, {status}", back.len()),
    )?;
    println!("cat: 1 MiB through a pipe, same bytes");
    Ok(())
}

fn fault() -> Result<(), String> {
    let status = Command::new(CHILD)
        .arg("fault")
        .status()
        .map_err(|e| format!("fault {e:?}"))?;
    let fault = status.fault().ok_or(format!("no fault: {status}"))?;
    check(
        fault == (14, 0x10) && status.code().is_none(),
        format!("fault {status}"),
    )?;
    println!("fault: vector {} at {:#x}", fault.0, fault.1);
    Ok(())
}

fn overflow() -> Result<(), String> {
    let status = Command::new(CHILD)
        .arg("overflow")
        .status()
        .map_err(|e| format!("overflow {e:?}"))?;
    check(
        !status.success() && status.fault().is_none() && status.code().is_some(),
        format!("overflow {status}"),
    )?;
    println!("overflow: the child aborted");
    Ok(())
}

fn inherit() -> Result<(), String> {
    let status = Command::new(CHILD)
        .arg("inherit")
        .status()
        .map_err(|e| format!("inherit {e:?}"))?;
    check(status.success(), format!("inherit {status}"))?;
    println!("inherit: done");
    Ok(())
}

fn null() -> Result<(), String> {
    let status = Command::new(CHILD)
        .arg("silent")
        .stdout(Stdio::null())
        .status()
        .map_err(|e| format!("silent {e:?}"))?;
    check(status.success(), format!("silent {status}"))?;
    println!("null: nothing written");
    Ok(())
}

fn kill() -> Result<(), String> {
    let mut child = Command::new(CHILD)
        .arg("wait")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn wait: {e:?}"))?;
    check(
        child.try_wait().map_err(|e| format!("{e:?}"))?.is_none(),
        "already ended",
    )?;
    // `wait` ferme l'entrée de l'enfant : elle est prise avant.
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    child.kill().map_err(|e| format!("kill {e:?}"))?;
    let status = child.wait().map_err(|e| format!("wait {e:?}"))?;
    let mut rest = Vec::new();
    let read = child
        .stdout
        .take()
        .ok_or("no stdout")?
        .read_to_end(&mut rest);
    let write = stdin.write_all(&[0; 70 * 1024]);
    check(
        status.killed()
            && matches!(read, Ok(0))
            && write
                .as_ref()
                .is_err_and(|e| e.kind() == ErrorKind::BrokenPipe),
        format!("kill: {status} {read:?} {write:?}"),
    )?;
    println!("kill: killed, stdout ends, stdin broken");
    Ok(())
}

fn missing() -> Result<(), String> {
    let error = Command::new("absent")
        .status()
        .err()
        .ok_or("absent spawned")?;
    check(
        error.kind() == ErrorKind::NotFound,
        format!("missing {error:?}"),
    )?;
    println!("missing: NotFound");
    Ok(())
}

fn output() -> Result<(), String> {
    let start = Instant::now();
    let out = Command::new(CHILD)
        .arg("quick")
        .output()
        .map_err(|e| format!("quick {e:?}"))?;
    let took = start.elapsed();
    check(
        out.stdout == b"quick\n" && out.status.success(),
        format!("quick {out:?}"),
    )?;
    println!("output: {} us", took.as_micros());
    Ok(())
}

fn main() {
    let steps: [fn() -> Result<(), String>; 10] = [
        myself, echo, cat, fault, overflow, inherit, null, kill, missing, output,
    ];
    for step in steps {
        if let Err(why) = step() {
            println!("FAILED: {why}");
            std::process::exit(1);
        }
    }
    eprintln!("bye");
}
