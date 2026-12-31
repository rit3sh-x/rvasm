# target: rv32ifc_zicsr
# Every RV32C instruction written in its explicit c.* form, including the RV32-only c.jal and c.flw/c.fsw family.
start:
    c.addi4spn a0, sp, 4
    c.addi4spn s1, sp, 1020
    c.lw     a0, 0(a1)
    c.lw     s0, 124(a5)
    c.sw     a0, 4(a1)
    c.flw    fa0, 8(a1)
    c.fsw    fa0, 12(a1)
    c.nop
    c.addi   a0, 1
    c.addi   a0, -32
    c.jal    start
    c.li     a0, 31
    c.li     t0, -32
    c.addi16sp sp, 496
    c.addi16sp sp, -512
    c.lui    a0, 1
    c.lui    a0, 0xfffe0
    c.srli   a0, 1
    c.srai   a1, 31
    c.andi   a2, -1
    c.sub    a0, a1
    c.xor    a0, a1
    c.or     a0, a1
    c.and    a0, a1
    c.j      start
    c.beqz   a0, start
    c.bnez   s1, start
    c.slli   a0, 31
    c.lwsp   ra, 0(sp)
    c.lwsp   a0, 252(sp)
    c.flwsp  fa0, 4(sp)
    c.jr     ra
    c.mv     a0, a1
    c.ebreak
    c.jalr   a0
    c.add    a0, a1
    c.swsp   ra, 252(sp)
    c.fswsp  fa0, 0(sp)
