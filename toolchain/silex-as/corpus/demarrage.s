# Corpus de silex-as : le trampoline de démarrage des cœurs de Basalte
# (kernel/src/smp.rs), constantes remplacées par des valeurs fixes, et des
# cas de `.code16`, `.code32` et `.org` ; comparé à GNU as.
.intel_syntax noprefix
    .pushsection .rodata.basalte_ap,"a",@progbits
    .code16
    .globl basalte_ap_start
basalte_ap_start:
2:
    cli
    cld
    mov ax, cs
    mov ds, ax
    .byte 0x0f, 0x01, 0x16
    .short 224
    mov eax, cr4
    or eax, 0x620
    mov cr4, eax
    mov eax, dword ptr [216]
    mov cr3, eax
    mov ecx, 0xc0000080
    rdmsr
    or eax, 0x900
    wrmsr
    mov eax, cr0
    and eax, 0x9ffffff3
    or eax, 0x80010023
    mov cr0, eax
    .byte 0x66, 0xff, 0x2e
    .short 240
    .org 2b + 96
    .code64
    mov ax, 16
    mov ds, ax
    mov es, ax
    mov ss, ax
    lea rsi, [rip + 2b]
    mov eax, [rsi + 248]
    mov r8d, eax
    xor ecx, ecx
    cpuid
    cmp r8d, 1
    jne 3f
    mov edx, ebx
    shr edx, 24
3:
    mov edi, 1
4:
    cmp edi, [rsi + 252]
    jae 5f
    cmp edx, [rsi + rdi*4 + 256]
    je 6f
    inc edi
    jmp 4b
5:
    hlt
    jmp 5b
6:
    mov rsp, [rsi + rdi*8 + 512]
    mov r8, [rsi + 768]
    jmp qword ptr [rsi + 776]
    .globl basalte_ap_end
basalte_ap_end:
    .popsection
    .pushsection .text.basalte_ap,"ax",@progbits
    .globl basalte_ap_high
basalte_ap_high:
    mov cr3, r8
    xor ebp, ebp
    call basalte_secondary
    ud2
    .popsection
    .pushsection .text.modes,"ax",@progbits
    .code16
7:
    xor ax, ax
    push 0x80
    push eax
    pop es
    mov bx, word ptr [bx + si + 4]
    mov ax, [0x7c00]
    add ax, 1
    in al, 0x60
    out 0x80, al
    jmp 7b
    jz 8f
    jmp 8f
    .zero 200
8:
    lgdt [0x500]
    ljmp 0x8, 0x7e00
    .code32
9:
    mov eax, 0x10
    mov ds, ax
    mov esp, [0x9000]
    push 0x80
    lea esi, [ebx + ecx*4 + 8]
    jmp 9b
    jnz 10f
    .zero 300
10:
    .org 0x400, 0x90
    ret
    .code64
    .popsection
