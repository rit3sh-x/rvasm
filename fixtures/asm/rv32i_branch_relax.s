# target: rv32i
# Conditional branches at the edge of the +-4 KiB B-type range. A branch that cannot reach its label is relaxed
# by LLVM to the inverted branch over a jal (8 bytes), even with linker relaxation disabled.
start:
    beq  a0, a1, end
    .balign 2048
    bne  a0, a1, start
    .balign 4096
    bne  a0, a1, start
    blt  a0, a1, start
    bgeu t0, t1, start
end:
    ret
