# Corpus de silex-as : les asm! et global_asm! de Basalte, dans la forme
# que cg_clif écrit (révision 6de5d23, fichier noyau), opérandes remplacés par
# des registres, constantes et symboles fixes ; comparé à GNU as.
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
mfence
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
verw word ptr [rax]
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
mov rax, cr3
mov cr3, rax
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
mov ax, ds
mov cx, es
mov dx, fs
mov si, gs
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
mov ds, ax
mov es, ax
mov fs, ax
mov gs, ax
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
xsaveopt64 [rax]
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
xsave64 [rax]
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
xrstor64 [rax]
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n7, .-__inline_asm_corpus_n7
.text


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
movq rax, xmm0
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
pushfq
pop rax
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
cli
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
sti
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n11, .-__inline_asm_corpus_n11
.text


.globl __inline_asm_corpus_n12
.type __inline_asm_corpus_n12,@function
.section .text.__inline_asm_corpus_n12,"ax",@progbits
__inline_asm_corpus_n12:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
sti
hlt
cli
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n12, .-__inline_asm_corpus_n12
.text


.globl __inline_asm_corpus_n13
.type __inline_asm_corpus_n13,@function
.section .text.__inline_asm_corpus_n13,"ax",@progbits
__inline_asm_corpus_n13:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
sti
nop
cli
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n13, .-__inline_asm_corpus_n13
.text


.globl __inline_asm_corpus_n14
.type __inline_asm_corpus_n14,@function
.section .text.__inline_asm_corpus_n14,"ax",@progbits
__inline_asm_corpus_n14:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
nop
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n14, .-__inline_asm_corpus_n14
.text


.globl __inline_asm_corpus_n15
.type __inline_asm_corpus_n15,@function
.section .text.__inline_asm_corpus_n15,"ax",@progbits
__inline_asm_corpus_n15:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
rdmsr
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n15, .-__inline_asm_corpus_n15
.text


.globl __inline_asm_corpus_n16
.type __inline_asm_corpus_n16,@function
.section .text.__inline_asm_corpus_n16,"ax",@progbits
__inline_asm_corpus_n16:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
wrmsr
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n16, .-__inline_asm_corpus_n16
.text


.globl __inline_asm_corpus_n17
.type __inline_asm_corpus_n17,@function
.section .text.__inline_asm_corpus_n17,"ax",@progbits
__inline_asm_corpus_n17:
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
.size __inline_asm_corpus_n17, .-__inline_asm_corpus_n17
.text


.globl __inline_asm_corpus_n18
.type __inline_asm_corpus_n18,@function
.section .text.__inline_asm_corpus_n18,"ax",@progbits
__inline_asm_corpus_n18:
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
.size __inline_asm_corpus_n18, .-__inline_asm_corpus_n18
.text


.globl __inline_asm_corpus_n19
.type __inline_asm_corpus_n19,@function
.section .text.__inline_asm_corpus_n19,"ax",@progbits
__inline_asm_corpus_n19:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
wbinvd
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n19, .-__inline_asm_corpus_n19
.text


.globl __inline_asm_corpus_n20
.type __inline_asm_corpus_n20,@function
.section .text.__inline_asm_corpus_n20,"ax",@progbits
__inline_asm_corpus_n20:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
mov rax, cr0
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n20, .-__inline_asm_corpus_n20
.text


.globl __inline_asm_corpus_n21
.type __inline_asm_corpus_n21,@function
.section .text.__inline_asm_corpus_n21,"ax",@progbits
__inline_asm_corpus_n21:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
mov cr0, rax
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n21, .-__inline_asm_corpus_n21
.text


.globl __inline_asm_corpus_n22
.type __inline_asm_corpus_n22,@function
.section .text.__inline_asm_corpus_n22,"ax",@progbits
__inline_asm_corpus_n22:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
mov rax, cr3
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n22, .-__inline_asm_corpus_n22
.text


.globl __inline_asm_corpus_n23
.type __inline_asm_corpus_n23,@function
.section .text.__inline_asm_corpus_n23,"ax",@progbits
__inline_asm_corpus_n23:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
mov rax, cr4
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n23, .-__inline_asm_corpus_n23
.text


.globl __inline_asm_corpus_n24
.type __inline_asm_corpus_n24,@function
.section .text.__inline_asm_corpus_n24,"ax",@progbits
__inline_asm_corpus_n24:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
mov cr4, rax
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n24, .-__inline_asm_corpus_n24
.text


.globl __inline_asm_corpus_n25
.type __inline_asm_corpus_n25,@function
.section .text.__inline_asm_corpus_n25,"ax",@progbits
__inline_asm_corpus_n25:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
xsetbv
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n25, .-__inline_asm_corpus_n25
.text


.globl __inline_asm_corpus_n26
.type __inline_asm_corpus_n26,@function
.section .text.__inline_asm_corpus_n26,"ax",@progbits
__inline_asm_corpus_n26:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
mov rax, cr2
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n26, .-__inline_asm_corpus_n26
.text


.globl __inline_asm_corpus_n27
.type __inline_asm_corpus_n27,@function
.section .text.__inline_asm_corpus_n27,"ax",@progbits
__inline_asm_corpus_n27:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
hlt
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n27, .-__inline_asm_corpus_n27
.text


.globl __inline_asm_corpus_n28
.type __inline_asm_corpus_n28,@function
.section .text.__inline_asm_corpus_n28,"ax",@progbits
__inline_asm_corpus_n28:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
out dx, eax
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n28, .-__inline_asm_corpus_n28
.text


.globl __inline_asm_corpus_n29
.type __inline_asm_corpus_n29,@function
.section .text.__inline_asm_corpus_n29,"ax",@progbits
__inline_asm_corpus_n29:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
hlt
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n29, .-__inline_asm_corpus_n29
.text


.globl __inline_asm_corpus_n30
.type __inline_asm_corpus_n30,@function
.section .text.__inline_asm_corpus_n30,"ax",@progbits
__inline_asm_corpus_n30:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
fninit
ldmxcsr [rax]
xsave64 [rcx]
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n30, .-__inline_asm_corpus_n30
.text


.globl __inline_asm_corpus_n31
.type __inline_asm_corpus_n31,@function
.section .text.__inline_asm_corpus_n31,"ax",@progbits
__inline_asm_corpus_n31:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
in al, dx
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n31, .-__inline_asm_corpus_n31
.text


.globl __inline_asm_corpus_n32
.type __inline_asm_corpus_n32,@function
.section .text.__inline_asm_corpus_n32,"ax",@progbits
__inline_asm_corpus_n32:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
out dx, al
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n32, .-__inline_asm_corpus_n32
.text


.globl __inline_asm_corpus_n33
.type __inline_asm_corpus_n33,@function
.section .text.__inline_asm_corpus_n33,"ax",@progbits
__inline_asm_corpus_n33:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
in ax, dx
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n33, .-__inline_asm_corpus_n33
.text


.globl __inline_asm_corpus_n34
.type __inline_asm_corpus_n34,@function
.section .text.__inline_asm_corpus_n34,"ax",@progbits
__inline_asm_corpus_n34:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
out dx, ax
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n34, .-__inline_asm_corpus_n34
.text


.globl __inline_asm_corpus_n35
.type __inline_asm_corpus_n35,@function
.section .text.__inline_asm_corpus_n35,"ax",@progbits
__inline_asm_corpus_n35:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
lidt [rax]
int3
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n35, .-__inline_asm_corpus_n35
.text


.globl __inline_asm_corpus_n36
.type __inline_asm_corpus_n36,@function
.section .text.__inline_asm_corpus_n36,"ax",@progbits
__inline_asm_corpus_n36:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
xor edx, edx
mov eax, 1
xor ecx, ecx
div ecx
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n36, .-__inline_asm_corpus_n36
.text


.globl __inline_asm_corpus_n37
.type __inline_asm_corpus_n37,@function
.section .text.__inline_asm_corpus_n37,"ax",@progbits
__inline_asm_corpus_n37:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
int 32
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n37, .-__inline_asm_corpus_n37
.text


.globl __inline_asm_corpus_n38
.type __inline_asm_corpus_n38,@function
.section .text.__inline_asm_corpus_n38,"ax",@progbits
__inline_asm_corpus_n38:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
mov rax, cr3
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n38, .-__inline_asm_corpus_n38
.text


.globl __inline_asm_corpus_n39
.type __inline_asm_corpus_n39,@function
.section .text.__inline_asm_corpus_n39,"ax",@progbits
__inline_asm_corpus_n39:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
mov cr3, rax
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n39, .-__inline_asm_corpus_n39
.text


.globl __inline_asm_corpus_n40
.type __inline_asm_corpus_n40,@function
.section .text.__inline_asm_corpus_n40,"ax",@progbits
__inline_asm_corpus_n40:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
mov cr3, rax
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n40, .-__inline_asm_corpus_n40
.text


.globl __inline_asm_corpus_n41
.type __inline_asm_corpus_n41,@function
.section .text.__inline_asm_corpus_n41,"ax",@progbits
__inline_asm_corpus_n41:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
mov rax, cr3
mov cr3, rax
mov rax, cr4
btr rax, 7
jnc 2f
mov cr4, rax
bts rax, 7
mov cr4, rax
2:
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n41, .-__inline_asm_corpus_n41
.text


.globl __inline_asm_corpus_n42
.type __inline_asm_corpus_n42,@function
.section .text.__inline_asm_corpus_n42,"ax",@progbits
__inline_asm_corpus_n42:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
mov rax, cr4
btc rax, 7
mov cr4, rax
btc rax, 7
mov cr4, rax
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n42, .-__inline_asm_corpus_n42
.text


.globl __inline_asm_corpus_n43
.type __inline_asm_corpus_n43,@function
.section .text.__inline_asm_corpus_n43,"ax",@progbits
__inline_asm_corpus_n43:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
mov al, byte ptr [rcx]
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n43, .-__inline_asm_corpus_n43
.text


.globl __inline_asm_corpus_n44
.type __inline_asm_corpus_n44,@function
.section .text.__inline_asm_corpus_n44,"ax",@progbits
__inline_asm_corpus_n44:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
lgdt [rax]
push 8
lea rcx, [rip + 2f]
push rcx
retfq
2:
mov ecx, 8
mov ds, cx
mov es, cx
mov ss, cx
mov fs, cx
mov gs, cx
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n44, .-__inline_asm_corpus_n44
.text


.globl __inline_asm_corpus_n45
.type __inline_asm_corpus_n45,@function
.section .text.__inline_asm_corpus_n45,"ax",@progbits
__inline_asm_corpus_n45:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
ltr ax
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n45, .-__inline_asm_corpus_n45
.text


.globl __inline_asm_corpus_n46
.type __inline_asm_corpus_n46,@function
.section .text.__inline_asm_corpus_n46,"ax",@progbits
__inline_asm_corpus_n46:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
lidt [rax]
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n46, .-__inline_asm_corpus_n46
.text


.globl __inline_asm_corpus_n47
.type __inline_asm_corpus_n47,@function
.section .text.__inline_asm_corpus_n47,"ax",@progbits
__inline_asm_corpus_n47:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
lgdt [rax]
ltr si
lgdt [rcx]
lidt [rdx]
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n47, .-__inline_asm_corpus_n47
.text


.globl __inline_asm_corpus_n48
.type __inline_asm_corpus_n48,@function
.section .text.__inline_asm_corpus_n48,"ax",@progbits
__inline_asm_corpus_n48:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
lea rax, [rip + 2f]
int3
2:
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n48, .-__inline_asm_corpus_n48
.text



.intel_syntax noprefix
.pushsection .rodata.basalte_gs_probe,"a",@progbits
.globl basalte_gs_probe
.hidden basalte_gs_probe
basalte_gs_probe:
wrgsbase rax
mov eax, 8
xor edi, edi
syscall
ud2
.globl basalte_gs_probe_ret
.hidden basalte_gs_probe_ret
basalte_gs_probe_ret:
ret
.globl basalte_gs_probe_end
.hidden basalte_gs_probe_end
basalte_gs_probe_end:
.popsection
.att_syntax

.globl __inline_asm_corpus_n49
.type __inline_asm_corpus_n49,@function
.section .text.__inline_asm_corpus_n49,"ax",@progbits
__inline_asm_corpus_n49:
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
.size __inline_asm_corpus_n49, .-__inline_asm_corpus_n49
.text



.intel_syntax noprefix
.pushsection .rodata.basalte_user_probe,"a",@progbits
.p2align 4
.globl basalte_user_probe
.hidden basalte_user_probe
basalte_user_probe:
mov rax, 8
movq xmm0, rax
push 8
mov eax, 8
mov edi, 0x1111
mov esi, 0x2222
mov edx, 0x3333
mov r10d, 0x4444
mov r8d, 0x5555
mov r9d, 0x6666
mov ebx, 0x7777
mov ebp, 0x8888
mov r12d, 0x9999
mov r13d, 0xAAAA
mov r14d, 0xBBBB
mov r15d, 0xCCCC
syscall
.globl basalte_user_probe_after_a
.hidden basalte_user_probe_after_a
basalte_user_probe_after_a:
mov r8, rax
mov r9, rdi
pop r10
mov eax, 8
syscall
.globl basalte_user_probe_read_kernel
.hidden basalte_user_probe_read_kernel
basalte_user_probe_read_kernel:
mov rax, qword ptr [rdi]
.globl basalte_user_probe_privileged
.hidden basalte_user_probe_privileged
basalte_user_probe_privileged:
hlt
.globl basalte_user_probe_read_kernel_again
.hidden basalte_user_probe_read_kernel_again
basalte_user_probe_read_kernel_again:
mov rax, qword ptr [rdi]
.globl basalte_user_probe_spin
.hidden basalte_user_probe_spin
basalte_user_probe_spin:
pause
jmp basalte_user_probe_spin
.globl basalte_user_probe_end
.hidden basalte_user_probe_end
basalte_user_probe_end:
.popsection
.att_syntax

.globl __inline_asm_corpus_n50
.type __inline_asm_corpus_n50,@function
.section .text.__inline_asm_corpus_n50,"ax",@progbits
__inline_asm_corpus_n50:
.intel_syntax noprefix
    push rbp
    mov rbp,rsp
    push rbx
    mov rbx,rdi
    mov rax, [rbx+0x0]
invlpg [rax]
    mov [rbx+0x8], rax
    pop rbx
    pop rbp
    ret
.att_syntax
.size __inline_asm_corpus_n50, .-__inline_asm_corpus_n50
.text


