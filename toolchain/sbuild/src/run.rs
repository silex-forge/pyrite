//! La construction : chaque unité, dans l'ordre du graphe, est refaite si
//! son empreinte a changé. L'empreinte est faite du contenu, pas des
//! dates : la version de `rustc`, ses arguments, le contenu de chaque
//! source que `rustc` a lue (son fichier `.d`) et les empreintes des
//! dépendances. Elle est gardée à côté des sorties
//! (`<deps>/.sbuild/<crate>-<hash>`), écrite seulement après un `rustc`
//! réussi.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use onyx_crypto::digest::Sha256Stream;

use crate::units::Graph;

/// Les sources d'un fichier de dépendances de `rustc` (format Make :
/// `cible: source source…`, espaces échappées par `\`).
#[must_use]
pub fn dep_info_sources(text: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') {
            continue;
        }
        let Some((_, rest)) = line.split_once(": ") else {
            continue;
        };
        let mut word = String::new();
        let mut chars = rest.chars().peekable();
        let mut push = |w: &mut String| {
            if !w.is_empty() {
                let p = PathBuf::from(std::mem::take(w));
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        };
        while let Some(c) = chars.next() {
            match c {
                '\\' if chars.peek() == Some(&' ') => {
                    word.push(' ');
                    chars.next();
                }
                ' ' => push(&mut word),
                c => word.push(c),
            }
        }
        push(&mut word);
    }
    out
}

/// Empreinte d'une unité, `None` si une source manque (à refaire).
fn fingerprint(
    root: &Path,
    rustc_version: &str,
    args: &[String],
    sources: &[PathBuf],
    deps: &[String],
) -> Option<String> {
    let mut h = Sha256Stream::new();
    h.update(rustc_version.as_bytes());
    for a in args {
        h.update(a.as_bytes());
        h.update(&[0]);
    }
    for s in sources {
        let bytes = fs::read(root.join(s)).ok()?;
        h.update(s.as_os_str().as_encoded_bytes());
        h.update(&[0]);
        h.update(&(bytes.len() as u64).to_le_bytes());
        h.update(&bytes);
    }
    for d in deps {
        h.update(d.as_bytes());
    }
    Some(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Ce que fait une construction.
pub struct Build<'a> {
    pub root: &'a Path,
    pub rustc: &'a Path,
    /// Écrit chaque commande au lieu de la lancer.
    pub dry_run: bool,
}

/// Bilan d'une construction.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub built: Vec<String>,
    pub fresh: Vec<String>,
}

fn rustc_version(rustc: &Path) -> Result<String, String> {
    let out = Command::new(rustc)
        .arg("-vV")
        .output()
        .map_err(|e| format!("cannot run `{}`: {e}", rustc.display()))?;
    if !out.status.success() {
        return Err(format!("`{} -vV` failed", rustc.display()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Un mot pour le shell, entre guillemets simples s'il le faut (comme
/// `cargo build -v`).
fn quote(word: &str) -> String {
    let safe = |c: char| c.is_ascii_alphanumeric() || "-_=/,.+".contains(c);
    if !word.is_empty() && word.chars().all(safe) {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

/// La commande, comme `cargo build -v` l'écrit.
#[must_use]
pub fn command_line(rustc: &Path, args: &[String]) -> String {
    let mut line = quote(&rustc.display().to_string());
    for a in args {
        line.push(' ');
        line.push_str(&quote(a));
    }
    line
}

impl Build<'_> {
    /// Construit `graph`.
    ///
    /// # Errors
    ///
    /// `rustc` introuvable ou en échec, sorties impossibles à écrire.
    pub fn run(&self, graph: &Graph, out: &mut dyn std::io::Write) -> Result<Report, String> {
        let mut report = Report::default();
        if self.dry_run {
            for u in &graph.units {
                writeln!(out, "{}", command_line(self.rustc, &u.args))
                    .map_err(|e| e.to_string())?;
                report.built.push(u.package.clone());
            }
            return Ok(report);
        }
        let version = rustc_version(self.rustc)?;
        let marks = graph.deps_dir.join(".sbuild");
        fs::create_dir_all(&marks).map_err(|e| format!("{}: {e}", marks.display()))?;
        let mut prints: Vec<String> = Vec::with_capacity(graph.units.len());
        for u in &graph.units {
            let deps: Vec<String> = u.deps.iter().map(|(i, _)| prints[*i].clone()).collect();
            let mark = marks.join(format!("{}-{}", u.crate_name, u.hash));
            let current = || {
                let text = fs::read_to_string(u.dep_info(&graph.deps_dir)).ok()?;
                fingerprint(
                    self.root,
                    &version,
                    &u.args,
                    &dep_info_sources(&text),
                    &deps,
                )
            };
            let fresh = current().filter(|f| {
                fs::read_to_string(&mark).ok().as_deref() == Some(f.as_str())
                    && u.rlib(&graph.deps_dir).exists()
                    && u.rmeta(&graph.deps_dir).exists()
            });
            if let Some(f) = fresh {
                writeln!(out, "       Fresh {}", u.package).map_err(|e| e.to_string())?;
                report.fresh.push(u.package.clone());
                prints.push(f);
                continue;
            }
            writeln!(out, "   Compiling {}", u.package).map_err(|e| e.to_string())?;
            // L'ancienne empreinte d'abord : un `rustc` interrompu laisse
            // l'unité à refaire.
            let _ = fs::remove_file(&mark);
            let status = Command::new(self.rustc)
                .args(&u.args)
                .current_dir(self.root)
                .status()
                .map_err(|e| format!("cannot run `{}`: {e}", self.rustc.display()))?;
            if !status.success() {
                return Err(format!("could not compile `{}` ({status})", u.package));
            }
            let f = current().ok_or_else(|| format!("`{}`: no dependency file", u.package))?;
            fs::write(&mark, &f).map_err(|e| format!("{}: {e}", mark.display()))?;
            report.built.push(u.package.clone());
            prints.push(f);
        }
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guillemets() {
        let line = command_line(
            Path::new("rustc"),
            &[
                "--cfg".into(),
                "feature=\"x\"".into(),
                "--deny=clippy::a".into(),
                "a'b".into(),
            ],
        );
        assert_eq!(
            line,
            r#"rustc --cfg 'feature="x"' '--deny=clippy::a' 'a'\''b'"#
        );
    }

    #[test]
    fn fichier_de_dependances() {
        let text = "/t/libx-1.rmeta: a/src/lib.rs a/src/mon\\ module.rs\n\n\
                    /t/x-1.d: a/src/lib.rs a/src/mon\\ module.rs\n\n\
                    a/src/lib.rs:\na/src/mon\\ module.rs:\n\n# env-dep:X=1\n";
        assert_eq!(
            dep_info_sources(text),
            [
                PathBuf::from("a/src/lib.rs"),
                PathBuf::from("a/src/mon module.rs")
            ]
        );
    }

    #[test]
    fn empreinte_du_contenu() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/essais")
            .join(format!("empreinte-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("lib.rs"), "fn a() {}").unwrap();
        let src = [PathBuf::from("lib.rs")];
        let args = ["--x".to_owned()];
        let one = fingerprint(&dir, "v", &args, &src, &[]).unwrap();
        // Même contenu réécrit (date changée) : même empreinte.
        fs::write(dir.join("lib.rs"), "fn a() {}").unwrap();
        assert_eq!(fingerprint(&dir, "v", &args, &src, &[]).unwrap(), one);
        fs::write(dir.join("lib.rs"), "fn b() {}").unwrap();
        assert_ne!(fingerprint(&dir, "v", &args, &src, &[]).unwrap(), one);
        assert_ne!(fingerprint(&dir, "w", &args, &src, &[]), Some(one.clone()));
        assert_ne!(
            fingerprint(&dir, "v", &args, &src, &["d".into()]),
            Some(one)
        );
        assert!(fingerprint(&dir, "v", &args, &[PathBuf::from("absent")], &[]).is_none());
        fs::remove_dir_all(&dir).unwrap();
    }
}
