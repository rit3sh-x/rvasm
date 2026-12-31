# target: rv32imc
# Plain 32-bit mnemonics that LLVM compresses with C enabled, next to near-miss operands that must stay 32-bit.
    addi a0, a0, 1
    addi a0, a0, 32
    addi a0, a1, 1
    addi sp, sp, -16
    addi sp, sp, 8
    addi a0, sp, 8
    addi a0, sp, 2
    addi a0, zero, -5
    addi a0, zero, 100
    lui  a0, 0x1f
    lui  sp, 1
    add  a0, a0, a1
    add  a0, a1, a0
    add  a0, a1, a2
    add  a0, zero, a1
    sub  a0, a0, a1
    sub  a2, a2, a1
    sub  a0, a0, t0
    and  s0, s0, s1
    or   s0, s1, s0
    xor  a5, a5, a4
    andi a0, a0, 15
    andi a0, a0, 32
    slli a0, a0, 3
    srli s1, s1, 3
    srai a5, a5, 3
    srli t0, t0, 3
    lw   a0, 4(a1)
    lw   a0, 2(a1)
    lw   a0, 128(a1)
    lw   t0, 4(a1)
    lw   t0, 4(sp)
    sw   a0, 0(a1)
    sw   t0, 252(sp)
    jalr x0, 0(ra)
    jalr ra, 0(a0)
    jalr ra, 4(a0)
    ebreak
    addi x0, x0, 0
    mul  a0, a0, a1
