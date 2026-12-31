# target: rv64i
# Absolute symbol values stored as data: .word/.4byte (ABS32) and .dword/.8byte (ABS64), with addends and label differences.
    la a0, table
fn:
    ret
.data
table:
    .dword table
    .8byte fn
    .word  fn + 4
    .4byte table + 8
    .word  end - table
    .half  end - table
    .byte  end - table
end:
