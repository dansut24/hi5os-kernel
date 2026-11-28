ENTRY(hi5_entry)
PHDRS {
  text PT_LOAD FLAGS(5);
  data PT_LOAD FLAGS(6);
}
SECTIONS {
  . = 0x100000000;
  .text : { *(.text.entry) *(.text*) *(.ltext*) *(.rodata*) *(.lrodata*) } :text
  . = 0x100010000;
  .data : { *(.data.marker) *(.data*) *(.ldata*) } :data
  .bss : { *(.bss*) *(.lbss*) *(COMMON) } :data
  /DISCARD/ : { *(.eh_frame*) *(.comment*) *(.note*) }
}
