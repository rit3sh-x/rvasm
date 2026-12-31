# target: rv32i
# la/lla and symbol-addressed load/store pseudos referencing .data, .rodata and .bss from .text (non-PIC: auipc pairs).
    la   a0, word0
    lla  a1, word1
    la   a2, table + 8
    lla  a3, buf
    lw   a4, word1
    lh   a4, word0
    lbu  a4, table
    sw   a4, word1, t0
    sb   a4, buf + 3, t1
    la   a5, here
here:
    lla  a5, here
.data
word0: .word 0x11111111
word1: .word 0x22222222
.section .rodata
table: .word 1, 2, 3, 4
.bss
buf: .zero 16
