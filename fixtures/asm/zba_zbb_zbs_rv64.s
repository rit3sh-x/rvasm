# target: rv64i_zba_zbb_zbs
# RV64 Zba/Zbb/Zbs, including the *.uw and *w forms; rev8 and zext.h encode differently from RV32.
    add.uw    a0, a1, a2
    sh1add.uw a0, a1, a2
    sh2add.uw a0, a1, a2
    sh3add.uw a0, a1, a2
    slli.uw   a0, a1, 63
    sh1add    a0, a1, a2
    clz       a0, a1
    clzw      a0, a1
    ctzw      a0, a1
    cpopw     a0, a1
    rolw      a0, a1, a2
    rorw      a0, a1, a2
    roriw     a0, a1, 31
    rori      a0, a1, 63
    rev8      a0, a1
    zext.h    a0, a1
    sext.b    a0, a1
    bclri     a0, a1, 63
    bseti     a0, a1, 32
    bexti     a0, a1, 40
    binvi     a0, a1, 1
