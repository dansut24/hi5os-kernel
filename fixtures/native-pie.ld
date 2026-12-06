ENTRY(hi5_entry)
PHDRS { text PT_LOAD FLAGS(5); data PT_LOAD FLAGS(6); dynamic PT_DYNAMIC FLAGS(6); }
SECTIONS {
 . = 0;
 .text : { *(.text.entry) *(.text*) } :text
 . = 0x10000;
 .data : { *(.data*) *(.got*) } :data
 .dynamic : { *(.dynamic) } :data :dynamic
 .rela.dyn : { *(.rela.dyn) } :data
 .dynsym : { *(.dynsym) } :data
 .dynstr : { *(.dynstr) } :data
 .gnu.hash : { *(.gnu.hash) } :data
 .hash : { *(.hash) } :data
 .bss : { *(.bss*) *(COMMON) } :data
 /DISCARD/ : { *(.eh_frame*) *(.comment*) *(.note*) }
}
