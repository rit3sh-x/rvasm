# target: rv32if_zicsr
# CSR pseudo-instructions, counters, and the FP control/status pseudos.
    csrr   a0, mstatus
    csrw   mtvec, a0
    csrs   mie, a1
    csrc   mip, a1
    csrwi  mscratch, 5
    csrsi  mstatus, 8
    csrci  mstatus, 8
    csrw   mstatus, 31
    csrs   mstatus, 1
    rdcycle    a0
    rdcycleh   a0
    rdtime     a0
    rdtimeh    a0
    rdinstret  a0
    rdinstreth a0
    frcsr  a0
    fscsr  a1
    fscsr  a0, a1
    frrm   a0
    fsrm   a1
    fsrm   a0, a1
    fsrmi  2
    frflags a0
    fsflags a1
    fsflagsi 1
