# target: rv32i
# .equ/.set constants (including redefinition with .set and expressions over earlier symbols), .globl/.local/.weak bindings.
    .equ  SIZE, 16
    .set  COUNT, 3
    .equ  TOTAL, SIZE * COUNT
    .globl main
    .weak  helper
    .local private
main:
    addi a0, zero, SIZE
    addi a1, zero, COUNT
    addi a2, zero, TOTAL
    li   a3, TOTAL << 8
    .set COUNT, 5
    addi a1, zero, COUNT
    lw   a4, SIZE(sp)
    jal  helper
helper:
    jal  private
private:
    ret
SIZE2 = SIZE + 1
    addi a5, zero, SIZE2
.data
    .word SIZE, COUNT, TOTAL
    .word main, helper
