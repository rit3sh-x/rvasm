# target: rv32i
    addi a0, a0, 1
    addx a0, a1, a2
# llvm: 3:5 unrecognized instruction mnemonic, did you mean: add, addi?
