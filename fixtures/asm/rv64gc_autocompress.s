# target: rv64gc
# RV64GC auto-compression: *W forms, doubleword and FP loads/stores, and forms with no 16-bit encoding.
    addiw a0, a0, 1
    addiw a0, a0, 0
    addiw a0, a1, 1
    addw  a0, a0, a1
    subw  s0, s0, a5
    ld    a0, 8(a1)
    ld    a0, 4(a1)
    sd    s1, 248(a5)
    ld    ra, 8(sp)
    sd    ra, 504(sp)
    fld   fa0, 8(a1)
    fsd   fs1, 0(a0)
    fld   ft0, 16(sp)
    fsd   ft0, 16(sp)
    flw   fa0, 4(a1)
    slli  a0, a0, 63
    srli  a0, a0, 32
    li    a0, 31
    mv    a0, a1
    lw    a0, 4(sp)
    amoadd.w a0, a1, (a2)
