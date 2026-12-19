/* Trois segments par PHDRS, `. = ALIGN(4096)` entre les sections. */
ENTRY(_start)
PHDRS { text PT_LOAD FLAGS(5); rodata PT_LOAD FLAGS(4); data PT_LOAD FLAGS(6); }
SECTIONS {
  . = 0xFFFFFFFF80000000;
  .text : ALIGN(4096) { *(.text .text.*) *(.entry.text) } :text
  . = ALIGN(4096);
  .rodata : ALIGN(4096) { *(.rodata .rodata.*) } :rodata
  . = ALIGN(4096);
  .data : ALIGN(4096) { *(.data .data.*) *(.got .got.*) } :data
  .bss : ALIGN(16) { *(.bss .bss.*) } :data
  /DISCARD/ : { *(.comment) }
}
