# target: rv32i
# RV32I register-immediate ALU, shifts, lui and auipc, at the edges of their immediate ranges.
    addi  a0, a1, 0
    addi  a0, a1, 2047
    addi  a0, a1, -2048
    slti  t0, t1, -1
    sltiu t0, t1, 1
    xori  s0, s1, -1
    ori   s0, s1, 0x7ff
    andi  s0, s1, 0xff
    slli  a2, a3, 0
    slli  a2, a3, 31
    srli  a2, a3, 1
    srai  a2, a3, 31
    lui   a4, 0
    lui   a4, 0xfffff
    lui   a4, 0x12345
    auipc a5, 0
    auipc a5, 0xfffff
