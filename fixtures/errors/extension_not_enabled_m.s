# target: rv32i
    mul a0, a1, a2
# llvm: 2:5 instruction requires the following: 'M' (Integer Multiplication and Division) or 'Zmmul' (Integer Multiplication)
