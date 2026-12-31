# target: rv32i_zba_zbb_zbs
# Every Zba, Zbb and Zbs instruction valid on RV32.
    sh1add a0, a1, a2
    sh2add a0, a1, a2
    sh3add a0, a1, a2
    andn   a0, a1, a2
    orn    a0, a1, a2
    xnor   a0, a1, a2
    clz    a0, a1
    ctz    a0, a1
    cpop   a0, a1
    max    a0, a1, a2
    maxu   a0, a1, a2
    min    a0, a1, a2
    minu   a0, a1, a2
    sext.b a0, a1
    sext.h a0, a1
    zext.h a0, a1
    rol    a0, a1, a2
    ror    a0, a1, a2
    rori   a0, a1, 31
    orc.b  a0, a1
    rev8   a0, a1
    bclr   a0, a1, a2
    bclri  a0, a1, 31
    bext   a0, a1, a2
    bexti  a0, a1, 0
    binv   a0, a1, a2
    binvi  a0, a1, 7
    bset   a0, a1, a2
    bseti  a0, a1, 16
