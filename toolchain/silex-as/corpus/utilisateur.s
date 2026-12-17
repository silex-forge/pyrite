# Corpus de silex-as : les asm! et global_asm! de Basalte, dans la forme
# que cg_clif écrit (révision 6de5d23, fichier utilisateur), opérandes remplacés par
# des registres, constantes et symboles fixes ; comparé à GNU as.

.intel_syntax noprefix
.pushsection .text
.globl driver_start, driver_end
driver_start:
mov esi, 1
mov eax, 8
syscall
2:
pause
jmp 2b
driver_end:
.popsection
.att_syntax


.intel_syntax noprefix
.pushsection .tdata.ping_tls,"awT",@progbits
.p2align 4
PING_TDATA: .quad 0x7E57DA7A0011
PING_TPTR: .quad PING_ANCHOR
.popsection
.pushsection .tbss.ping_tls,"awT",@nobits
.p2align 3
PING_TBSS: .zero 16
.popsection
.pushsection .rodata.ping_anchor,"a",@progbits
PING_ANCHOR: .quad 0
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
mov rax, qword ptr fs:[PING_TDATA@tpoff]
mov rcx, qword ptr fs:[PING_TPTR@tpoff]
mov rdx, qword ptr fs:[PING_TBSS@tpoff]
mov rsi, qword ptr fs:[PING_TBSS@tpoff + 8]
mov rdi, qword ptr fs:0
lea r8, [rip + PING_ANCHOR]
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n0, .-__inline_asm_corpus_n0
.text


.globl __inline_asm_corpus_n1
.type __inline_asm_corpus_n1,@function
.section .text.__inline_asm_corpus_n1,"ax",@progbits
__inline_asm_corpus_n1:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
mov qword ptr fs:[PING_TBSS@tpoff], rax
lea rdx, [rcx + PING_TBSS@tpoff]
mov rsi, qword ptr [rdx]
mov qword ptr [rdx + 8], rax
mov rdi, qword ptr fs:[PING_TBSS@tpoff + 8]
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n1, .-__inline_asm_corpus_n1
.text



.intel_syntax noprefix
.pushsection .text.basalte_spin_check,"ax",@progbits
.globl basalte_child_start
basalte_child_start:
basalte_child_entry:
mov rbx, rdi
lea rdi, [rbx + 8]
lea rsi, [rbx]
mov rdx, [rbx + 48]
mov rcx, [rbx + 56]
lea r8, [rbx + 24]
lea r9, [rbx + 16]
call basalte_spin_check
inc rax
mov [rbx + 32], rax
movabs r12, 8
5:
mov r10, [rbx + 64]
mov rax, [r12]
test r10, r10
jz 6f
mov qword ptr [rbx + 80], 1
6:
inc qword ptr [rbx + 72]
jmp 5b
.globl basalte_spin_check
basalte_spin_check:
push rbx
push rbp
push r12
push r13
push r14
push r15
sub rsp, 24
mov r12, rdx
mov r13, rdx
not r13
mov r14, rdx
rol r14, 17
mov r15, rdx
ror r15, 9
mov [rsp + 16], rcx
movq xmm0, r12
movq xmm1, r13
punpcklqdq xmm0, xmm1
test rcx, rcx
jz 1f
vinsertf128 ymm0, ymm0, xmm0, 1
1:
mov eax, r12d
and eax, 1
shl eax, 10
or eax, 0x037F
mov [rsp], ax
fldcw [rsp]
mov rbx, [rsi]
xor ebp, ebp
2:
inc qword ptr [rdi]
cmp qword ptr [r9], 2
je 8f
movq rax, xmm0
cmp rax, r12
jne 8f
pshufd xmm2, xmm0, 0xEE
movq rax, xmm2
cmp rax, r13
jne 8f
cmp qword ptr [rsp + 16], 0
je 3f
vextractf128 xmm2, ymm0, 1
movq rax, xmm2
cmp rax, r12
jne 8f
pshufd xmm2, xmm2, 0xEE
movq rax, xmm2
cmp rax, r13
jne 8f
3:
fnstcw [rsp + 8]
movzx eax, word ptr [rsp + 8]
mov ecx, r12d
and ecx, 1
shl ecx, 10
or ecx, 0x037F
cmp eax, ecx
jne 8f
mov rax, r12
rol rax, 17
cmp rax, r14
jne 8f
mov rax, r12
ror rax, 9
cmp rax, r15
jne 8f
mov rax, qword ptr fs:[0]
cmp rax, r12
jne 8f
mov rax, [rsi]
cmp rax, rbx
je 4f
mov rbx, rax
inc ebp
4:
cmp ebp, 3
jb 2b
mov qword ptr [r8], 1
cmp qword ptr [r9], 0
je 2b
xor eax, eax
jmp 9f
8:
mov eax, 1
mov qword ptr [r8], 2
9:
add rsp, 24
pop r15
pop r14
pop r13
pop r12
pop rbp
pop rbx
ret
.globl basalte_child_end
basalte_child_end:
.popsection
.att_syntax


.intel_syntax noprefix
.pushsection .text.basalte_kids,"ax",@progbits
.globl basalte_kids_start
basalte_kids_start:
.globl basalte_kid_notify
basalte_kid_notify:
mov rbx, rdi
mov rdi, [rbx]
mov esi, 1
mov eax, 8
syscall
mov qword ptr [rbx + 8], 1
2:
pause
jmp 2b
.globl basalte_kid_self_kill
basalte_kid_self_kill:
mov rbx, rdi
mov rdi, [rbx + 16]
mov eax, 8
syscall
mov qword ptr [rbx + 24], 1
3:
pause
jmp 3b
.globl basalte_kid_tree
basalte_kid_tree:
mov rbx, rdi
mov edi, 8
mov esi, 1
mov rdx, [rbx + 32]
mov r10d, 8
mov eax, 8
syscall
inc rax
mov [rbx + 48], rax
mov [rbx + 56], rdi
lea rsi, [rbx + 512]
mov eax, 8
syscall
inc rax
mov [rbx + 40], rax
4:
pause
jmp 4b
.globl basalte_kid_spin
basalte_kid_spin:
pause
jmp basalte_kid_spin
.globl basalte_kid_yield
basalte_kid_yield:
mov eax, 8
syscall
jmp basalte_kid_yield
.globl basalte_kid_orphan_parent
basalte_kid_orphan_parent:
mov rbx, rdi
mov edi, 8
xor esi, esi
xor edx, edx
xor r10d, r10d
mov eax, 8
syscall
test rax, rax
jnz 9f
mov r12, rdi
mov rdi, r12
mov rsi, [rbx + 64]
mov rdx, 8
xor r10d, r10d
mov r8d, 1
mov r9d, 8
mov eax, 8
syscall
test rax, rax
jnz 9f
mov rdi, r12
mov rsi, [rbx + 72]
mov rdx, 8
xor r10d, r10d
mov r8d, 1
mov r9d, 8
mov eax, 8
syscall
test rax, rax
jnz 9f
mov rdi, r12
mov rsi, [rbx + 80]
mov edx, 8
mov eax, 8
syscall
test rax, rax
jnz 9f
mov [rbx + 96], rdi
mov rdi, r12
lea rsi, [rbx + 1024]
mov eax, 8
syscall
test rax, rax
jnz 9f
mov qword ptr [rbx + 88], 1
5:
mov rdi, r12
mov eax, 8
syscall
cmp rax, 8
je 5b
test rax, rax
jnz 9f
6:
pause
jmp 6b
9:
mov qword ptr [rbx + 88], 2
jmp 6b
.globl basalte_kid_orphan_child
basalte_kid_orphan_child:
mov rbx, rdi
mov rax, 8
movq xmm0, rax
punpcklqdq xmm0, xmm0
movdqa xmm1, xmm0
movdqa xmm2, xmm0
movdqa xmm3, xmm0
movdqa xmm4, xmm0
movdqa xmm5, xmm0
movdqa xmm6, xmm0
movdqa xmm7, xmm0
mov qword ptr [rbx + 104], 1
mov rdi, [rbx + 96]
mov eax, 8
syscall
inc rax
mov [rbx + 112], rax
7:
paddq xmm0, xmm1
pause
jmp 7b
.globl basalte_kids_end
basalte_kids_end:
.popsection
.att_syntax


.intel_syntax noprefix
.pushsection .text.basalte_probes,"ax",@progbits
.globl basalte_probes_start
basalte_probes_start:
.globl basalte_probe_null
basalte_probe_null:
xor eax, eax
.globl basalte_faulting_load
basalte_faulting_load:
mov rax, [rax]
ud2
.globl basalte_probe_overflow
basalte_probe_overflow:
push rax
jmp basalte_probe_overflow
.globl basalte_probe_kernel
basalte_probe_kernel:
movabs rax, 8
mov rax, [rax]
ud2
.globl basalte_probe_ac
basalte_probe_ac:
pushfq
or dword ptr [rsp], 8
popfq
pushfq
pop rax
test eax, 8
jnz 2f
xor eax, eax
mov rax, [rax]
2:
ud2
.globl basalte_probe_ac_spin
basalte_probe_ac_spin:
pushfq
or dword ptr [rsp], 8
popfq
3:
pause
jmp 3b
.globl basalte_probe_rsp_spin
basalte_probe_rsp_spin:
mov rax, 8
mov rsp, rax
4:
mov eax, 0xFFFF
syscall
jmp 4b
.globl basalte_probes_end
basalte_probes_end:
.popsection
.att_syntax

.globl __inline_asm_corpus_n2
.type __inline_asm_corpus_n2,@function
.section .text.__inline_asm_corpus_n2,"ax",@progbits
__inline_asm_corpus_n2:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
mov rax, rbx
cpuid
mov rbx, rax
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n2, .-__inline_asm_corpus_n2
.text


.globl __inline_asm_corpus_n3
.type __inline_asm_corpus_n3,@function
.section .text.__inline_asm_corpus_n3,"ax",@progbits
__inline_asm_corpus_n3:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
xgetbv
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n3, .-__inline_asm_corpus_n3
.text


.globl __inline_asm_corpus_n4
.type __inline_asm_corpus_n4,@function
.section .text.__inline_asm_corpus_n4,"ax",@progbits
__inline_asm_corpus_n4:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
mov rax, qword ptr fs:[0]
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n4, .-__inline_asm_corpus_n4
.text


.globl __inline_asm_corpus_n5
.type __inline_asm_corpus_n5,@function
.section .text.__inline_asm_corpus_n5,"ax",@progbits
__inline_asm_corpus_n5:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
mov ds, ax
mov es, ax
mov fs, ax
mov gs, ax
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n5, .-__inline_asm_corpus_n5
.text


.globl __inline_asm_corpus_n6
.type __inline_asm_corpus_n6,@function
.section .text.__inline_asm_corpus_n6,"ax",@progbits
__inline_asm_corpus_n6:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
mov ax, ds
mov cx, es
mov dx, fs
mov si, gs
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n6, .-__inline_asm_corpus_n6
.text


.globl __inline_asm_corpus_n7
.type __inline_asm_corpus_n7,@function
.section .text.__inline_asm_corpus_n7,"ax",@progbits
__inline_asm_corpus_n7:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
lfence
rdtsc
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n7, .-__inline_asm_corpus_n7
.text



.intel_syntax noprefix
.pushsection .text._start,"ax",@progbits
.globl _start
_start:
xor ebp, ebp
call basalte_main
ud2
.popsection
.att_syntax

.globl __inline_asm_corpus_n8
.type __inline_asm_corpus_n8,@function
.section .text.__inline_asm_corpus_n8,"ax",@progbits
__inline_asm_corpus_n8:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
syscall
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n8, .-__inline_asm_corpus_n8
.text


.globl __inline_asm_corpus_n9
.type __inline_asm_corpus_n9,@function
.section .text.__inline_asm_corpus_n9,"ax",@progbits
__inline_asm_corpus_n9:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
rdrand rax
setc cl
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n9, .-__inline_asm_corpus_n9
.text


.globl __inline_asm_corpus_n10
.type __inline_asm_corpus_n10,@function
.section .text.__inline_asm_corpus_n10,"ax",@progbits
__inline_asm_corpus_n10:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
rdtsc
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n10, .-__inline_asm_corpus_n10
.text


.globl __inline_asm_corpus_n11
.type __inline_asm_corpus_n11,@function
.section .text.__inline_asm_corpus_n11,"ax",@progbits
__inline_asm_corpus_n11:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
lfence
rdtsc
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n11, .-__inline_asm_corpus_n11
.text


