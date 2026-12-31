# target: rv32i
    slli a0, a0, 32
# llvm: 2:18 immediate must be an integer in the range [0, 31]
