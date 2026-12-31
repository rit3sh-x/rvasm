# target: rv64ifd_zicsr
# RV64D plus the RV64-only F/D conversions.
    fld      fa0, 0(a0)
    fsd      fs11, -8(sp)
    fmadd.d  fa0, fa1, fa2, fa3
    fmsub.d  fa0, fa1, fa2, fa3
    fnmsub.d fa0, fa1, fa2, fa3
    fnmadd.d fa0, fa1, fa2, fa3, rtz
    fadd.d   fa0, fa1, fa2
    fsub.d   fa0, fa1, fa2
    fmul.d   fa0, fa1, fa2
    fdiv.d   fa0, fa1, fa2, rdn
    fsqrt.d  fa0, fa1
    fsgnj.d  fa0, fa1, fa2
    fsgnjn.d fa0, fa1, fa2
    fsgnjx.d fa0, fa1, fa2
    fmin.d   fa0, fa1, fa2
    fmax.d   fa0, fa1, fa2
    fcvt.s.d fa0, fa1
    fcvt.d.s fa0, fa1
    feq.d    a0, fa0, fa1
    flt.d    a0, fa0, fa1
    fle.d    a0, fa0, fa1
    fclass.d a0, fa0
    fcvt.w.d  a0, fa0, rtz
    fcvt.wu.d a0, fa0, rtz
    fcvt.d.w  fa0, a0
    fcvt.d.wu fa0, a0
    fcvt.l.d  a0, fa0, rtz
    fcvt.lu.d a0, fa0, rtz
    fcvt.d.l  fa0, a0
    fcvt.d.lu fa0, a0, rne
    fmv.x.d   a0, fa0
    fmv.d.x   fa0, a0
    fcvt.l.s  a0, fa0, rtz
    fcvt.lu.s a0, fa0
    fcvt.s.l  fa0, a0
    fcvt.s.lu fa0, a0
