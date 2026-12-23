//! `cadres` : la place que chaque fonction réserve sur la pile.

use object::write::{Object, Symbol, SymbolSection};
use object::{Architecture, BinaryFormat, Endianness, SymbolFlags, SymbolKind, SymbolScope};
use pyrite_controle::frames::frames;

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

#[test]
fn cadres_tries_du_plus_grand() {
    // push rbp ; mov rbp, rsp ; sub rsp, 0x7d30 ; … ; ret (le `push`
    // compte : 8 octets de plus)
    let grand = [
        0x55, 0x48, 0x89, 0xe5, 0x48, 0x81, 0xec, 0x30, 0x7d, 0x00, 0x00, 0xc3,
    ];
    // sub rsp, 0x18 (imm8) ; ret
    let petit = [0x48, 0x83, 0xec, 0x18, 0xc3];
    // ret seul : aucun cadre
    let nul = [0xc3];
    let found = frames(&elf(&[("petit", &petit), ("grand", &grand), ("nul", &nul)])).unwrap();
    let pairs: Vec<_> = found.iter().map(|f| (f.symbol.as_str(), f.bytes)).collect();
    assert_eq!(pairs, [("grand", 0x7d38), ("petit", 0x18)]);
}

#[test]
fn sub_rsp_loin_du_debut_ignore() {
    // Le cadre est réservé dans le prologue : un `sub rsp` après un saut
    // n'en est pas un (16 instructions au plus, avant tout saut).
    let code = [0xeb, 0x00, 0x48, 0x83, 0xec, 0x18, 0xc3];
    assert!(frames(&elf(&[("apres_saut", &code)])).unwrap().is_empty());
}

#[test]
fn sondes_de_pile_comptees_une_fois() {
    // Cranelift : push rbp ; mov rbp, rsp ; deux pages sondées
    // (sub rsp, 0x1000 ; mov dword [rsp], 0), rendues (add rsp, 0x2000),
    // puis sub rsp, 0x2260.
    let mut clif = vec![0x55, 0x48, 0x89, 0xe5];
    for _ in 0..2 {
        clif.extend_from_slice(&[0x48, 0x81, 0xec, 0x00, 0x10, 0x00, 0x00]);
        clif.extend_from_slice(&[0xc7, 0x04, 0x24, 0x00, 0x00, 0x00, 0x00]);
    }
    clif.extend_from_slice(&[0x48, 0x81, 0xc4, 0x00, 0x20, 0x00, 0x00]);
    clif.extend_from_slice(&[0x48, 0x81, 0xec, 0x60, 0x22, 0x00, 0x00, 0xc3]);
    // LLVM : sub rsp, 0x1000 ; mov qword [rsp], 0 ; sub rsp, 0x8d8.
    let mut llvm = vec![0x48, 0x81, 0xec, 0x00, 0x10, 0x00, 0x00];
    llvm.extend_from_slice(&[0x48, 0xc7, 0x04, 0x24, 0x00, 0x00, 0x00, 0x00]);
    llvm.extend_from_slice(&[0x48, 0x81, 0xec, 0xd8, 0x08, 0x00, 0x00, 0xc3]);
    let found = frames(&elf(&[("clif", &clif), ("llvm", &llvm)])).unwrap();
    let pairs: Vec<_> = found.iter().map(|f| (f.symbol.as_str(), f.bytes)).collect();
    assert_eq!(pairs, [("clif", 0x2268), ("llvm", 0x18d8)]);
}

#[test]
fn boucle_de_sondes_comptee_une_fois() {
    // Cranelift au-delà de quelques pages : push rbp ; mov rbp, rsp ;
    // mov r11, rsp ; sub r11, 0x6000 ; boucle : sub rsp, 0x1000 ;
    // mov dword [rsp], 0 ; cmp r11, rsp ; jne boucle ; add rsp, 0x6000 ;
    // puis sub rsp, 0x51a0 : cadre de 0x51a8 octets (rbp compris).
    let mut code = vec![0x55, 0x48, 0x89, 0xe5, 0x49, 0x89, 0xe3];
    code.extend_from_slice(&[0x49, 0x81, 0xeb, 0x00, 0x60, 0x00, 0x00]);
    code.extend_from_slice(&[0x48, 0x81, 0xec, 0x00, 0x10, 0x00, 0x00]);
    code.extend_from_slice(&[0xc7, 0x04, 0x24, 0x00, 0x00, 0x00, 0x00]);
    code.extend_from_slice(&[0x49, 0x39, 0xe3, 0x75, 0xed]);
    code.extend_from_slice(&[0x48, 0x81, 0xc4, 0x00, 0x60, 0x00, 0x00]);
    code.extend_from_slice(&[0x48, 0x81, 0xec, 0xa0, 0x51, 0x00, 0x00, 0xc3]);
    let found = frames(&elf(&[("boucle", &code)])).unwrap();
    let pairs: Vec<_> = found.iter().map(|f| (f.symbol.as_str(), f.bytes)).collect();
    assert_eq!(pairs, [("boucle", 0x51a8)]);
}

#[test]
fn sub_depuis_la_memoire_sans_panique() {
    // push rbp ; sub rax, [rip + 0] ; sub rsp, 0x20 ; ret : le `sub` lu en
    // mémoire n'est pas une borne de sondes.
    let code = [
        0x55, 0x48, 0x2b, 0x05, 0x00, 0x00, 0x00, 0x00, 0x48, 0x83, 0xec, 0x20, 0xc3,
    ];
    let found = frames(&elf(&[("memoire", &code)])).unwrap();
    let pairs: Vec<_> = found.iter().map(|f| (f.symbol.as_str(), f.bytes)).collect();
    assert_eq!(pairs, [("memoire", 0x28)]);
}
