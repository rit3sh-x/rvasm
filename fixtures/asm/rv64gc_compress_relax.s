# target: rv64gc
# RV64 has no c.jal (that encoding is c.addiw), so jal to a near label stays 32-bit; c.j and c.beqz/c.bnez still relax.
start:
    jal  near
    j    near
    beqz a0, near
    bnez a0, near
near:
    j    mid
    bnez s0, mid
    .balign 512
mid:
    j    far
    .balign 4096
far:
    j    start
    beqz a5, far
