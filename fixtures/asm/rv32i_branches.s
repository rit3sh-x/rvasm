# target: rv32i
# Every RV32I conditional branch, backward and forward, plus numeric offsets.
back:
    beq  a0, a1, back
    bne  a0, a1, fwd
    blt  t0, t1, back
    bge  t0, t1, fwd
    bltu s0, s1, back
    bgeu s0, s1, fwd
    beq  x0, x0, 8
    bne  a0, zero, -4
fwd:
    beq  a0, a0, fwd
