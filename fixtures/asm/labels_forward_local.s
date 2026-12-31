# target: rv32i
# Labels before definition, numeric local labels (Nb/Nf, reused numbers), and dotted local labels.
    j     forward
    beq   a0, a1, .Llocal
1:
    addi  a0, a0, -1
    bnez  a0, 1b
    j     1f
1:
    beqz  a1, 1b
    bnez  a1, 2f
2:  addi  a1, a1, 1
.Llocal:
    j     2b
forward: nop
label_with_digits_9: label_on_same_line: addi a2, a2, 1
    j     label_on_same_line
