# target: rv32i_zicsr
# Zicsr base instructions with named CSRs (machine, supervisor, user counters, FP) and numeric CSR addresses.
    csrrw  a0, mstatus, a1
    csrrs  a0, mtvec, zero
    csrrc  a0, mepc, a1
    csrrwi a0, mscratch, 31
    csrrsi a0, mie, 0
    csrrci zero, mip, 8
    csrrs  a0, mcause, x0
    csrrs  a0, mtval, x0
    csrrs  a0, misa, x0
    csrrs  a0, mhartid, x0
    csrrw  a0, sstatus, a1
    csrrw  a0, satp, a1
    csrrs  a0, cycle, x0
    csrrs  a0, time, x0
    csrrs  a0, instret, x0
    csrrs  a0, cycleh, x0
    csrrs  a0, fflags, x0
    csrrs  a0, frm, x0
    csrrs  a0, fcsr, x0
    csrrw  a0, 0x340, a1
    csrrs  a0, 4095, x0
