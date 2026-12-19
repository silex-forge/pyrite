//! `--orphan-handling=error` pour `wild`, qui ne connaît pas l'option.
//!
//! Avec un script d'édition de liens (`-T`), GNU ld refuse ainsi toute
//! section d'entrée que le script ne place pas, au lieu de lui donner une
//! section de sortie à elle (« orpheline »). `wild` place les orphelines
//! dans des sections de sortie de leur nom : l'édition de liens faite, la
//! sortie ne doit avoir aucune section que le script ne nomme pas. C'est
//! ce que vérifie [`check`] ; une orpheline fait échouer l'édition de
//! liens et la sortie est retirée, comme avec ld.

/// `wild` ne lit un script d'édition de liens que s'il est en ASCII : les
/// lettres accentuées des commentaires (`/* … */`) d'un texte UTF-8 sont
/// remplacées par des espaces. Tout autre fichier est rendu tel quel.
#[must_use]
pub fn ascii_comments(bytes: Vec<u8>) -> Vec<u8> {
    if bytes.is_ascii() || bytes.contains(&0) || std::str::from_utf8(&bytes).is_err() {
        return bytes;
    }
    let text = String::from_utf8(bytes).unwrap_or_default();
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        let (comment, after) = match rest[start..].find("*/") {
            Some(end) => rest[start..].split_at(end + 2),
            None => (&rest[start..], ""),
        };
        out.extend(comment.chars().map(|c| if c.is_ascii() { c } else { ' ' }));
        rest = after;
    }
    out.push_str(rest);
    out.into_bytes()
}

/// Ce que demande `--orphan-handling`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handling {
    /// `place` (le défaut) : rien à vérifier.
    Place,
    /// `error` : une orpheline fait échouer l'édition de liens.
    Error,
}

/// Retire `--orphan-handling` des arguments (`=valeur` ou valeur à part),
/// rend les autres et ce qui était demandé. `warn` et `discard` sont
/// refusés : `wild` ne saurait pas les tenir.
///
/// # Errors
///
/// Valeur absente ou inconnue.
pub fn take(args: Vec<String>) -> Result<(Vec<String>, Handling), String> {
    let mut kept = Vec::with_capacity(args.len());
    let mut handling = Handling::Place;
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        let value = if let Some(v) = a
            .strip_prefix("--orphan-handling=")
            .or_else(|| a.strip_prefix("-orphan-handling="))
        {
            v.to_owned()
        } else if a == "--orphan-handling" || a == "-orphan-handling" {
            it.next().ok_or("--orphan-handling: value missing")?
        } else {
            kept.push(a);
            continue;
        };
        handling = match value.as_str() {
            "place" => Handling::Place,
            "error" => Handling::Error,
            other => return Err(format!("--orphan-handling={other}: not supported")),
        };
    }
    Ok((kept, handling))
}

/// Le script (`-T <fichier>` ou `-T<fichier>`) et la sortie (`-o
/// <fichier>` ou `-o<fichier>`) des arguments.
#[must_use]
pub fn script_and_output(args: &[String]) -> (Option<String>, Option<String>) {
    let mut script = None;
    let mut output = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-T" | "--script" => script = it.next().cloned(),
            "-o" | "--output" => output = it.next().cloned(),
            _ => {
                if let Some(s) = a.strip_prefix("--script=").or_else(|| a.strip_prefix("-T")) {
                    script = Some(s.to_owned());
                } else if let Some(o) = a.strip_prefix("--output=").or_else(|| a.strip_prefix("-o"))
                {
                    output = Some(o.to_owned());
                }
            }
        }
    }
    (script, output)
}

/// Retire les commentaires `/* … */` d'un script.
fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        rest = rest[start + 2..]
            .find("*/")
            .map_or("", |end| &rest[start + 2 + end + 2..]);
        out.push(' ');
    }
    out.push_str(rest);
    out
}

/// Les sections de sortie que nomme le bloc `SECTIONS` d'un script
/// (`/DISCARD/` non compris).
#[must_use]
pub fn declared(script: &str) -> Vec<String> {
    let text = without_comments(script);
    let Some(at) = text.find("SECTIONS") else {
        return Vec::new();
    };
    let body = &text[at + "SECTIONS".len()..];
    let Some(open) = body.find('{') else {
        return Vec::new();
    };
    let bytes = body.as_bytes();
    let mut names = Vec::new();
    let mut i = open + 1;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_whitespace() || c == b';' {
            i += 1;
            continue;
        }
        if c == b'}' {
            break;
        }
        // Une instruction : un nom, puis `=` (affectation) ou une section.
        let start = i;
        while i < bytes.len() && !b" \t\r\n{}:;=(".contains(&bytes[i]) {
            i += 1;
        }
        let name = &body[start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if name.is_empty() || bytes.get(i) == Some(&b'=') || bytes.get(i) == Some(&b'(') {
            // Affectation ou commande (`ASSERT(...)`) : jusqu'au `;`.
            while i < bytes.len() && bytes[i] != b';' {
                i += 1;
            }
            continue;
        }
        // Une section de sortie : jusqu'à son `{`, son `}`, puis ce qui
        // suit (`:segment`, `> région`) jusqu'au prochain nom.
        while i < bytes.len() && bytes[i] != b'{' {
            i += 1;
        }
        let mut depth = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        i += 1;
                        break;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        loop {
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            match bytes.get(i) {
                Some(b':' | b'>' | b'=') => {
                    i += 1;
                    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                        i += 1;
                    }
                    while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'}' {
                        i += 1;
                    }
                }
                _ => break,
            }
        }
        if name != "/DISCARD/" {
            names.push(name.to_owned());
        }
    }
    names
}

/// Les noms et tailles des sections d'un ELF64 petit-boutiste (la
/// section nulle exclue).
///
/// # Errors
///
/// Fichier qui n'est pas un ELF64 lisible.
pub fn sections(elf: &[u8]) -> Result<Vec<(String, usize)>, String> {
    let bad = || "output is not a readable ELF64 file".to_owned();
    if elf.get(..5) != Some(b"\x7fELF\x02") {
        return Err(bad());
    }
    let u16_at = |at: usize| -> Result<usize, String> {
        Ok(usize::from(u16::from_le_bytes(
            elf.get(at..at + 2)
                .ok_or_else(bad)?
                .try_into()
                .map_err(|_| bad())?,
        )))
    };
    let u32_at = |at: usize| -> Result<usize, String> {
        usize::try_from(u32::from_le_bytes(
            elf.get(at..at + 4)
                .ok_or_else(bad)?
                .try_into()
                .map_err(|_| bad())?,
        ))
        .map_err(|_| bad())
    };
    let u64_at = |at: usize| -> Result<usize, String> {
        usize::try_from(u64::from_le_bytes(
            elf.get(at..at + 8)
                .ok_or_else(bad)?
                .try_into()
                .map_err(|_| bad())?,
        ))
        .map_err(|_| bad())
    };
    let (shoff, shentsize, shnum, shstrndx) =
        (u64_at(0x28)?, u16_at(0x3A)?, u16_at(0x3C)?, u16_at(0x3E)?);
    let header = |n: usize| shoff + n * shentsize;
    let strings = u64_at(header(shstrndx) + 0x18)?;
    let mut names = Vec::new();
    for n in 1..shnum {
        let at = strings + u32_at(header(n))?;
        let tail = elf.get(at..).ok_or_else(bad)?;
        let end = tail.iter().position(|&b| b == 0).ok_or_else(bad)?;
        let size = u64_at(header(n) + 0x20)?;
        names.push((String::from_utf8_lossy(&tail[..end]).into_owned(), size));
    }
    Ok(names)
}

/// Les sections non vides de `elf` que `script` ne nomme pas, avec leur
/// taille. Une section vide ne place rien : elle n'est pas orpheline.
///
/// # Errors
///
/// Sortie illisible.
pub fn check(script: &str, elf: &[u8]) -> Result<Vec<String>, String> {
    let known = declared(script);
    Ok(sections(elf)?
        .into_iter()
        .filter(|(name, size)| *size > 0 && !known.contains(name))
        .map(|(name, size)| format!("{name} ({size} bytes)"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn accents_of_comments() {
        let script = "/* Disposition du noyau : moitié haute */\nENTRY(_start)\n"
            .as_bytes()
            .to_vec();
        let out = ascii_comments(script);
        assert!(out.is_ascii());
        assert_eq!(
            out,
            b"/* Disposition du noyau : moiti  haute */\nENTRY(_start)\n"
        );
        // Hors des commentaires, ou pas du texte : inchangé.
        assert_eq!(ascii_comments("é".as_bytes().to_vec()), "é".as_bytes());
        assert_eq!(ascii_comments(b"\x7fELF\0\xff".to_vec()), b"\x7fELF\0\xff");
    }

    #[test]
    fn option_is_taken() {
        let (args, h) = take(strings(&["-o", "k", "--orphan-handling=error", "a.o"])).unwrap();
        assert_eq!(args, strings(&["-o", "k", "a.o"]));
        assert_eq!(h, Handling::Error);
        let (args, h) = take(strings(&["--orphan-handling", "place", "a.o"])).unwrap();
        assert_eq!((args, h), (strings(&["a.o"]), Handling::Place));
        assert_eq!(take(strings(&["a.o"])).unwrap().1, Handling::Place);
        assert!(take(strings(&["--orphan-handling=warn"])).is_err());
        assert!(take(strings(&["--orphan-handling"])).is_err());
    }

    #[test]
    fn script_and_output_are_found() {
        let args = strings(&["-flavor", "gnu", "-T/b/linker.ld", "x.o", "-o", "/t/k"]);
        assert_eq!(
            script_and_output(&args),
            (Some("/b/linker.ld".into()), Some("/t/k".into()))
        );
        let args = strings(&["-T", "s.ld", "-o/t/k"]);
        assert_eq!(
            script_and_output(&args),
            (Some("s.ld".into()), Some("/t/k".into()))
        );
    }

    const SCRIPT: &str = "/* en-tête { } */
ENTRY(_start)
PHDRS { text PT_LOAD FLAGS(5); data PT_LOAD FLAGS(6); }
SECTIONS
{
    . = 0xFFFFFFFF80000000;
    .text : ALIGN(4096)
    {
        __text_start = .; /* { */
        *(.text .text.*)
        . = ALIGN(4096);
    } :text
    . = ALIGN(4096);
    .data : ALIGN(4096) { *(.data .data.*) } :data
    .bss : ALIGN(16) { *(.bss .bss.*) *(COMMON) } :data
    .symtab 0 : { *(.symtab) }
    /DISCARD/ : { *(.comment .note .note.*) }
}
";

    #[test]
    fn declared_sections() {
        assert_eq!(
            declared(SCRIPT),
            strings(&[".text", ".data", ".bss", ".symtab"])
        );
        assert!(declared("ENTRY(_start)").is_empty());
    }

    /// Un ELF64 minimal : en-tête, puis les noms, puis les en-têtes de
    /// sections (nulle, chaque nom, `.shstrtab`) ; chaque section fait 8
    /// octets, sauf celles dont le nom finit par `@vide`.
    fn elf_with(names: &[&str]) -> Vec<u8> {
        let mut strtab = vec![0u8];
        let mut offsets = Vec::new();
        for n in names.iter().chain([&".shstrtab"]) {
            offsets.push(strtab.len() as u32);
            strtab.extend_from_slice(n.as_bytes());
            strtab.push(0);
        }
        let shoff = 64 + strtab.len();
        let shnum = names.len() + 2;
        let mut elf = vec![0u8; shoff + shnum * 64];
        elf[..5].copy_from_slice(b"\x7fELF\x02");
        elf[0x28..0x30].copy_from_slice(&(shoff as u64).to_le_bytes());
        elf[0x3A..0x3C].copy_from_slice(&64u16.to_le_bytes());
        elf[0x3C..0x3E].copy_from_slice(&(shnum as u16).to_le_bytes());
        elf[0x3E..0x40].copy_from_slice(&((shnum - 1) as u16).to_le_bytes());
        elf[64..64 + strtab.len()].copy_from_slice(&strtab);
        for (i, off) in offsets.iter().enumerate() {
            let h = shoff + (i + 1) * 64;
            elf[h..h + 4].copy_from_slice(&off.to_le_bytes());
            let empty = names.get(i).is_some_and(|n| n.ends_with("@vide"));
            let size: u64 = if empty { 0 } else { 8 };
            elf[h + 0x20..h + 0x28].copy_from_slice(&size.to_le_bytes());
        }
        let h = shoff + (shnum - 1) * 64;
        elf[h + 0x18..h + 0x20].copy_from_slice(&64u64.to_le_bytes());
        elf
    }

    #[test]
    fn orphans_are_found() {
        let script = format!("{SCRIPT}\n.shstrtab 0 : {{ }}");
        // `.shstrtab` hors de SECTIONS ci-dessus : c'est une orpheline.
        let elf = elf_with(&[".text", ".data", ".bss", ".symtab"]);
        let names: Vec<String> = sections(&elf)
            .unwrap()
            .into_iter()
            .map(|(n, _)| n)
            .collect();
        assert_eq!(
            names,
            strings(&[".text", ".data", ".bss", ".symtab", ".shstrtab"])
        );
        assert_eq!(
            check(&script, &elf).unwrap(),
            strings(&[".shstrtab (8 bytes)"])
        );
        let elf = elf_with(&[".text", ".rodata.inconnue", ".plt.got@vide"]);
        assert_eq!(
            check(SCRIPT, &elf).unwrap(),
            strings(&[".rodata.inconnue (8 bytes)", ".shstrtab (8 bytes)"])
        );
        assert!(sections(b"pas un elf").is_err());
    }
}
