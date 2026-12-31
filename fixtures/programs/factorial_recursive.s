# target: rv32imc
# Recursive factorial that saves ra and n on the stack each frame. Prints n! for n = 0..12, exits with 5! = 120.
_start:
    li   s0, 0
    li   s1, 13
next:
    mv   a0, s0
    call print_uint
    la   a0, sep
    li   a1, 4
    call print_buf
    mv   a0, s0
    call fact
    call print_uint
    li   a0, '\n'
    call print_char
    addi s0, s0, 1
    blt  s0, s1, next
    li   a0, 5
    call fact
    li   a7, 93
    ecall

# a0 = n -> a0 = n!
fact:
    li   t0, 2
    blt  a0, t0, 1f
    addi sp, sp, -16
    sw   ra, 12(sp)
    sw   a0, 8(sp)
    addi a0, a0, -1
    call fact
    lw   t1, 8(sp)
    mul  a0, a0, t1
    lw   ra, 12(sp)
    addi sp, sp, 16
    ret
1:  li   a0, 1
    ret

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

# a0 = buffer, a1 = length
print_buf:
    mv   a2, a1
    mv   a1, a0
    li   a0, 1
    li   a7, 64
    ecall
    ret
.data
sep: .ascii "! = "
