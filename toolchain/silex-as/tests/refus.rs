//! Ce que `silex-as` ne connaît pas est refusé, la ligne nommée.

fn refuse(text: &str, expected: &str) {
    match silex_as::assemble(text) {
        Ok(_) => panic!("accepté : {text}"),
        Err(e) => assert!(e.contains(expected), "« {e} » sans « {expected} »"),
    }
}

#[test]
fn refus_explicites() {
    refuse(".att_syntax\nmovq %rax, %rbx\n", "AT&T");
    refuse(
        ".intel_syntax noprefix\n.code16\nlea eax, [rip]\n",
        "opérandes invalides",
    );
    refuse(
        ".intel_syntax noprefix\nnop\nnop\n.org 1\n",
        "`.org` en arrière",
    );
    refuse(".intel_syntax noprefix\n.org ailleurs\n", "`.org` attend");
    refuse(
        ".intel_syntax noprefix\n.cfi_startproc\n",
        "directive `.cfi_startproc`",
    );
    refuse(".intel_syntax noprefix\nnop\nfrob rax\n", "ligne 3");
    refuse(".intel_syntax noprefix\njmp 1f\n", "1f");
    refuse(".intel_syntax noprefix\n.if 1\nnop\n", ".endif");
    refuse(
        ".intel_syntax noprefix\nmov al, 0x1ff\n",
        "opérandes invalides",
    );
    refuse(".intel_syntax noprefix\na:\na:\n", "déjà défini");
    refuse(".intel_syntax noprefix\n.pushsection .x\n", ".popsection");
    refuse(
        ".intel_syntax noprefix\nlea rax, [rip + x@GOTPCREL]\n",
        "@GOTPCREL",
    );
    refuse(".intel_syntax prefix\n", "noprefix");
    refuse(
        ".intel_syntax noprefix\n.section .x,\"axG\",@progbits,g,comdat\n",
        "G",
    );
}
