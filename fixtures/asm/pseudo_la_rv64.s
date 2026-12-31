# target: rv64gc
# la, lla and symbol load/store pseudos on RV64GC, including ld/sd/fld/fsd.
    la   a0, d0
    lla  a1, d1
    ld   a2, d1
    lwu  a2, d0
    sd   a2, d1, t0
    fld  fa0, d1, t1
    fsd  fa0, d1, t1
    flw  fa1, d0, t1
.data
d0: .word 7
    .balign 8
d1: .dword 0x0123456789abcdef
