# target: rv32imc
# Alignment in .text with C enabled: LLVM pads with 4-byte nops and at most one c.nop.
    addi a0, a0, 1
    .p2align 2
    addi a0, a0, 1
    .balign 16
    nop
    add  a0, a0, a1
    .align 3
    addi a0, a1, 7
    .balign 32
target:
    j target
