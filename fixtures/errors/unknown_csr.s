# target: rv32i_zicsr
    csrr a0, notacsr
# llvm: 2:14 operand must be a valid system register name or an integer in the range [0, 4095]
