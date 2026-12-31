# target: rv32ic
# Explicit c.beqz/c.bnez/c.j to labels beyond their 16-bit range are relaxed exactly like the plain forms:
# c.beqz/c.bnez become beq/bne (4094 bytes is the exact B-type limit), c.j becomes jal.
# c.addi with a zero immediate is an accepted HINT encoding.
start:
    c.addi a0, 0
    c.beqz a0, far
    c.bnez s0, far
    c.j    far
    c.beqz a0, start
    .balign 4096
far:
    c.j    start
