# target: rv64i_zba_zbb
# Pseudo-instructions that become single instructions once Zba/Zbb are enabled.
    zext.w a0, a1
    zext.h a0, a1
    zext.b a0, a1
    sext.b a0, a1
    sext.h a0, a1
    sext.w a0, a1
