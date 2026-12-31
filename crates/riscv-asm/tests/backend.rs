//! Back-end unit tests. Every expected encoding and byte image here was
//! produced by the LLVM 18 oracle.

use riscv_asm::{ErrorKind, IsaConfig, Program, Severity, assemble};

fn target(name: &str) -> IsaConfig {
    name.parse()
        .unwrap_or_else(|e| panic!("bad target {name}: {e}"))
}

fn run(name: &str, source: &str) -> Program {
    assemble(source, &target(name))
}

/// Text words in address order, as the golden format prints them.
fn words(program: &Program) -> Vec<String> {
    program
        .to_hex()
        .lines()
        .take_while(|l| !l.starts_with('['))
        .filter_map(|l| l.split_once(": ").map(|(_, w)| w.to_owned()))
        .collect()
}

fn ok(name: &str, source: &str) -> Program {
    let program = run(name, source);
    let messages: Vec<&str> = program
        .diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert!(program.is_ok(), "{name}: `{source}` failed: {messages:?}");
    program
}

fn kinds(program: &Program) -> Vec<ErrorKind> {
    program
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .filter_map(|d| d.kind)
        .collect()
}

#[test]
fn pseudo_instructions_expand_like_llvm() {
    let cases: &[(&str, &str, &str)] = &[
        ("rv32i", "x: nop", "00000013"),
        ("rv32i", "x: mv a0, a1", "00058513"),
        ("rv32i", "x: not a0, a1", "fff5c513"),
        ("rv32i", "x: neg a0, a1", "40b00533"),
        ("rv32i", "x: seqz a0, a1", "0015b513"),
        ("rv32i", "x: snez a0, a1", "00b03533"),
        ("rv32i", "x: sltz a0, a1", "0005a533"),
        ("rv32i", "x: sgtz a0, a1", "00b02533"),
        ("rv32i", "x: zext.b a0, a1", "0ff5f513"),
        ("rv32i", "x: add a0, a1, 5", "00558513"),
        ("rv32i", "x: and a0, a1, (12)", "00c5f513"),
        ("rv32i", "x: beqz a0, x", "00050063"),
        ("rv32i", "x: bnez a0, x", "00051063"),
        ("rv32i", "x: blez a0, x", "00a05063"),
        ("rv32i", "x: bgez a0, x", "00055063"),
        ("rv32i", "x: bltz a0, x", "00054063"),
        ("rv32i", "x: bgtz a0, x", "00a04063"),
        ("rv32i", "x: bgt a0, a1, x", "00a5c063"),
        ("rv32i", "x: ble a0, a1, x", "00a5d063"),
        ("rv32i", "x: bgtu a0, a1, x", "00a5e063"),
        ("rv32i", "x: bleu a0, a1, x", "00a5f063"),
        ("rv32i", "x: j x", "0000006f"),
        ("rv32i", "x: jal x", "000000ef"),
        ("rv32i", "x: jr a0", "00050067"),
        ("rv32i", "x: jalr a0", "000500e7"),
        ("rv32i", "x: jalr ra, 4(a0)", "004500e7"),
        ("rv32i", "x: ret", "00008067"),
        ("rv32i", "x: call x", "00000097 000080e7"),
        ("rv32i", "x: tail x", "00000317 00030067"),
        ("rv32i", "x: la a0, x", "00000517 00050513"),
        ("rv32i", "x: lla a0, x", "00000517 00050513"),
        ("rv32i", "x: lw a0, x", "00000517 00052503"),
        ("rv32i", "x: lbu a0, x", "00000517 00054503"),
        ("rv32i", "x: sw a0, x, t0", "00000297 00a2a023"),
        ("rv32i", "x: sb a0, x, t0", "00000297 00a28023"),
        ("rv32i", "x: li a0, 0", "00000513"),
        ("rv32i", "x: li a0, -2048", "80000513"),
        ("rv32i", "x: li a0, 2048", "00100513 00b51513"),
        ("rv32i", "x: li a0, 0x12345678", "12345537 67850513"),
        ("rv32i", "x: li a0, 0xffffffff", "fff00513"),
        ("rv32i", "x: li a0, 0x80000000", "80000537"),
        ("rv32i", "x: li a0, 0x7ffff800", "80000537 80050513"),
        ("rv32i", "x: fence", "0ff0000f"),
        ("rv32i", "x: unimp", "c0001073"),
        ("rv32i_zicsr", "x: csrr a0, mstatus", "30002573"),
        ("rv32i_zicsr", "x: csrw mtvec, a0", "30551073"),
        ("rv32i_zicsr", "x: csrs mie, a0", "30452073"),
        ("rv32i_zicsr", "x: csrc mie, a0", "30453073"),
        ("rv32i_zicsr", "x: csrwi mscratch, 5", "3402d073"),
        ("rv32i_zicsr", "x: csrsi mstatus, 8", "30046073"),
        ("rv32i_zicsr", "x: csrci mstatus, 8", "30047073"),
        ("rv32i_zicsr", "x: csrw 0x7c0, a0", "7c051073"),
        ("rv32i_zicsr", "x: rdcycle a0", "c0002573"),
        ("rv32i_zicsr", "x: rdcycleh a0", "c8002573"),
        ("rv32i_zicsr", "x: rdtime a0", "c0102573"),
        ("rv32i_zicsr", "x: rdtimeh a0", "c8102573"),
        ("rv32i_zicsr", "x: rdinstret a0", "c0202573"),
        ("rv32i_zicsr", "x: rdinstreth a0", "c8202573"),
        ("rv64i", "x: negw a0, a1", "40b0053b"),
        ("rv64i", "x: sext.w a0, a1", "0005851b"),
        (
            "rv64i",
            "x: li a0, 0x123456789abcdef0",
            "00247537 8ad5051b 00e51513 c4d50513 00c51513 5e750513 00d51513 ef050513",
        ),
        ("rv64i", "x: li a0, -1", "fff00513"),
        ("rv64i", "x: li a0, 0xffffffff", "fff00513 02055513"),
        ("rv64i", "x: li a0, 0x8000000000000000", "fff00513 03f51513"),
        (
            "rv64i",
            "x: li a0, 0x00ff00ff00ff00ff",
            "00ff0537 0ff5051b 01051513 0ff50513 01051513 0ff50513",
        ),
        ("rv64i", "x: ld a0, x", "00000517 00053503"),
        ("rv64i", "x: sd a0, x, t0", "00000297 00a2b023"),
        ("rv64i_zicsr", "x: rdcycle a0", "c0002573"),
        ("rv32imfc_zicsr", "x: fmv.s fa0, fa1", "20b58553"),
        ("rv32imfc_zicsr", "x: fabs.s fa0, fa1", "20b5a553"),
        ("rv32imfc_zicsr", "x: fneg.s fa0, fa1", "20b59553"),
        ("rv32imfc_zicsr", "x: frcsr a0", "00302573"),
        ("rv32imfc_zicsr", "x: fscsr a0, a1", "00359573"),
        ("rv32imfc_zicsr", "x: fscsr a1", "00359073"),
        ("rv32imfc_zicsr", "x: frrm a0", "00202573"),
        ("rv32imfc_zicsr", "x: fsrm a1", "00259073"),
        ("rv32imfc_zicsr", "x: frflags a0", "00102573"),
        ("rv32imfc_zicsr", "x: fsflags a1", "00159073"),
        ("rv32imfc_zicsr", "x: flw fa0, x, t0", "00000297 0002a507"),
        ("rv32imfc_zicsr", "x: fsw fa0, x, t0", "00000297 00a2a027"),
        ("rv32imfc_zicsr", "x: unimp", "0000"),
        ("rv32imfc_zicsr", "x: li a0, 31", "457d"),
        ("rv32imfc_zicsr", "x: mv a0, a1", "852e"),
        ("rv32imfc_zicsr", "x: j x", "a001"),
        ("rv32imfc_zicsr", "x: jal x", "2001"),
        ("rv32imfc_zicsr", "x: beqz a0, x", "c101"),
        ("rv32imfc_zicsr", "x: bnez s1, x", "e081"),
        ("rv32imfc_zicsr", "x: ret", "8082"),
        ("rv64gc", "x: fmv.d fa0, fa1", "22b58553"),
        ("rv64gc", "x: fabs.d fa0, fa1", "22b5a553"),
        ("rv64gc", "x: fneg.d fa0, fa1", "22b59553"),
        ("rv64gc", "x: fld fa0, x, t0", "00000297 0002b507"),
        ("rv64gc", "x: fsd fa0, x, t0", "00000297 00a2b027"),
        ("rv64gc", "x: jal x", "000000ef"),
        ("rv64gc", "x: li a0, 0x1000", "6505"),
        ("rv64gc", "x: fcvt.w.s a0, fa0, rtz", "c0051553"),
    ];
    for &(name, source, expected) in cases {
        let program = ok(name, source);
        assert_eq!(words(&program).join(" "), expected, "{name}: {source}");
    }
}

#[test]
fn data_directives_emit_llvm_bytes() {
    let cases: &[(&str, &str)] = &[
        (".byte 1, -1, 255", "[.data]|10000000: 01 ff ff"),
        (".half 0x1234, -2", "[.data]|10000000: 34 12 fe ff"),
        (
            ".2byte 7\n.4byte 8\n.8byte 9",
            "[.data]|10000000: 07 00 08 00 00 00 09 00 00 00 00 00 00 00",
        ),
        (
            ".word 0x12345678\n.long -1",
            "[.data]|10000000: 78 56 34 12 ff ff ff ff",
        ),
        (
            ".quad 1\n.dword 2",
            "[.data]|10000000: 01 00 00 00 00 00 00 00 02 00 00 00 00 00 00 00",
        ),
        (
            ".ascii \"ab\"\n.asciz \"c\"\n.string \"d\"",
            "[.data]|10000000: 61 62 63 00 64 00",
        ),
        (
            ".float 1.5\n.double -2.0",
            "[.data]|10000000: 00 00 c0 3f 00 00 00 00 00 00 00 c0",
        ),
        (".zero 3\n.byte 1", "[.data]|10000000: 00 00 00 01"),
        (".space 2, 0xaa\n.skip 1, 3", "[.data]|10000000: aa aa 03"),
        (".fill 2, 2, 0x1234", "[.data]|10000000: 34 12 34 12"),
        (".fill 3", "[.data]|10000000: 00 00 00"),
        (
            ".byte 1\n.balign 4\n.byte 2",
            "[.data]|10000000: 01 00 00 00 02",
        ),
        (
            ".byte 1\n.p2align 3, 0xee\n.byte 2",
            "[.data]|10000000: 01 ee ee ee ee ee ee ee 02",
        ),
        (
            ".byte 1\n.align 2\n.byte 2",
            "[.data]|10000000: 01 00 00 00 02",
        ),
        (
            ".byte 1\n.balign 8, 0x55, 3\n.byte 2",
            "[.data]|10000000: 01 02",
        ),
        (
            ".equ A, 3\n.set B, A * 2\n.word A, B",
            "[.data]|10000000: 03 00 00 00 06 00 00 00",
        ),
        (
            ".set C, 1\n.word C\n.set C, C + 1\n.word C",
            "[.data]|10000000: 01 00 00 00 02 00 00 00",
        ),
        (".equiv D, 5\n.word D", "[.data]|10000000: 05 00 00 00"),
        (
            ".word 1 < 2, 1 && 2, 16 >> 2, -7 / 2, -7 % 2, !0, 3 == 3, 1 || 0",
            "[.data]|10000000: ff ff ff ff 01 00 00 00 04 00 00 00 fd ff ff ff|10000010: ff ff ff ff 01 00 00 00 ff ff ff ff 01 00 00 00",
        ),
        (
            ".if 1\n.word 1\n.else\n.word 2\n.endif",
            "[.data]|10000000: 01 00 00 00",
        ),
        (
            ".if 0\n.word 1\n.elseif 1\n.word 3\n.endif",
            "[.data]|10000000: 03 00 00 00",
        ),
        (
            ".ifdef Q\n.word 1\n.endif\n.ifndef Q\n.word 2\n.endif",
            "[.data]|10000000: 02 00 00 00",
        ),
        (
            "a: .word b - a\nb: .word a",
            "[.data]|10000000: 04 00 00 00 00 00 00 10",
        ),
        (".uleb128 300\n.sleb128 -2", "[.data]|10000000: ac 02 7e"),
        (
            ".section .rodata\n.word 4\n.data\n.word 5",
            "[.data]|10000000: 05 00 00 00|[.rodata]|10000004: 04 00 00 00",
        ),
        (
            ".pushsection .rodata\n.word 4\n.popsection\n.word 5",
            "[.data]|10000000: 05 00 00 00|[.rodata]|10000004: 04 00 00 00",
        ),
        (
            ".section .rodata\n.word 4\n.previous\n.word 5",
            "[.data]|10000000: 05 00 00 00|[.rodata]|10000004: 04 00 00 00",
        ),
        (
            ".word 1\n.org 8\n.word 2",
            "[.data]|10000000: 01 00 00 00 00 00 00 00 02 00 00 00",
        ),
    ];
    for &(body, expected) in cases {
        let program = ok("rv32i", &format!("    nop\n.data\n{body}\n"));
        let hex = program.to_hex();
        let data: Vec<&str> = hex.lines().skip_while(|l| !l.starts_with('[')).collect();
        assert_eq!(data.join("|"), expected, "{body}");
    }
}

#[test]
fn debug_directives_are_ignored_silently() {
    let program = ok(
        "rv32i",
        ".file \"x.c\"\n.loc 1 2 3\n.cfi_startproc\nnop\n.cfi_def_cfa_offset 16\n.cfi_endproc\n",
    );
    assert!(program.diagnostics.is_empty(), "{:?}", program.diagnostics);
    assert_eq!(words(&program), ["00000013"]);
}

#[test]
fn directive_errors_carry_kinds() {
    let cases: &[(&str, ErrorKind)] = &[
        (".include \"x.s\"", ErrorKind::Unsupported),
        (".incbin \"x.bin\"", ErrorKind::Unsupported),
        (".bogus 1", ErrorKind::UnknownDirective),
        (".equiv E, 1\n.equiv E, 2", ErrorKind::DuplicateSymbol),
        ("L: nop\n.set L, 3", ErrorKind::DuplicateSymbol),
        (".word later\n.text", ErrorKind::UndefinedSymbol),
        (".byte 256", ErrorKind::ImmediateOutOfRange),
    ];
    for &(source, kind) in cases {
        assert_eq!(kinds(&run("rv32i", source)), [kind], "{source}");
    }
}

#[test]
fn set_is_redefinable() {
    let program = ok("rv32i", ".set V, 1\n.set V, 2\naddi a0, zero, V\n");
    assert_eq!(words(&program), ["00200513"]);
}

#[test]
fn option_rvc_and_norvc_toggle_compression() {
    let program = ok(
        "rv32ic",
        "addi a0, a0, 1\n.option norvc\naddi a0, a0, 1\n.option rvc\naddi a0, a0, 1\n",
    );
    assert_eq!(words(&program), ["0505", "00150513", "0505"]);
    let program = ok(
        "rv32i",
        ".option push\n.option rvc\naddi a0, a0, 1\n.option pop\naddi a0, a0, 1\n",
    );
    assert_eq!(words(&program), ["0505", "00150513"]);
    assert_eq!(
        kinds(&run("rv32ic", ".option norvc\nc.nop\n")),
        [ErrorKind::ExtensionNotEnabled]
    );
}

#[test]
fn insn_directive_encodes_each_format() {
    let program = ok(
        "rv32i",
        "x: .insn r 0x33, 0, 0, a0, a1, a2\n.insn i 0x13, 0, a0, a1, -3\n.insn u 0x37, a0, 0x12345\n.insn b 0x63, 0, a0, a1, x\n.insn j 0x6f, ra, x\n",
    );
    assert_eq!(
        words(&program),
        ["00c58533", "ffd58513", "12345537", "feb50ae3", "ff1ff0ef"]
    );
}

#[test]
fn text_alignment_pads_with_compressed_aware_nops() {
    let program = ok("rv32ic", "c.nop\n.balign 8\nc.nop\n");
    assert_eq!(words(&program), ["0001", "0001", "00000013", "0001"]);
}

#[test]
fn relaxation_matches_llvm_at_range_boundaries() {
    let forward = |t: &str, branch: &str, nops: u32, nop: &str| {
        format!("# target: {t}\n    {branch}\n    .rept {nops}\n    {nop}\n    .endr\nL:\n")
    };
    let backward = |t: &str, branch: &str, nops: u32, nop: &str| {
        format!("L:\n    .rept {nops}\n    {nop}\n    .endr\n    {branch}\n")
            .replace("L:\n", &format!("# target: {t}\nL:\n"))
    };
    let cases: &[(&str, bool, &str, u32, &str)] = &[
        ("rv32ic", true, "beqz a0, L", 126, "cd7d"),
        ("rv32ic", true, "beqz a0, L", 127, "10050163"),
        ("rv32ic", false, "beqz a0, L", 128, "d101"),
        ("rv32ic", false, "beqz a0, L", 129, "ee050fe3"),
        ("rv32ic", true, "j L", 1023, "0030006f"),
        ("rv32ic", true, "j L", 1024, "0050006f"),
        ("rv32ic", false, "j L", 1024, "b001"),
        ("rv32ic", false, "j L", 1025, "ffeff06f"),
        ("rv32ic", true, "beq a0, a1, L", 2045, "7eb50fe3"),
        ("rv32ic", true, "beq a0, a1, L", 2046, "00b51463 0000106f"),
        ("rv32ic", true, "beqz a0, L", 2046, "e119 0000106f"),
        ("rv32ic", true, "beqz a0, L", 2047, "e119 0020106f"),
        ("rv32ic", true, "bne a0, zero, L", 2047, "c119 0020106f"),
        ("rv32ic", true, "blt a0, a1, L", 2046, "00b55463 0000106f"),
        ("rv32ic", false, "beq a0, a1, L", 2048, "80b50063"),
        ("rv32ic", false, "beq a0, a1, L", 2049, "00b51463 ffbfe06f"),
        ("rv32i", true, "beq a0, a1, L", 1022, "7eb50ee3"),
        ("rv32i", true, "beq a0, a1, L", 1023, "00b51463 0000106f"),
        ("rv32i", false, "beq a0, a1, L", 1024, "80b50063"),
        ("rv32i", false, "beq a0, a1, L", 1025, "00b51463 ff9fe06f"),
    ];
    for &(t, is_forward, branch, nops, expected) in cases {
        let nop = if t.contains('c') { "c.nop" } else { "nop" };
        let source = if is_forward {
            forward(t, branch, nops, nop)
        } else {
            backward(t, branch, nops, nop)
        };
        let program = ok(t, &source);
        let got: Vec<String> = words(&program)
            .into_iter()
            .filter(|w| w != "0001" && w != "00000013")
            .collect();
        assert_eq!(got.join(" "), expected, "{t} {branch} over {nops} nops");
    }
}

#[test]
fn global_targets_take_the_long_form() {
    let program = ok("rv32ic", ".globl g\nbeqz a0, g\ng: nop\n");
    assert_eq!(words(&program)[..2], ["e119", "0040006f"]);
}

#[test]
fn jal_beyond_one_mebibyte_is_an_error() {
    let program = run("rv32i", "jal far\n.zero 0x100000\nfar: nop\n");
    assert_eq!(kinds(&program), [ErrorKind::BranchOutOfRange]);
}

#[test]
fn diagnostics_help_with_ranges_and_suggestions() {
    let program = run("rv32i", "addi a0, a0, 4096\n");
    let help = &program
        .diagnostics
        .iter()
        .next()
        .map(|d| d.help.clone())
        .unwrap_or_default();
    assert!(help.iter().any(|h| h.contains("[-2048, 2047]")), "{help:?}");
    let program = run("rv32i", "addd a0, a0, a1\n");
    let help = &program
        .diagnostics
        .iter()
        .next()
        .map(|d| d.help.clone())
        .unwrap_or_default();
    assert!(help.iter().any(|h| h.contains("add")), "{help:?}");
    let program = run("rv32i", "mul a0, a0, a1\n");
    let help = &program
        .diagnostics
        .iter()
        .next()
        .map(|d| d.help.clone())
        .unwrap_or_default();
    assert!(
        help.iter().any(|h| h.contains('M') || h.contains("rv32im")),
        "{help:?}"
    );
}

#[test]
fn renderers_agree_on_the_image() {
    let program = ok(
        "rv32ic",
        ".globl _start\n_start: li a0, 1\nla a1, d\nret\n.data\nd: .word 7\n.bss\n.zero 8\n",
    );
    assert_eq!(program.entry, 0);
    let text = ok("rv32ic", "li a0, 1\n.balign 8\nret\n").flat_image();
    assert_eq!(text.base, 0);
    assert_eq!(
        text.bytes,
        [0x05, 0x45, 0x01, 0x00, 0x13, 0x00, 0x00, 0x00, 0x82, 0x80]
    );
    assert!(program.to_listing().contains("la a1, d"));
    let mc = program.to_mc();
    assert!(mc.contains("<END_OF_TEXT>"), "{mc}");
    assert_eq!(program.symbol("d").map(|s| s.value), Some(0x1000_0000));
    assert_eq!(
        program.section(".bss").map(|s| (s.address, s.size)),
        Some((0x1000_0004, 8))
    );
}
