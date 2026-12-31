# target: rv32i
    addi a0, a0, 2047
    addi a0, a0, 2048
# llvm: 3:18 operand must be a symbol with %lo/%pcrel_lo/%tprel_lo modifier or an integer in the range [-2048, 2047]
