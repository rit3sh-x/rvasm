# target: rv32i
# Every RV32I load and store, with positive, negative, zero and omitted offsets.
    lb  a0, 0(a1)
    lh  a0, 2(a1)
    lw  a0, -4(sp)
    lbu a0, 2047(a1)
    lhu a0, -2048(a1)
    lw  a0, (a1)
    sb  a0, 0(a1)
    sh  a0, -2(a1)
    sw  a0, 2047(sp)
    sw  zero, -2048(s0)
    sw  ra, (sp)
