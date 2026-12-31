# target: rv32i
# %hi/%lo absolute addressing (lui pairs), %pcrel_hi/%pcrel_lo through a label on the auipc, and the operators on constants.
    lui  a0, %hi(value)
    addi a0, a0, %lo(value)
    lui  a1, %hi(value + 0x800)
    lw   a2, %lo(value + 0x800)(a1)
    sw   a2, %lo(value)(a0)
.Lpc0:
    auipc a3, %pcrel_hi(value)
    addi  a3, a3, %pcrel_lo(.Lpc0)
1:  auipc a4, %pcrel_hi(other)
    lw    a5, %pcrel_lo(1b)(a4)
    sw    a5, %pcrel_lo(1b)(a4)
    lui  t0, %hi(0x12345fff)
    addi t0, t0, %lo(0x12345fff)
    jalr ra, %lo(value)(t0)
.data
value: .word 1
    .zero 0x7fc
other: .word 2
