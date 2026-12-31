# target: rv32i
    beq a0, a1, 3
# llvm: 2:17 immediate must be a multiple of 2 bytes in the range [-4096, 4094]
