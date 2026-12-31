# target: rv32im
# Iterative Fibonacci: prints F(0)..F(24) separated by spaces, exits with F(12) = 144.
_start:
    li   s0, 0              # F(i)
    li   s1, 1              # F(i+1)
    li   s2, 0              # i
    li   s3, 25
loop:
    mv   a0, s0
    call print_uint
    addi s2, s2, 1
    beq  s2, s3, done
    li   a0, ' '
    call print_char
    add  t0, s0, s1
    mv   s0, s1
    mv   s1, t0
    li   t1, 12
    bne  s2, t1, loop
    mv   s4, s0
    j    loop
done:
    li   a0, '\n'
    call print_char
    mv   a0, s4
    li   a7, 93
    ecall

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
    li   a0, 1
    mv   a1, t2
    sub  a2, t0, t2
    li   a7, 64
    ecall
    addi sp, sp, 16
    ret

print_char:
    addi sp, sp, -16
    sb   a0, 0(sp)
    li   a0, 1
    mv   a1, sp
    li   a2, 1
    li   a7, 64
    ecall
    addi sp, sp, 16
    ret
