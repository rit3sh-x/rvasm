# target: rv32i
# Register and branch pseudo-instructions from the RISC-V assembly manual, as LLVM expands them.
start:
    nop
    mv   a0, a1
    not  a0, a1
    neg  a0, a1
    seqz a0, a1
    snez a0, a1
    sltz a0, a1
    sgtz a0, a1
    beqz a0, start
    bnez a0, start
    blez a0, start
    bgez a0, start
    bltz a0, start
    bgtz a0, start
    bgt  a0, a1, end
    ble  a0, a1, end
    bgtu a0, a1, end
    bleu a0, a1, end
    j    start
    jr   a0
    jr   a0, 4
    jal  end
    jalr a0
    jalr a0, 8
    ret
    call end
    call t0, end
    tail end
    zext.b a0, a1
end:
    unimp
