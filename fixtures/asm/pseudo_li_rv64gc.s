# target: rv64gc
# The same li expansions with C enabled: each step compresses independently (c.li, c.lui, c.addiw, c.slli).
    li a0, 5
    li a0, -32
    li a0, 0x1f000
    li a0, 0x12345678
    li a0, 0x100000000
    li a0, 0x1234567890abcdef
    li s1, -1
    li s1, 0xffffffff
