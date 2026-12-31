# target: rv64i
# RV64I additions: doubleword loads/stores, lwu, *W arithmetic, 6-bit shift amounts.
    ld    a0, 8(sp)
    ld    a0, -2048(a1)
    lwu   a0, 4(a1)
    sd    a0, 2040(sp)
    sd    zero, -8(s0)
    addiw a0, a1, -1
    addiw a0, a1, 2047
    slliw a0, a1, 31
    srliw a0, a1, 1
    sraiw a0, a1, 31
    addw  a0, a1, a2
    subw  a0, a1, a2
    sllw  a0, a1, a2
    srlw  a0, a1, a2
    sraw  a0, a1, a2
    slli  a0, a1, 63
    srli  a0, a1, 32
    srai  a0, a1, 63
