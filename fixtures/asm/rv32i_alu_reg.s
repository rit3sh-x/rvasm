# target: rv32i
# Every RV32I register-register ALU instruction, with distinct registers per operand.
    add  a0, a1, a2
    sub  t0, t1, t2
    sll  s0, s1, s2
    slt  x1, x2, x3
    sltu x31, x30, x29
    xor  a3, a4, a5
    srl  t3, t4, t5
    sra  s3, s4, s5
    or   x0, x0, x0
    and  gp, tp, fp
