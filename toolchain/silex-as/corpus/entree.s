# Corpus de silex-as : les asm! et global_asm! de Basalte, dans la forme
# que cg_clif écrit (révision 6de5d23, fichier entree), opérandes remplacés par
# des registres, constantes et symboles fixes ; comparé à GNU as.

.intel_syntax noprefix
.pushsection .entry.text,"ax",@progbits
.p2align 12
.macro basalte_scrub
xor eax, eax
xor ebx, ebx
xor ecx, ecx
xor edx, edx
xor esi, esi
xor ebp, ebp
xor r8d, r8d
xor r9d, r9d
xor r10d, r10d
xor r11d, r11d
xor r12d, r12d
xor r13d, r13d
xor r14d, r14d
xor r15d, r15d
.endm
.macro basalte_scrub_check
.if 8
or rax, rbx
or rax, rcx
or rax, rdx
or rax, rsi
or rax, rbp
or rax, r8
or rax, r9
or rax, r10
or rax, r11
or rax, r12
or rax, r13
or rax, r14
or rax, r15
jnz basalte_entry_dirty
pushfq
pop rax
test eax, 8
jnz basalte_entry_ac
xor eax, eax
.endif
.endm
.macro basalte_clear_bhb
mov ecx, 5
call 7f
jmp 9f
.p2align 6
7:
call 8f
ret
.p2align 6
8:
mov eax, 5
6:
jmp 10f
nop
10:
sub eax, 1
jnz 6b
sub ecx, 1
jnz 7b
ret
9:
lfence
.endm
.macro basalte_trap_entry hi, lo
.p2align 4
basalte_trap_entry_\hi\()_\lo:
.if ((\hi*16+\lo) == 8) || ((\hi*16+\lo) == 8) || ((\hi*16+\lo) == 8) || ((\hi*16+\lo) == 8) || ((\hi*16+\lo) == 8) || ((\hi*16+\lo) == 8) || ((\hi*16+\lo) == 8) || ((\hi*16+\lo) == 8) || ((\hi*16+\lo) == 8) || ((\hi*16+\lo) == 8)
.if ((\hi*16+\lo) >= 16)
test spl, 8
jz 1f
push 0
1:
.endif
.else
push 0
.endif
push (\hi*16+\lo)
.if ((\hi*16+\lo) == 2) || ((\hi*16+\lo) == 8) || ((\hi*16+\lo) == 18)
jmp basalte_trap_ist
.else
jmp basalte_trap_common
.endif
.endm
.irp hi, 0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15
.irp lo, 0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15
basalte_trap_entry \hi, \lo
.endr
.endr
.p2align 4
basalte_trap_common:
clac
cmp word ptr [rsp + 24], 8
je 2f
lfence
push rax
push rbx
push rcx
push rdx
push rsi
push rdi
push rbp
push r8
push r9
push r10
push r11
push r12
push r13
push r14
push r15
mov rdi, rsp
basalte_scrub
basalte_scrub_check
cld
call kernel_trap
pop r15
pop r14
pop r13
pop r12
pop r11
pop r10
pop r9
pop r8
pop rbp
pop rdi
pop rsi
pop rdx
pop rcx
pop rbx
pop rax
add rsp, 16
iretq
2:
swapgs
lfence
push rax
cmp qword ptr [8 + 8], 0
je 3f
mov rax, qword ptr gs:[8]
mov cr3, rax
3:
mov rax, rsp
mov rsp, qword ptr gs:[8]
push qword ptr [rax + 56]
push qword ptr [rax + 48]
push qword ptr [rax + 40]
push qword ptr [rax + 32]
push qword ptr [rax + 24]
push qword ptr [rax + 16]
push qword ptr [rax + 8]
push qword ptr [rax]
push rbx
push rcx
push rdx
push rsi
push rdi
push rbp
push r8
push r9
push r10
push r11
push r12
push r13
push r14
push r15
jmp basalte_user_entered
.p2align 4
.globl basalte_syscall_entry
basalte_syscall_entry:
swapgs
mov qword ptr gs:[8], rsp
cmp qword ptr [8 + 8], 0
je 4f
mov rsp, qword ptr gs:[8]
mov cr3, rsp
4:
mov rsp, qword ptr gs:[8]
push 8
push qword ptr gs:[8]
push r11
push 8
push rcx
push 0
push 8
push rax
push rbx
push rcx
push rdx
push rsi
push rdi
push rbp
push r8
push r9
push r10
push r11
push r12
push r13
push r14
push r15
mov rdi, rsp
basalte_scrub
mov rsp, qword ptr gs:[8]
jmp basalte_user_frame_saved
.p2align 4
basalte_user_entered:
mov rdi, rsp
basalte_scrub
mov rsp, qword ptr gs:[8]
basalte_user_frame_saved:
cmp qword ptr [8 + 8], 0
je 11f
mov ecx, 8
mov eax, dword ptr [8 + 8]
xor edx, edx
wrmsr
11:
cmp qword ptr [8 + 8], 0
je 12f
mov ecx, 8
mov eax, 1
xor edx, edx
wrmsr
12:
xor eax, eax
xor ecx, ecx
xor edx, edx
cmp qword ptr [8 + 8], 0
je 5f
basalte_clear_bhb
5:
basalte_scrub_check
cld
call user_trap
ud2
.p2align 4
.globl basalte_exit_to_user
basalte_exit_to_user:
cmp qword ptr [8 + 8], 0
je 13f
mov ecx, 8
mov eax, dword ptr [8 + 8]
xor edx, edx
wrmsr
13:
mov rsp, rdi
cmp qword ptr [rsp + 120], 8
jne 14f
mov rcx, qword ptr [rsp + 136]
mov r11, 8
cmp rcx, r11
jae 14f
pop r15
pop r14
pop r13
pop r12
add rsp, 8
pop r10
pop r9
pop r8
pop rbp
pop rdi
pop rsi
pop rdx
add rsp, 8
pop rbx
mov rcx, qword ptr [rsp + 24]
mov r11, qword ptr [rsp + 40]
and r11, 8
or r11, 8
mov rax, qword ptr [rsp + 48]
mov qword ptr gs:[8], rax
mov rax, qword ptr [rsp]
mov qword ptr gs:[8], rax
cmp qword ptr [8 + 8], 0
je 15f
mov rax, qword ptr gs:[8]
mov cr3, rax
15:
mov rax, qword ptr gs:[8]
mov rsp, qword ptr gs:[8]
swapgs
cmp qword ptr [8 + 8], 0
je 16f
verw word ptr [8 + 8]
16:
sysretq
14:
pop r15
pop r14
pop r13
pop r12
pop r11
pop r10
pop r9
pop r8
pop rbp
pop rdi
pop rsi
pop rdx
pop rcx
pop rbx
mov rax, rsp
mov rsp, qword ptr gs:[8]
push 8
push qword ptr [rax + 48]
mov rcx, qword ptr [rax + 40]
and rcx, 8
or rcx, 8
push rcx
push 8
push qword ptr [rax + 24]
mov rcx, qword ptr [rax - 16]
push qword ptr [rax]
cmp qword ptr [8 + 8], 0
je 17f
mov rax, qword ptr gs:[8]
mov cr3, rax
17:
pop rax
swapgs
cmp qword ptr [8 + 8], 0
je 18f
verw word ptr [8 + 8]
18:
iretq
.p2align 4
basalte_trap_ist:
clac
push rax
push rbx
push rcx
push rdx
push rsi
push rdi
push rbp
push r8
push r9
push r10
push r11
push r12
push r13
push r14
push r15
mov rax, cr3
push rax
sub rsp, 8
cmp qword ptr [8 + 8], 0
je 19f
test rax, 0x1000
jz 19f
and rax, 8
or rax, qword ptr [8 + 8]
mov cr3, rax
19:
lea rdi, [rsp + 16]
cmp qword ptr [8 + 8], 0
je 22f
mov ecx, 8
rdmsr
mov dword ptr [rsp], eax
mov dword ptr [rsp + 4], edx
mov eax, dword ptr [8 + 8]
xor edx, edx
wrmsr
22:
test byte ptr [rdi + 8], 3
jz 23f
lfence
cmp qword ptr [8 + 8], 0
je 25f
mov ecx, 8
mov eax, 1
xor edx, edx
wrmsr
25:
cmp qword ptr [8 + 8], 0
je 23f
basalte_clear_bhb
23:
basalte_scrub
basalte_scrub_check
cld
call ist_trap
cmp qword ptr [8 + 8], 0
je 24f
mov ecx, 8
mov eax, dword ptr [rsp]
mov edx, dword ptr [rsp + 4]
wrmsr
24:
add rsp, 8
pop rax
cmp qword ptr [8 + 8], 0
je 20f
test rax, 0x1000
jz 20f
or rax, qword ptr [8 + 8]
mov cr3, rax
20:
pop r15
pop r14
pop r13
pop r12
pop r11
pop r10
pop r9
pop r8
pop rbp
pop rdi
pop rsi
pop rdx
pop rcx
pop rbx
pop rax
add rsp, 16
test byte ptr [rsp + 8], 3
jz 21f
cmp qword ptr [8 + 8], 0
je 21f
verw word ptr [8 + 8]
21:
iretq
basalte_entry_dirty:
call entry_dirty
ud2
basalte_entry_ac:
call entry_ac
ud2
.popsection
.pushsection .rodata.basalte_trap,"a",@progbits
.p2align 3
.globl basalte_trap_entries
.hidden basalte_trap_entries
basalte_trap_entries:
.irp hi, 0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15
.irp lo, 0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15
.quad basalte_trap_entry_\hi\()_\lo
.endr
.endr
.popsection
.att_syntax


.intel_syntax noprefix
.pushsection .text.basalte_run_user,"ax",@progbits
.p2align 4
.globl basalte_run_user
.hidden basalte_run_user
basalte_run_user:
mov qword ptr [rsi], rbx
mov qword ptr [rsi + 8], rbp
mov qword ptr [rsi + 16], r12
mov qword ptr [rsi + 24], r13
mov qword ptr [rsi + 32], r14
mov qword ptr [rsi + 40], r15
mov qword ptr [rsi + 48], rsp
pushfq
pop qword ptr [rsi + 56]
cli
lea rax, [rsp - 256]
and rax, -16
mov qword ptr gs:[8], rax
jmp basalte_exit_to_user
.p2align 4
.globl basalte_return_to_kernel
.hidden basalte_return_to_kernel
basalte_return_to_kernel:
mov rbx, qword ptr [rdi]
mov rbp, qword ptr [rdi + 8]
mov r12, qword ptr [rdi + 16]
mov r13, qword ptr [rdi + 24]
mov r14, qword ptr [rdi + 32]
mov r15, qword ptr [rdi + 40]
mov rsp, qword ptr [rdi + 48]
push qword ptr [rdi + 56]
popfq
mov rax, rsi
ret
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
mov eax, 16
2:
call 3f
int3
3:
call 4f
int3
4:
add rsp, 16
dec eax
jnz 2b
lfence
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
mov rax, qword ptr gs:[8]
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n1, .-__inline_asm_corpus_n1
.text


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
invpcid rax, [rcx]
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n2, .-__inline_asm_corpus_n2
.text


