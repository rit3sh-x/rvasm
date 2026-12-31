# target: rv32i
start:
    jal x0, far
    .balign 0x200000
far:
    nop
# llvm: 3:5 fixup value out of range
