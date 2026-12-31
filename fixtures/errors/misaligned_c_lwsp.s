# target: rv32ic
    c.lwsp a0, 6(sp)
# llvm: 2:16 immediate must be a multiple of 4 bytes in the range [0, 252]
