# target: rv32i
# Number bases, character literals and constant expressions in immediates.
    addi a0, zero, 42
    addi a0, zero, 0x2a
    addi a0, zero, 0X2A
    addi a0, zero, 0b101010
    addi a0, zero, 052
    addi a0, zero, -0x10
    addi a0, zero, 'A'
    addi a0, zero, '\n'
    addi a0, zero, '\\'
    addi a0, zero, '0'
    addi a0, zero, (1 + 2) * 3
    addi a0, zero, 10 - 3 - 2
    addi a0, zero, 1 << 10
    addi a0, zero, 1024 >> 2
    addi a0, zero, -7 / 2
    addi a0, zero, -7 % 2
    addi a0, zero, 100 / 7
    addi a0, zero, 100 % 7
    addi a0, zero, 0xf0 | 0x0f
    addi a0, zero, 0xff & ~0xf
    addi a0, zero, 0x55 ^ 0xff
    addi a0, zero, -(-5)
    addi a0, zero, !0
    addi a0, zero, 3 > 2
    lw   a0, (4 * 2)(sp)
    slli a0, a0, 32 - 1
