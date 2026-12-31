# target: rv32imc
# Branches and jumps to labels start compressed and grow when the target leaves the 16-bit range:
# c.beqz/c.bnez reach +-256 B, c.j/c.jal reach +-2 KiB. Alignment padding creates the distances.
start:
    beqz a0, near
    bnez s1, near
    beqz t0, near
    j    near
    jal  near
    jal  ra, near
near:
    beqz a0, mid
    bnez a1, mid
    j    mid
    jal  mid
    beq  a0, zero, mid
    bne  zero, a0, mid
    .balign 512
mid:
    j    far
    jal  far
    beqz a0, start
    .balign 4096
far:
    j    start
    jal  start
    c.j  far
    beqz a0, start
    bnez s0, start
