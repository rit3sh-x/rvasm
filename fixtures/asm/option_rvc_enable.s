# target: rv32i
# .option rvc turns compression on for a target without C in its ISA string.
    addi a0, a0, 1
    .option rvc
    addi a0, a0, 1
    c.nop
    .option norvc
    addi a0, a0, 1
