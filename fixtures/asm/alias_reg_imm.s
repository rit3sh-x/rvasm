# target: rv32i
# LLVM accepts the register-register mnemonic with an immediate third operand and emits the *i form
# (add/and/or/xor/sll/srl/sra/slt/sltu). sub has no such alias.
    add  a0, a1, 5
    and  a0, a1, 0xf0
    or   a0, a1, -1
    xor  a0, a1, 1
    sll  a0, a1, 3
    srl  a0, a1, 31
    sra  a0, a1, 1
    slt  a0, a1, -5
    sltu a0, a1, 1
