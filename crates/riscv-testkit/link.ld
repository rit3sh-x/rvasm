/*
 * Flat image layout shared by the oracle and simulator.
 * __text_base lets QEMU relink above its mmap floor.
 * All data sections share one RW segment.
 */
PHDRS {
  text PT_LOAD FLAGS(5);
  data PT_LOAD FLAGS(6);
}
SECTIONS {
  . = DEFINED(__text_base) ? __text_base : 0;
  .text : { *(.text .text.*) } :text
  . = 0x10000000;
  .data : { *(.data .data.*) } :data
  .rodata : { *(.rodata .rodata.*) } :data
  .sdata : { *(.sdata .sdata.*) } :data
  .bss : { *(.sbss .sbss.*) *(.bss .bss.*) *(COMMON) } :data
}
