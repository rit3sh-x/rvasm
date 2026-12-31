# target: rv32i
# Interleaved section switches: each section is laid out contiguously in the order .text, .data, .rodata, .bss,
# regardless of where its pieces appear in the source; symbols resolve across sections.
.text
    la   a0, msg
.section .rodata
msg: .asciz "hello"
.data
counter: .word 0
.bss
scratch: .zero 8
.text
    la   a1, counter
    la   a2, scratch
.data
    .byte 0xaa
    .balign 4
ptr: .word msg
.section .rodata
     .asciz "world"
.bss
     .balign 16
big: .space 32
.text
    la   a3, ptr
    la   a4, big
.section .text
    ret
