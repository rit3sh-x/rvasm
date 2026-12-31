# target: rv32if_zicsr
# Every RV32F instruction, with explicit and default rounding modes.
    flw      ft0, 0(a0)
    flw      fa0, -4(sp)
    fsw      fs0, 8(a0)
    fmadd.s  fa0, fa1, fa2, fa3
    fmsub.s  fa0, fa1, fa2, fa3, rne
    fnmsub.s ft0, ft1, ft2, ft3, rtz
    fnmadd.s ft0, ft1, ft2, ft3, rdn
    fadd.s   fa0, fa1, fa2
    fadd.s   fa0, fa1, fa2, rup
    fsub.s   fa0, fa1, fa2, rmm
    fmul.s   fa0, fa1, fa2, dyn
    fdiv.s   fa0, fa1, fa2
    fsqrt.s  fa0, fa1
    fsgnj.s  fa0, fa1, fa2
    fsgnjn.s fa0, fa1, fa2
    fsgnjx.s fa0, fa1, fa2
    fmin.s   fa0, fa1, fa2
    fmax.s   fa0, fa1, fa2
    fcvt.w.s  a0, fa0
    fcvt.w.s  a0, fa0, rtz
    fcvt.wu.s a0, fa0, rtz
    fmv.x.w   a0, fa0
    feq.s     a0, fa0, fa1
    flt.s     a0, fa0, fa1
    fle.s     a0, fa0, fa1
    fclass.s  a0, fa0
    fcvt.s.w  fa0, a0
    fcvt.s.wu fa0, a0, rne
    fmv.w.x   fa0, a0
    fadd.s    f31, f0, f15
