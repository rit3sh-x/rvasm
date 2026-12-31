# target: rv32i
# write(1, msg, len) via a7=64, then exit(42) via a7=93.
    .globl _start
_start:
    li   a0, 1
    la   a1, msg
    li   a2, msg_end - msg
    li   a7, 64
    ecall
    li   a0, 1
    la   a1, second
    li   a2, 6
    li   a7, 64
    ecall
    li   a0, 42
    li   a7, 93
    ecall
.data
msg:    .ascii "Hello, RISC-V!\n"
msg_end:
second: .ascii "bye!\n\n"
