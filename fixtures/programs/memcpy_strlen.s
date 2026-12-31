# target: rv32i
# Byte-wise memcpy from .rodata into a .bss buffer, strlen of the copy, then writes the copy. Exits with the length.
_start:
    la   a0, src
    call strlen
    mv   s0, a0
    la   a0, buffer
    la   a1, src
    addi a2, s0, 1
    call memcpy
    la   a0, buffer
    call strlen
    mv   s1, a0
    li   a0, 1
    la   a1, buffer
    mv   a2, s1
    li   a7, 64
    ecall
    mv   a0, s1
    li   a7, 93
    ecall

# a0 = dst, a1 = src, a2 = n -> a0 = dst
memcpy:
    mv   t0, a0
1:  beqz a2, 2f
    lbu  t1, 0(a1)
    sb   t1, 0(t0)
    addi a1, a1, 1
    addi t0, t0, 1
    addi a2, a2, -1
    j    1b
2:  ret

strlen:
    mv   t0, a0
1:  lbu  t1, 0(t0)
    beqz t1, 2f
    addi t0, t0, 1
    j    1b
2:  sub  a0, t0, a0
    ret
.section .rodata
src: .asciz "copied from .rodata into .bss\n"
.bss
buffer: .space 64
