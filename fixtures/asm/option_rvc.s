# target: rv32imc
# .option rvc/norvc/push/pop switch auto-compression on and off; explicit c.* stays legal only while C is in the target.
    addi a0, a0, 1
    .option push
    .option norvc
    addi a0, a0, 1
    mv   a1, a0
    j    1f
1:
    .option pop
    addi a0, a0, 1
    .option norvc
    beqz a0, 1b
    .option rvc
    beqz a0, 1b
