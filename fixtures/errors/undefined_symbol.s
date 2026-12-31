# target: rv32i
start:
    j    start
    jal  nowhere
# llvm: ld.lld: undefined symbol: nowhere
