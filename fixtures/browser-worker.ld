ENTRY(hi5_entry)
PHDRS { text PT_LOAD FLAGS(5); data PT_LOAD FLAGS(6); }
SECTIONS {
 . = 0x100000000;
 .text : { *(.text.entry) *(.text*) *(.rodata*) *(.gcc_except_table*) } :text
 .far 0x100080000 : { *(.far_text) } :text
 . = 0x100180000;
 .data : { *(.data.marker) *(.data*) *(.got*) } :data
 .bss : { *(.bss*) *(COMMON) } :data
 /DISCARD/ : { *(.eh_frame*) *(.comment*) *(.note*) }
}
