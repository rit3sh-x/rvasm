# target: rv32imc
# Reverses NUL-terminated strings in place with two pointers; prints each before and after. Exits 0.
_start:
    la   s0, strings
    li   s1, 3
1:  mv   a0, s0
    call print_line
    mv   a0, s0
    call reverse
    mv   a0, s0
    call print_line
    mv   a0, s0
    call strlen
    add  s0, s0, a0
    addi s0, s0, 1
    addi s1, s1, -1
    bnez s1, 1b
    li   a0, 0
    li   a7, 93
    ecall

reverse:
    addi sp, sp, -16
    sw   ra, 12(sp)
    sw   a0, 8(sp)
    call strlen
    lw   t0, 8(sp)
    add  t1, t0, a0
    addi t1, t1, -1
1:  bgeu t0, t1, 2f
    lbu  t2, 0(t0)
    lbu  t3, 0(t1)
    sb   t3, 0(t0)
    sb   t2, 0(t1)
    addi t0, t0, 1
    addi t1, t1, -1
    j    1b
2:  lw   ra, 12(sp)
    addi sp, sp, 16
    ret

strlen:
    mv   t0, a0
1:  lbu  t1, 0(t0)
    beqz t1, 2f
    addi t0, t0, 1
    j    1b
2:  sub  a0, t0, a0
    ret

print_line:
    addi sp, sp, -16
    sw   ra, 12(sp)
    sw   a0, 8(sp)
    call strlen
    mv   a2, a0
    lw   a1, 8(sp)
    li   a0, 1
    li   a7, 64
    ecall
    la   a1, newline
    li   a0, 1
    li   a2, 1
    li   a7, 64
    ecall
    lw   ra, 12(sp)
    addi sp, sp, 16
    ret
.data
strings:
    .asciz "stressed"
    .asciz "RISC-V"
    .asciz "a"
newline: .byte '\n'
