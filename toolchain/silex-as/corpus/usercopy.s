# Corpus de silex-as : les asm! et global_asm! de Basalte, dans la forme
# que cg_clif écrit (révision 6de5d23, fichier usercopy), opérandes remplacés par
# des registres, constantes et symboles fixes ; comparé à GNU as.

.intel_syntax noprefix
.pushsection .text.basalte_usercopy,"ax",@progbits
.p2align 4
.globl basalte_copy_user
.hidden basalte_copy_user
basalte_copy_user:
mov rcx, rdx
stac
lfence
basalte_copy_user_fault:
rep movsb
clac
xor eax, eax
ret
basalte_copy_user_fixup:
clac
mov rax, rcx
ret
.p2align 4
.globl basalte_read_user_without_stac
.hidden basalte_read_user_without_stac
basalte_read_user_without_stac:
xor edx, edx
basalte_read_user_without_stac_fault:
mov rax, qword ptr [rdi]
ret
basalte_read_user_without_stac_fixup:
xor eax, eax
mov edx, 1
ret
.popsection
.pushsection .rodata.basalte_usercopy,"a",@progbits
.p2align 3
.globl basalte_extable
.hidden basalte_extable
basalte_extable:
.quad basalte_copy_user_fault, basalte_copy_user_fixup
.quad basalte_read_user_without_stac_fault, basalte_read_user_without_stac_fixup
.popsection
.att_syntax

.globl __inline_asm_corpus_n0
.type __inline_asm_corpus_n0,@function
.section .text.__inline_asm_corpus_n0,"ax",@progbits
__inline_asm_corpus_n0:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
cmp rax, rcx
sbb rdx, rdx
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n0, .-__inline_asm_corpus_n0
.text


