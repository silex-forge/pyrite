# Cas variés, écrits à la main dans la forme que Cranelift donne aux
# blocs `asm!` et `global_asm!` (syntaxe Intel), pour ce que le noyau
# n'emploie pas : relocations de toutes sortes, données, sections.

.intel_syntax noprefix
.section .text.divers,"ax",@progbits
.globl divers_global
.type divers_global,@function
divers_global:
    lea rax, [rip + donnee_locale]
    lea rax, [rip + donnee_globale]
    mov rax, qword ptr [rip + externe]
    mov dword ptr [rip + donnee_locale + 4], 7
    call externe
    call divers_global
    call local_meme_section
    call externe@PLT
    jmp divers_global
    jne local_meme_section
    jmp externe
    je 1f
    nop
1:  mov eax, offset donnee_globale
    mov rax, offset donnee_locale
    movabs rax, offset externe
    movabs rax, 0x123456789abcdef
    push 5
    push 0x1000
    imul rax, rbx, 12
    imul eax, dword ptr [rbp - 8], 1000
    cmovne rax, rcx
    setc al
    sete byte ptr [rdi]
    movzx eax, byte ptr [rsi + 1]
    movsx rax, word ptr [rsi + rcx*2 + 0x10]
    movsxd rax, dword ptr [rdi]
    lock cmpxchg qword ptr [rdi], rcx
    lock xadd dword ptr [rsi], eax
    xchg rax, rbx
    rep stosq
    repne scasb
    movsb
    test byte ptr [rdi + 0x7f], 1
    test rax, rax
    sar rax, 3
    shr ecx, cl
    rol rdx, 1
    bt rax, 5
    bswap rax
    neg rdx
    not qword ptr [rsp]
    div rcx
    idiv qword ptr [rsp + 8]
    mul rdx
    cqo
    cdqe
    movaps xmm0, xmmword ptr [rsp]
    movups xmmword ptr [rdi], xmm1
    pxor xmm2, xmm2
    movd eax, xmm0
    movq rax, xmm1
    movq xmm0, qword ptr [rax]
    addsd xmm0, qword ptr [rip + donnee_locale]
    cvtsi2sd xmm1, rax
    vmovdqu ymm0, ymmword ptr [rdi]
    vpxor ymm1, ymm1, ymm1
    rdtsc
    rdtscp
    cpuid
    pause
    mfence
    sfence
    int3
    ud2
    ret 8
local_meme_section:
    jmp 2f
    .rept 3
    nop
    .endr
2:  jmp 1b
    .irp r, rbx, r12, r13
    push \r
    .endr
    .p2align 4
    ret
    .byte 1
    .p2align 3
    ret
    .p2align 5, 0xcc
    ret
.size divers_global, .-divers_global
.att_syntax

.intel_syntax noprefix
.section .data.divers,"aw",@progbits
.p2align 3
.globl donnee_globale
.type donnee_globale,@object
donnee_globale:
    .quad divers_global, externe + 16, donnee_locale - 8
    .long externe - ., local_meme_section - divers_global
    .short 0x1234, -1
    .byte 1, 2, 0xff
    .ascii "abc\n"
    .asciz "fin\t\"x\""
    .zero 5
.size donnee_globale, .-donnee_globale
donnee_locale:
    .4byte 0
    .8byte 0x1122334455667788
.set CONSTANTE, 3 << 4
cinquante = 50
    .byte CONSTANTE, cinquante
.section .bss.divers,"aw",@nobits
.p2align 4
tampon:
    .zero 64
.section .rodata.divers,"a",@progbits
    .quad tampon
.text
.att_syntax
