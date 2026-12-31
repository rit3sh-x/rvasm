# target: rv32i
# jal and jalr in their explicit forms.
start:
    jal  ra, target
    jal  x0, start
    jal  t0, 2048
    jalr ra, 0(a0)
    jalr x0, 12(t1)
    jalr zero, -4(ra)
    jalr a0, a1, 4
target:
    jalr x0, 0(x1)
