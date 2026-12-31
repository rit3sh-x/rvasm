# target: rv32im
# Euclid's algorithm with remu over a table of pairs; prints "gcd(a, b) = g" per pair and exits with the last gcd.
_start:
    la   s0, pairs
    la   s1, pairs_end
loop:
    lw   s2, 0(s0)
    lw   s3, 4(s0)
    la   a0, s_open
    li   a1, 4
    call print_buf
    mv   a0, s2
    call print_uint
    la   a0, s_comma
    li   a1, 2
    call print_buf
    mv   a0, s3
    call print_uint
    la   a0, s_eq
    li   a1, 4
    call print_buf
    mv   a0, s2
    mv   a1, s3
    call gcd
    mv   s4, a0
    call print_uint
    li   a0, '\n'
    call print_char
    addi s0, s0, 8
    bltu s0, s1, loop
    mv   a0, s4
    li   a7, 93
    ecall

gcd:
    beqz a1, 1f
    remu t0, a0, a1
    mv   a0, a1
    mv   a1, t0
    j    gcd
1:  ret

print_uint:
    addi sp, sp, -16
    addi t0, sp, 16
    mv   t2, t0
    li   t1, 10
1:  remu t3, a0, t1
    divu a0, a0, t1
    addi t3, t3, '0'
    addi t2, t2, -1
    sb   t3, 0(t2)
    bnez a0, 1b
    mv   a0, t2
    sub  a1, t0, t2
    addi sp, sp, 16
    j    print_buf

print_char:
    addi sp, sp, -16
    sb   a0, 0(sp)
    mv   a0, sp
    li   a1, 1
    sw   ra, 12(sp)
    call print_buf
    lw   ra, 12(sp)
    addi sp, sp, 16
    ret

print_buf:
    mv   a2, a1
    mv   a1, a0
    li   a0, 1
    li   a7, 64
    ecall
    ret
.data
pairs:
    .word 1071, 462
    .word 48, 18
    .word 17, 5
    .word 0, 9
    .word 270, 192
pairs_end:
.section .rodata
s_open:  .ascii "gcd("
s_comma: .ascii ", "
s_eq:    .ascii ") = "
