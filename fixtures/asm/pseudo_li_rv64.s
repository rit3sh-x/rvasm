# target: rv64i
# li on RV64 follows RISCVMatInt for the base ISA: lui/addiw/addi/slli chains, trailing-zero
# and leading-zero tricks, and the worst-case 8-instruction constants.
    li a0, 0
    li a0, -1
    li a0, 2047
    li a0, 0x12345678
    li a0, 0x7fffffff
    li a0, 0x80000000
    li a0, 0xffffffff
    li a0, -0x80000000
    li a0, 0x100000000
    li a0, 0x123456789
    li a0, 0x7fffffffffffffff
    li a0, 0x8000000000000000
    li a0, 0xffffffff00000000
    li a0, 0x0000ffff00000000
    li a0, 0x1234567890abcdef
    li a0, 0xfedcba9876543210
    li a0, 0x8000000080000001
    li a0, 0xdeadbeefcafebabe
    li a0, 0x00000fffffffffff
    li a0, 0x1000000000000800
    li a0, -0x123456789
    li a0, 0x40000000000
