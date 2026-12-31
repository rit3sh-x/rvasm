# target: rv32i
# Every data-emitting and alignment directive, in .data so the golden shows exact bytes and padding.
    nop
.data
b:  .byte 1, 2, 0xff, -1, 'z'
h:  .half 0x1234, -2
    .2byte 0xabcd
    .align 2
w:  .word 0xdeadbeef, -1
    .4byte 7
    .balign 8
d:  .dword 0x0123456789abcdef
    .8byte -2
s1: .ascii "ab\n\t\"\\"
s2: .asciz "xyz"
s3: .string "q"
    .ascii "two", "parts"
z:  .zero 3
sp1: .space 2
sp2: .space 3, 0xaa
f1: .fill 2, 4, 0x11223344
f2: .fill 3, 1, 0x5
f3: .fill 2, 2
    .p2align 3
p:  .byte 9
    .balign 4, 0xee
q:  .byte 8
    .align 4
r:  .byte 7
