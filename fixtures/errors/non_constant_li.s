# target: rv32i
    li a0, later
later:
    nop
# llvm: 2:12 immediate must be an integer in the range [-2147483648, 4294967295]
