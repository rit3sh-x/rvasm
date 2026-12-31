# target: rv64i
# Expression evaluation is 64-bit, '>>' is a logical shift, '/' and '%' truncate toward zero.
# -1024 >> 2 is 0x3fffffffffffff00, which li builds as addi -1021 then srli 2.
    li a0, -1024 >> 2
    li a1, -1 >> 60
    li a2, -7 / 2
    li a3, -7 % 2
    li a4, 1 << 63
    li a5, ~0 << 12
