# target: rv32i
here:
    addi a0, a0, %pcrel_lo(here)
# llvm: 3:5 could not find corresponding %pcrel_hi
