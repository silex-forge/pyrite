//! `check-codegen` sur des objets fabriqués : ce qu'il refuse, ce qu'il
//! laisse passer.

use object::write::{Object, Symbol, SymbolSection};
use object::{Architecture, BinaryFormat, Endianness, SymbolFlags, SymbolKind, SymbolScope};
use pyrite_controle::codegen::{Kind, check, check_with};

/// Un objet ELF x86-64 dont `.text` porte chaque fonction, l'une après
/// l'autre.
fn elf(functions: &[(&str, &[u8])]) -> Vec<u8> {
    let mut obj = Object::new(BinaryFormat::Elf, Architecture::X86_64, Endianness::Little);
    let text = obj.section_id(object::write::StandardSection::Text);
    for (name, code) in functions {
        let offset = obj.append_section_data(text, code, 1);
        obj.add_symbol(Symbol {
            name: name.as_bytes().to_vec(),
            value: offset,
            size: code.len() as u64,
            kind: SymbolKind::Text,
            scope: SymbolScope::Linkage,
            weak: false,
            section: SymbolSection::Section(text),
            flags: SymbolFlags::None,
        });
    }
    obj.write().unwrap()
}

/// push rbp ; mov rbp, rsp ; mov rax, [rsp + 8] ; pop rbp ; ret
const CLEAN: &[u8] = &[
    0x55, 0x48, 0x89, 0xe5, 0x48, 0x8b, 0x44, 0x24, 0x08, 0x5d, 0xc3,
];

fn kinds(functions: &[(&str, &[u8])]) -> Vec<(String, Kind)> {
    check(&elf(functions))
        .unwrap()
        .findings
        .into_iter()
        .map(|f| (f.symbol, f.kind))
        .collect()
}

#[test]
fn code_sans_etat_etendu_accepte() {
    let report = check(&elf(&[("propre", CLEAN)])).unwrap();
    assert!(report.findings.is_empty(), "{:?}", report.findings);
    assert_eq!(report.instructions, 5);
}

#[test]
fn ecriture_sse_refusee() {
    // movaps xmm0, [rax]
    let found = kinds(&[("propre", CLEAN), ("copie", &[0x0f, 0x28, 0x00, 0xc3])]);
    assert_eq!(found, [("copie".to_string(), Kind::SimdWrite)]);
}

#[test]
fn ecriture_mmx_et_avx_refusees() {
    // movq mm0, [rax] ; vzeroupper
    let found = kinds(&[("mmx", &[0x0f, 0x6f, 0x00]), ("avx", &[0xc5, 0xf8, 0x77])]);
    assert_eq!(
        found,
        [
            ("mmx".to_string(), Kind::SimdWrite),
            ("avx".to_string(), Kind::SimdWrite)
        ]
    );
}

#[test]
fn mxcsr_et_x87_refuses() {
    // ldmxcsr [rax] ; fninit
    let found = kinds(&[("mxcsr", &[0x0f, 0xae, 0x10]), ("x87", &[0xdb, 0xe3])]);
    assert_eq!(
        found,
        [
            ("mxcsr".to_string(), Kind::SimdWrite),
            ("x87".to_string(), Kind::X87)
        ]
    );
}

#[test]
fn lecture_sse_comptee_pas_refusee() {
    // movq rax, xmm0 : l'autotest de Basalte lit `xmm0` pour prouver qu'il
    // n'a pas fui d'un fil à l'autre ; une lecture ne change pas l'état
    // d'un fil utilisateur.
    let report = check(&elf(&[("lit", &[0x66, 0x48, 0x0f, 0x7e, 0xc0, 0xc3])])).unwrap();
    assert!(report.findings.is_empty(), "{:?}", report.findings);
    assert_eq!(report.simd_reads, 1);
}

#[test]
fn sauvegarde_et_restauration_de_l_etat_acceptees() {
    // xsave64 [rdi] ; xrstor64 [rdi] ; fxsave64 [rdi] : le changement de
    // fil sauve et rend l'état du fil, c'est son rôle.
    let code = [
        0x48, 0x0f, 0xae, 0x27, 0x48, 0x0f, 0xae, 0x2f, 0x48, 0x0f, 0xae, 0x07, 0xc3,
    ];
    let report = check(&elf(&[("bascule", &code)])).unwrap();
    assert!(report.findings.is_empty(), "{:?}", report.findings);
}

#[test]
fn acces_sous_la_pile_refuse() {
    // mov [rsp - 8], rax : sans zone rouge, une interruption écrase ce
    // qui est sous `rsp`.
    let found = kinds(&[("sous", &[0x48, 0x89, 0x44, 0x24, 0xf8, 0xc3])]);
    assert_eq!(found, [("sous".to_string(), Kind::BelowStack)]);
}

#[test]
fn lea_sous_la_pile_accepte() {
    // lea rsp, [rsp - 16] : un calcul d'adresse, pas un accès.
    let report = check(&elf(&[("lea", &[0x48, 0x8d, 0x64, 0x24, 0xf0, 0xc3])])).unwrap();
    assert!(report.findings.is_empty(), "{:?}", report.findings);
}

#[test]
fn constat_nomme_adresse_et_instruction() {
    let report = check(&elf(&[
        ("propre", CLEAN),
        ("copie", &[0x0f, 0x28, 0x00, 0xc3]),
    ]))
    .unwrap();
    let f = &report.findings[0];
    assert_eq!(f.address, CLEAN.len() as u64);
    assert_eq!(f.offset, 0);
    assert!(f.instruction.contains("movaps"), "{}", f.instruction);
}

#[test]
fn pas_un_elf() {
    assert!(check(b"bonjour").is_err());
}

#[test]
fn acces_indexe_par_rsp_accepte() {
    // movzx esi, byte [rsp + rdx - 2] : l'index rend l'adresse au-dessus
    // de `rsp` (vu dans le noyau de LLVM, `dmesg::Header::encode`).
    let report = check(&elf(&[("indexe", &[0x0f, 0xb6, 0x74, 0x14, 0xfe, 0xc3])])).unwrap();
    assert!(report.findings.is_empty(), "{:?}", report.findings);
}

#[test]
fn table_de_sauts_de_cranelift_sautee() {
    // Cranelift écrit la table de sauts juste après `jmp rcx` :
    //   lea rcx, [rip + 9] ; movsxd rax, [rcx + rax*4] ; add rcx, rax ;
    //   jmp rcx ; table (décalages depuis la table : 12, 12, 0xe3db) ;
    //   movaps xmm0, [rax] ; ret
    // Lus comme du code, les octets de la table donnent `fninit` (db e3).
    let mut code = vec![
        0x48, 0x8d, 0x0d, 0x09, 0x00, 0x00, 0x00, 0x48, 0x63, 0x04, 0x81, 0x48, 0x01, 0xc1, 0xff,
        0xe1,
    ];
    for entry in [12i32, 12, 0xe3db] {
        code.extend_from_slice(&entry.to_le_bytes());
    }
    code.extend_from_slice(&[0x0f, 0x28, 0x00, 0xc3]);
    let report = check(&elf(&[("aiguillage", &code)])).unwrap();
    let found: Vec<_> = report.findings.iter().map(|f| (f.offset, f.kind)).collect();
    assert_eq!(found, [(28, Kind::SimdWrite)]);
}

#[test]
fn table_bornee_par_cmovb_sautee_meme_vers_l_arriere() {
    // Cranelift borne l'index avant la table : mov eax, 2 ; cmp ecx, eax ;
    // cmovb eax, ecx (trois entrées, la dernière par défaut). Une entrée
    // peut viser du code avant la table (décalage négatif).
    let mut code = vec![0xb8, 0x02, 0x00, 0x00, 0x00, 0x39, 0xc1, 0x0f, 0x42, 0xc1];
    code.extend_from_slice(&[
        0x48, 0x8d, 0x0d, 0x09, 0x00, 0x00, 0x00, 0x48, 0x63, 0x04, 0x81, 0x48, 0x01, 0xc1, 0xff,
        0xe1,
    ]);
    for entry in [-26i32, 12, 0xe3db] {
        code.extend_from_slice(&entry.to_le_bytes());
    }
    code.extend_from_slice(&[0x0f, 0x28, 0x00, 0xc3]);
    let report = check(&elf(&[("aiguillage", &code)])).unwrap();
    let found: Vec<_> = report.findings.iter().map(|f| (f.offset, f.kind)).collect();
    assert_eq!(found, [(38, Kind::SimdWrite)]);
}

#[test]
fn fonction_permise_dite_a_part() {
    // ldmxcsr [rax] dans une fonction de la liste : rapporté comme permis.
    let elf = elf(&[
        ("gabarit", &[0x0f, 0xae, 0x10, 0xc3]),
        ("autre", &[0x0f, 0xae, 0x10, 0xc3]),
    ]);
    let report = check_with(&elf, &["gabarit".to_string()]).unwrap();
    let found: Vec<_> = report.findings.iter().map(|f| f.symbol.as_str()).collect();
    let allowed: Vec<_> = report.allowed.iter().map(|f| f.symbol.as_str()).collect();
    assert_eq!(found, ["autre"]);
    assert_eq!(allowed, ["gabarit"]);
}

/// Constante de 8 octets dont les octets 4 et 5 se décodent en `faddp`.
const POOL: [u8; 8] = [0x03, 0x00, 0x00, 0x00, 0xde, 0xc0, 0x13, 0x51];

#[test]
fn constante_lue_par_rip_sautee() {
    // Cranelift place ses constantes après la fin du code de la
    // fonction : cmp rax, [rip + 2] ; ud2 ; puis la constante lue.
    let mut code = vec![0x48, 0x3b, 0x05, 0x02, 0x00, 0x00, 0x00, 0x0f, 0x0b];
    code.extend_from_slice(&POOL);
    assert_eq!(kinds(&[("pool", &code)]), []);
}

#[test]
fn octets_non_lus_restent_decodes() {
    // Les mêmes octets, que rien ne lit : décodés comme du code, refusés.
    let mut code = vec![0x48, 0x3b, 0x04, 0x24, 0x90, 0x90, 0x90, 0x0f, 0x0b];
    code.extend_from_slice(&POOL);
    assert_eq!(kinds(&[("pool", &code)]), [("pool".to_string(), Kind::X87)]);
}
