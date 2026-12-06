ENTRY(hi5_entry)
PHDRS { text PT_LOAD FLAGS(5); ro PT_LOAD FLAGS(4); data PT_LOAD FLAGS(6); }
SECTIONS {
 . = 0x100000000;
 .text : { *(.text.entry) *(.text*) } :text
 .far 0x100080000 : { *(.far_text) } :text
 . = 0x100140000;
 .rodata : { *(.rodata*) *(.gcc_except_table*) *(.data.rel.ro*) } :ro
 .init_array : ALIGN(8) { __hi5_init_begin = .; KEEP(*(SORT_BY_INIT_PRIORITY(.init_array.*))) KEEP(*(.init_array)) __hi5_init_end = .; } :ro
 . = 0x100180000;
 .data : { *(.data.marker) *(.data*) *(.got*) } :data
 .bss : { *(.bss*) *(COMMON) } :data
 /DISCARD/ : { *(.eh_frame*) *(.comment*) *(.note*) }
}
