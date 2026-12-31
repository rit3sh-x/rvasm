# target: rv32imc
# Bubble sort of signed words in .data, in place; prints the array before and after, exits with the swap count.
_start:
    call print_array
    la   a0, array
    li   a1, 10
    call bubble_sort
    mv   s0, a0
    call print_array
    mv   a0, s0
    li   a7, 93
    ecall

# a0 = base, a1 = count -> a0 = swaps
bubble_sort:
    li   t6, 0
    addi a1, a1, -1
outer:
    blez a1, sorted
    mv   t0, a0
    li   t1, 0
    li   t5, 0
inner:
    lw   t2, 0(t0)
    lw   t3, 4(t0)
    ble  t2, t3, no_swap
    sw   t3, 0(t0)
    sw   t2, 4(t0)
    addi t6, t6, 1
    li   t5, 1
no_swap:
    addi t0, t0, 4
    addi t1, t1, 1
    blt  t1, a1, inner
    beqz t5, sorted
    addi a1, a1, -1
    j    outer
sorted:
    mv   a0, t6
    ret

print_array:
    addi sp, sp, -16
    sw   ra, 12(sp)
    sw   s0, 8(sp)
    sw   s1, 4(sp)
    la   s0, array
    addi s1, s0, 40
1:  lw   a0, 0(s0)
    call print_int
    addi s0, s0, 4
    li   a0, ' '
    bne  s0, s1, 2f
    li   a0, '\n'
2:  call print_char
    bne  s0, s1, 1b
    lw   ra, 12(sp)
    lw   s0, 8(sp)
    lw   s1, 4(sp)
    addi sp, sp, 16
    ret

print_int:
    addi sp, sp, -16
    addi t0, sp, 16
    mv   t2, t0
    mv   t4, a0
    bgez a0, 1f
    neg  a0, a0
1:  li   t1, 10
2:  remu t3, a0, t1
    divu a0, a0, t1
    addi t3, t3, '0'
    addi t2, t2, -1
    sb   t3, 0(t2)
    bnez a0, 2b
    bgez t4, 3f
    li   t3, '-'
    addi t2, t2, -1
    sb   t3, 0(t2)
3:  li   a0, 1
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
.data
array: .word 64, -3, 25, 12, 22, 11, 0, 90, -45, 7
