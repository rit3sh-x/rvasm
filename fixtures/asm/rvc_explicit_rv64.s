# target: rv64ifdc_zicsr
# RV64C-specific explicit forms (c.ld/c.sd/c.ldsp/c.sdsp, c.addiw, c.subw, c.addw, 6-bit shifts) and c.fld/c.fsd.
    c.ld     a0, 0(a1)
    c.ld     a0, 248(a1)
    c.sd     a0, 8(a1)
    c.fld    fa0, 16(a1)
    c.fsd    fa0, 24(a1)
    c.addiw  a0, -1
    c.addiw  a0, 0
    c.subw   a0, a1
    c.addw   a0, a1
    c.slli   a0, 63
    c.srli   a0, 32
    c.srai   a0, 63
    c.ldsp   ra, 504(sp)
    c.fldsp  fa0, 8(sp)
    c.sdsp   ra, 504(sp)
    c.fsdsp  fa0, 0(sp)
