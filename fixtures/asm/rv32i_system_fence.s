# target: rv32i_zifencei
# ecall, ebreak, every fence form LLVM accepts, and fence.i.
    ecall
    ebreak
    fence
    fence iorw, iorw
    fence rw, rw
    fence r, w
    fence w, r
    fence io, io
    fence i, o
    fence.tso
    fence.i
