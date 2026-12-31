# target: rv32imc_zbb
# Zbb bit manipulation and M multiply/divide on fixed inputs, printed as "name   0x........". Exits with cpop(0xf0f0f0f0) = 16.
_start:
    li   s0, 0xf0f0f0f0
    li   s1, 0x00012345
    la   s2, names
    cpop a0, s0
    call show
    clz  a0, s1
    call show
    ctz  a0, s0
    call show
    rev8 a0, s1
    call show
    orc.b a0, s1
    call show
    rori a0, s1, 8
    call show
    andn a0, s0, s1
    call show
    min  a0, s0, s1
    call show
    maxu a0, s0, s1
    call show
    sext.b a0, s0
    call show
    zext.h a0, s0
    call show
    mul  a0, s0, s1
    call show
    mulhu a0, s0, s1
    call show
    mulh a0, s0, s1
    call show
    div  a0, s0, s1
    call show
    rem  a0, s0, s1
    call show
    li   t0, 0
    divu a0, s0, t0
    call show
    cpop a0, s0
    li   a7, 93
    ecall

# a0 = value; prints the next 6-byte name from s2 (advancing it), then the value as 8 hex digits and a newline.
show:
    addi sp, sp, -32
    mv   t0, a0
    li   a0, 1
    mv   a1, s2
    li   a2, 6
    li   a7, 64
    ecall
    addi s2, s2, 6
    addi t2, sp, 16
    li   t1, '\n'
    sb   t1, 0(t2)
    la   t3, hex
    li   t4, 8
1:  andi t1, t0, 15
    add  t1, t1, t3
    lbu  t1, 0(t1)
    addi t2, t2, -1
    sb   t1, 0(t2)
    srli t0, t0, 4
    addi t4, t4, -1
    bnez t4, 1b
    li   t1, 'x'
    sb   t1, -1(t2)
    li   t1, '0'
    sb   t1, -2(t2)
    li   t1, ' '
    sb   t1, -3(t2)
    addi a1, t2, -3
    li   a0, 1
    li   a2, 12
    li   a7, 64
    ecall
    addi sp, sp, 32
    ret
.section .rodata
hex:   .ascii "0123456789abcdef"
names: .ascii "cpop  clz   ctz   rev8  orc.b rori  andn  min   maxu  sext.bzext.hmul   mulhu mulh  div   rem   divu0 "
