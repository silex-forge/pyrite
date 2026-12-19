# Objet d'essai de l'édition de liens par script avec PHDRS (tests/phdrs.rs),
# à la manière du noyau Basalte : assemblé par GNU as 2.47
# (`as -mrelax-relocations=no noyau.s -o noyau.o`), l'objet est gardé
# tel quel.
	.globl _start
	.section .text,"ax"
_start:
	# Appel par la table d'adresses globales (R_X86_64_GOTPCREL, que
	# l'éditeur de liens ne détend pas) : la table existe, le script la
	# place dans `.data` par `*(.got)`.
	call *helper@GOTPCREL(%rip)
	movq $probe_spin, %rax
	movq $value, %rax
	movq $buffer, %rax
	movq $entry, %rax
	.fill 0x3000, 1, 0x90
	.section .text.helper,"ax"
	.globl helper
	.type helper, @function
helper:
	.fill 0x100, 1, 0x90
	ret
	.section .entry.text,"ax"
entry:
	.fill 0x20, 1, 0xcc
	# Du code dans une section non exécutable, recopié ailleurs avant de
	# s'exécuter : un saut vers un symbole caché (R_X86_64_PLT32, comme
	# l'assembleur de LLVM l'écrit) va droit au symbole, sans PLT.
	.section .rodata.probe,"a",@progbits
	.globl probe_spin
	.hidden probe_spin
probe_spin:
	pause
	.byte 0xe9
	.reloc ., R_X86_64_PLT32, probe_spin - 4
	.long 0
	.section .rodata,"a"
	.quad 1
	.section .data,"aw"
	.globl value
value:
	.quad 2
	.section .bss,"aw",@nobits
	.globl buffer
buffer:
	.zero 64
	# Retirées par --strip-debug et par /DISCARD/.
	.section .debug_str,"MS",@progbits,1
	.asciz "debug"
	.section .comment
	.asciz "essai"
