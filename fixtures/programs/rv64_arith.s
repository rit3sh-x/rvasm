# target: rv64gc
# 64-bit arithmetic: 20! in a loop, a 64-bit li constant, *W instructions that sign-extend, and 64-bit division.
# Prints each value in unsigned decimal, then exits with 7.
_start:
    li   a0, 1
    li   t0, 1
    li   t1, 21
1:  mul  a0, a0, t0
    addi t0, t0, 1
    bne  t0, t1, 1b
    mv   s0, a0
    call print_u64
    li   a0, 0x123456789abcdef0
    call print_u64
    li   t0, 0x7fffffff
    addiw a0, t0, 1
    call print_u64
    li   t0, 0x7fffffff
    addi a0, t0, 1
    call print_u64
    li   a0, -1
    call print_u64
    li   t0, 3
    divu a0, s0, t0
    call print_u64
    li   t0, 1000000007
    remu a0, s0, t0
    call print_u64
    li   t0, 0xffffffff
    mulw a0, t0, t0
    call print_u64
    li   a0, 7
    li   a7, 93
    ecall

print_u64:
    addi sp, sp, -32
    addi t2, sp, 32
    li   t1, '\n'
    addi t2, t2, -1
    sb   t1, 0(t2)
    li   t1, 10
1:  remu t3, a0, t1
    divu a0, a0, t1
    addi t3, t3, '0'
    addi t2, t2, -1
    sb   t3, 0(t2)
    bnez a0, 1b
    li   a0, 1
    mv   a1, t2
    addi a2, sp, 32
    sub  a2, a2, t2
    li   a7, 64
    ecall
    addi sp, sp, 32
    ret
