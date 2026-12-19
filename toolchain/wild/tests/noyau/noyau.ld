/* Le script du noyau Basalte (kernel/linker.ld), commentaires retires. */
ENTRY(_start)
PHDRS
{
    text   PT_LOAD FLAGS(5); 
    rodata PT_LOAD FLAGS(4); 
    data   PT_LOAD FLAGS(6); 
}
SECTIONS
{
    . = 0xFFFFFFFF80000000;
    .text : ALIGN(4096)
    {
        __text_start = .;
        *(.text .text.*)
        . = ALIGN(4096);
        __entry_text_start = .;
        *(.entry.text .entry.text.*)
        . = ALIGN(4096);
        __entry_text_end = .;
        __text_end = .;
    } :text
    . = ALIGN(4096);
    .rodata : ALIGN(4096)
    {
        __rodata_start = .;
        *(.rodata .rodata.*)
        *(.data.rel.ro .data.rel.ro.*)
        __rodata_end = .;
    } :rodata
    . = ALIGN(4096);
    .data : ALIGN(4096)
    {
        __data_start = .;
        *(.data .data.*)
        *(.got .got.*)
    } :data
    .bss : ALIGN(16)
    {
        *(.bss .bss.*)
        *(COMMON)
        __bss_end = .;
    } :data
    .symtab 0 : { *(.symtab) }
    .strtab 0 : { *(.strtab) }
    .shstrtab 0 : { *(.shstrtab) }
    .debug_abbrev 0 : { *(.debug_abbrev) }
    .debug_info 0 : { *(.debug_info) }
    .debug_line 0 : { *(.debug_line) }
    .debug_line_str 0 : { *(.debug_line_str) }
    .debug_str 0 : { *(.debug_str) }
    .debug_str_offsets 0 : { *(.debug_str_offsets) }
    .debug_addr 0 : { *(.debug_addr) }
    .debug_aranges 0 : { *(.debug_aranges) }
    .debug_ranges 0 : { *(.debug_ranges) }
    .debug_rnglists 0 : { *(.debug_rnglists) }
    .debug_loc 0 : { *(.debug_loc) }
    .debug_loclists 0 : { *(.debug_loclists) }
    .debug_frame 0 : { *(.debug_frame) }
    .debug_pubnames 0 : { *(.debug_pubnames) }
    .debug_pubtypes 0 : { *(.debug_pubtypes) }
    .debug_gdb_scripts 0 : { *(.debug_gdb_scripts) }
    /DISCARD/ :
    {
        *(.eh_frame .eh_frame_hdr .comment .note .note.*)
    }
}
