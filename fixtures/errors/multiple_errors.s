# target: rv32i
    addi a0, a0, 1
    bogus a0
    sub a0, a1, q9
    nop
    addi a0, a0, 99999
    mul a0, a0, a0
# llvm: 3:5 unrecognized instruction mnemonic
# llvm: 4:17 invalid operand for instruction
# llvm: 6:18 operand must be a symbol with %lo/%pcrel_lo/%tprel_lo modifier or an integer in the range [-2048, 2047]
# llvm: 7:5 instruction requires the following: 'M' (Integer Multiplication and Division) or 'Zmmul' (Integer Multiplication)
