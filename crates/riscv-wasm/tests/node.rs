#![cfg(target_arch = "wasm32")]

use js_sys::{Array, Reflect, Uint8Array};
use riscv_wasm::{Simulator, assemble, build_elf, list_targets, vocabulary};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_test::wasm_bindgen_test;

fn get(value: &JsValue, key: &str) -> JsValue {
    Reflect::get(value, &JsValue::from_str(key)).expect("object")
}

fn index(value: &JsValue, i: u32) -> JsValue {
    value.dyn_ref::<Array>().expect("array").get(i)
}

#[wasm_bindgen_test]
fn assemble_returns_contract_shapes() {
    let result: JsValue = assemble("_start: addi a0, a0, 1\n.data\n.byte 7\n", "rv32i")
        .expect("known target")
        .into();
    assert_eq!(get(&result, "ok"), JsValue::TRUE);
    let data = index(&get(&result, "sections"), 1);
    let bytes = get(&data, "bytes")
        .dyn_into::<Uint8Array>()
        .expect("Uint8Array");
    assert_eq!(bytes.to_vec(), [7]);
    assert_eq!(
        get(&data, "address").as_f64(),
        Some(f64::from(0x1000_0000u32))
    );
    let line = index(&get(&result, "listing"), 0);
    assert_eq!(get(&line, "hex").as_string().as_deref(), Some("00150513"));

    let bad: JsValue = assemble("addx a0, a0, 1\n", "rv32i")
        .expect("known target")
        .into();
    let diagnostic = index(&get(&bad, "diagnostics"), 0);
    assert!(get(&diagnostic, "help").is_null() || get(&diagnostic, "help").is_string());
    assert_eq!(
        get(&get(&diagnostic, "range"), "column").as_f64(),
        Some(1.0)
    );
    assert!(assemble("nop", "rv128z").is_err());
}

#[wasm_bindgen_test]
fn simulator_runs_and_reports_null_fields() {
    let targets = list_targets().expect("targets");
    assert_eq!(targets.len(), 8);
    let config =
        js_sys::JSON::parse(r#"{"pipeline":true,"forwarding":true,"branchPrediction":"2-bit"}"#)
            .expect("json");
    let mut sim = Simulator::create(
        "li a0, 5\nli a7, 93\necall\n",
        "rv32i",
        tsify::Ts::new_unchecked(config.clone()),
    )
    .expect("assembles");
    let start: JsValue = sim.snapshot().expect("snapshot").into();
    assert!(get(&start, "exitCode").is_null());
    assert!(get(&start, "fregisters").is_null());
    let end: JsValue = sim.run(1000).expect("snapshot").into();
    assert_eq!(get(&end, "exitCode").as_f64(), Some(5.0));
    assert_eq!(get(&end, "haltReason").as_string().as_deref(), Some("exit"));

    let error = Simulator::create("j nowhere\n", "rv32i", tsify::Ts::new_unchecked(config))
        .expect_err("undefined symbol");
    assert_eq!(
        get(&error, "diagnostics")
            .dyn_ref::<Array>()
            .map(Array::length),
        Some(1)
    );
}

#[wasm_bindgen_test]
fn build_elf_writes_an_executable_or_throws_diagnostics() {
    let source = "_start: li a0, 3\nli a7, 93\necall\n";
    let rv32 = build_elf(source, "rv32i").expect("assembles");
    assert_eq!(&rv32[..5], b"\x7fELF\x01");
    let rv64 = build_elf(source, "rv64gc").expect("assembles");
    assert_eq!(&rv64[..5], b"\x7fELF\x02");

    let error = build_elf("j nowhere\n", "rv32i").expect_err("undefined symbol");
    assert!(get(&error, "message").is_string());
    assert_eq!(
        get(&error, "diagnostics")
            .dyn_ref::<Array>()
            .map(Array::length),
        Some(1)
    );
    let unknown = build_elf(source, "rv128z").expect_err("unknown target");
    assert!(unknown.is_instance_of::<js_sys::Error>());
}

#[wasm_bindgen_test]
fn vocabulary_lists_assembler_words() {
    let words: JsValue = vocabulary("rv32i").expect("known target").into();
    let has = |key: &str, word: &str| {
        get(&words, key)
            .dyn_ref::<Array>()
            .expect("array")
            .includes(&JsValue::from_str(word), 0)
    };
    assert!(has("pseudos", "li") && !has("pseudos", "sext.w"));
    assert!(has("directives", ".asciz") && has("optionArgs", "push"));
    assert!(has("relocOperators", "%pcrel_lo"));
}
