# target: rv32im
    c.addi a0, 1
# llvm: 2:5 instruction requires the following: 'C' (Compressed Instructions) or 'Zca' (part of the C extension, excluding compressed floating point loads/stores)
