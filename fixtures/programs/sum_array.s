# target: rv32im
# Sums signed words from .data and prints the sum, the count and the min/max. Exits with the sum modulo 256.
_start:
    la   t0, values
    lw   t1, count
    li   s0, 0
    lw   s1, 0(t0)
    mv   s2, s1
1:  lw   t2, 0(t0)
    add  s0, s0, t2
    bge  t2, s1, 2f
    mv   s1, t2
2:  ble  t2, s2, 3f
    mv   s2, t2
3:  addi t0, t0, 4
    addi t1, t1, -1
    bnez t1, 1b
    la   a0, s_sum
    mv   a1, s0
    call print_labeled
    la   a0, s_min
    mv   a1, s1
    call print_labeled
    la   a0, s_max
    mv   a1, s2
    call print_labeled
    andi a0, s0, 0xff
    li   a7, 93
    ecall

# a0 = 4-char label, a1 = signed value; prints "label value\n"
print_labeled:
    addi sp, sp, -32
    addi t0, sp, 32
    li   t3, '\n'
    addi t2, t0, -1
    sb   t3, 0(t2)
    mv   t4, a1
    bgez a1, 1f
    neg  a1, a1
1:  li   t1, 10
2:  remu t3, a1, t1
    divu a1, a1, t1
    addi t3, t3, '0'
    addi t2, t2, -1
    sb   t3, 0(t2)
    bnez a1, 2b
    bgez t4, 3f
    li   t3, '-'
    addi t2, t2, -1
    sb   t3, 0(t2)
3:  addi t1, a0, 4
4:  addi t1, t1, -1
    lbu  t3, 0(t1)
    addi t2, t2, -1
    sb   t3, 0(t2)
    bne  t1, a0, 4b
    li   a0, 1
    mv   a1, t2
    sub  a2, t0, t2
    li   a7, 64
    ecall
    addi sp, sp, 32
    ret
.data
count:  .word 12
values: .word 5, -17, 300, 42, 0, 9, -100, 77, 1000, -1, 13, 8
s_sum:  .ascii "sum "
s_min:  .ascii "min "
s_max:  .ascii "max "
