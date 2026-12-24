use std::time::{Duration, Instant};

use clockworkdsp_engine::{Graph, RenderOptions, render};
use clockworkdsp_script::*;

fn build(code: &str) -> Result<Graph, ScriptError> {
    run(code, 0, &ScriptLimits::default())
}

fn samples(code: &str, seed: u32) -> Vec<f32> {
    let graph = run(code, seed, &ScriptLimits::default()).unwrap_or_else(|e| panic!("{e}\n{code}"));
    render(&graph, &RenderOptions::default())
        .unwrap()
        .audio
        .channels[0]
        .clone()
}

#[track_caller]
fn fails(code: &str, expected: ErrorCode, line: Option<u32>, part: &str) {
    let error = build(code).unwrap_err();
    assert_eq!((error.code, error.line), (expected, line), "{error}");
    assert!(error.to_string().contains(part), "{error}");
}

#[test]
fn every_documented_example_renders_an_audible_sound() {
    for block in BLOCKS {
        let out = samples(block.example, 0);
        let peak = out.iter().fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(peak > 0.05, "{}: peak {peak}", block.name);
    }
}

#[test]
fn parameter_errors_name_the_range_the_value_and_the_line() {
    let code = "const a = 1\n\nconst x = osc({\n  freq: 50000 })\nexport default scene([at(0, x)])";
    let error = build(code).unwrap_err();
    assert_eq!(
        error.message,
        "osc.freq 10 ile 20000 arasında olmalı, 50000 verildi"
    );
    assert_eq!(error.line, Some(3));
    use ErrorCode::InvalidParameter as P;
    fails(
        "osc({ pitch: 3 })",
        P,
        Some(1),
        "osc.pitch diye bir parametre yok",
    );
    fails("osc({ shape: 'pulse' })", P, Some(1), "\"pulse\" verildi");
    fails("osc({ freq: '440' })", P, Some(1), "metin verildi");
    fails("osc({ freq: NaN })", P, Some(1), "NaN verildi");
    fails(
        "osc({ duration: env([[0, 1]]) })",
        P,
        Some(1),
        "sabit bir sayı",
    );
    fails("osc(440)", P, Some(1), "sayı verildi");
    fails("noise({ seed: 1.5 })", P, Some(1), "tam sayı");
    fails(
        "\nosc()\n  .gain(9)",
        P,
        Some(3),
        "gain.amount 0 ile 4 arasında olmalı, 9 verildi",
    );
    fails("osc().gain(env([[0, 0], [1, 5]]))", P, Some(1), "5 verildi");
    fails("env([[1, 0], [0.5, 0]])", P, Some(1), "azalamaz");
    fails("env([[0, -1]], { curve: 'exp' })", P, Some(1), "negatif");
    fails("env([])", P, Some(1), "en az 1");
    fails("env([1, 2])", P, Some(1), "[[saniye, değer], ...]");
    fails("layer()", P, Some(1), "en az 1");
    fails("layer(3)", P, Some(1), "sayı verildi");
    fails("at(-1, osc())", P, Some(1), "at.time");
    fails(
        "at(osc(), 1)",
        P,
        Some(1),
        "at.time sayı olmalı, sinyal verildi",
    );
    fails("scene([osc()])", P, Some(1), "at(saniye, sinyal)");
    fails("scene(osc())", P, Some(1), "dizisi bekler");
    fails("layer(scene([at(0, osc())]))", P, Some(1), "sahne verildi");
}

#[test]
fn javascript_errors_are_reported() {
    use ErrorCode::ScriptError as S;
    fails(
        "const a = 1\nconst b = = 2",
        S,
        Some(2),
        "JavaScript hatası",
    );
    fails("\nimpact({})", S, Some(2), "impact is not defined");
    fails("osc().reverb({})", S, Some(1), "not a function");
    fails("import x from 'fs'", S, None, "fs");
    fails("throw 'dur'", S, None, "dur");
    fails("await new Promise(() => {})", S, None, "await");
    fails("throw new Error('x'.repeat(100000))", S, Some(1), "xxx");
}

#[test]
fn a_scene_has_to_be_exported() {
    for code in [
        "",
        "osc()",
        "export default osc()",
        "export default 5",
        "export const a = scene([at(0, osc())])",
    ] {
        assert_eq!(
            build(code).unwrap_err().code,
            ErrorCode::InvalidExport,
            "{code}"
        );
    }
}

#[test]
fn nothing_outside_the_sandbox_is_reachable() {
    let names = "['require','process','fetch','setTimeout','console','Date','performance','Deno','Bun','std','os','Uint8Array','Proxy','WeakRef','native','install','XMLHttpRequest']";
    let code = format!(
        "const found = {names}.filter((n) => typeof globalThis[n] !== 'undefined')\nif (found.length) throw new Error(found.join())\nexport default scene([at(0, osc())])"
    );
    build(&code).unwrap();
}

#[test]
fn time_memory_and_stack_limits_stop_the_script() {
    let limits = ScriptLimits {
        max_time: Duration::from_millis(200),
        ..Default::default()
    };
    for code in [
        "while (true) {}",
        "while (true) { try { while (true) {} } catch (e) {} }",
        "/(a+)+$/.test('a'.repeat(40) + 'b')",
    ] {
        let start = Instant::now();
        let error = run(code, 0, &limits).unwrap_err();
        assert_eq!(error.code, ErrorCode::ScriptTimeout, "{error}");
        assert!(start.elapsed() < Duration::from_secs(2));
    }
    // Fails if a dependency ever turns set_memory_limit into a no-op.
    for code in [
        "const a = []; for (;;) a.push('x'.repeat(1e6) + a.length)",
        "const a = []; for (;;) a.push({})",
        "'x'.repeat(1e9)",
    ] {
        let error = build(code).unwrap_err();
        assert!(
            matches!(error.code, ErrorCode::ScriptMemory),
            "{code}: {error}"
        );
    }
    let error = build("function f() { return f() + 1 }\nf()").unwrap_err();
    assert_eq!(error.code, ErrorCode::ScriptStack, "{error}");
}

#[test]
fn node_limit_counts_duplicated_signals_before_building_them() {
    let start = Instant::now();
    fails(
        "let a = osc()\nfor (let i = 0; i < 40; i++)\n  a = layer(a, a)",
        ErrorCode::NodeLimit,
        Some(3),
        "10000 düğüm",
    );
    fails(
        "for (;;) env([[0, 1]])",
        ErrorCode::NodeLimit,
        Some(1),
        "10000 düğüm",
    );
    fails(
        "const p = Array(1000).fill(at(0, osc()))\nfor (;;) scene(p)",
        ErrorCode::NodeLimit,
        Some(2),
        "10000 düğüm",
    );
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[test]
fn long_chains_work() {
    let code = "let s = osc({ duration: 0.01 })\nfor (let i = 0; i < 9000; i++) s = s.gain(1)\nexport default scene([at(0, s)])";
    assert_eq!(samples(code, 0).len(), 480);
}

#[test]
fn duration_limit_applies_to_the_scene_but_not_to_its_tail() {
    fails(
        "const x = osc({ duration: 60 })\nscene([at(61, x)])",
        ErrorCode::DurationLimit,
        Some(2),
        "121.0 saniye",
    );
    build("export default scene([at(60, osc({ duration: 60 }))]).echo()").unwrap();
}

#[test]
fn randomness_only_comes_from_the_seed() {
    let noisy = "export default scene([at(0, noise({ duration: 0.05 }))])";
    assert_eq!(samples(noisy, 1), samples(noisy, 1));
    assert_ne!(samples(noisy, 1), samples(noisy, 2));
    let fixed = "export default scene([at(0, noise({ duration: 0.05, seed: 9 }))])";
    assert_eq!(samples(fixed, 1), samples(fixed, 2));
    let random =
        "export default scene([at(0, osc({ freq: 200 + 800 * Math.random(), duration: 0.05 }))])";
    assert_eq!(samples(random, 1), samples(random, 1));
    assert_ne!(samples(random, 1), samples(random, 2));
}

#[test]
fn copies_of_a_noise_are_identical_but_separate_noises_are_not() {
    let peak = |code: &str| samples(code, 0).iter().fold(0.0f32, |a, b| a.max(b.abs()));
    let copied =
        "const n = noise({ duration: 0.1 }).gain(0.5)\nexport default scene([at(0, layer(n, n))])";
    let single = "export default scene([at(0, noise({ duration: 0.1 }))])";
    assert!((peak(copied) - peak(single)).abs() < 1e-6);
    let two = "const n = () => noise({ duration: 0.1 }).gain(0.5)\nexport default scene([at(0, layer(n(), n()))])";
    assert_ne!(samples(two, 0), samples(single, 0));
}

#[test]
fn hostile_scripts_do_not_panic() {
    for code in [
        "Array.prototype.map = () => [1, 2, 3]\nosc({ freq: 1 })",
        "Object.prototype.toString = null\nosc({ get freq() { return osc({ get freq() { throw 1 } }) } })",
        "const E = env([[0, 1]]).constructor\nosc({ freq: new E(99999) })",
        "const S = osc().constructor\nnew S(12345).gain(1)",
        "const S = osc().constructor\nnew S(-1).gain(1)",
        "const S = osc().constructor\nnew S('x').gain(1)",
        "Array.prototype[Symbol.iterator] = function* () { yield* [1] }\nlayer(osc(), osc())",
        "osc(Object.fromEntries(Array.from({ length: 1e5 }, (_, i) => ['k' + i, i])))",
        "env(Array(1e6).fill([0, 1]))",
        "env([[0, 1e300]])",
        "delete globalThis.scene; scene([])",
    ] {
        assert!(build(code).is_err(), "{code}");
    }
}

#[test]
fn every_way_to_fill_the_memory_is_reported_as_such() {
    for code in [
        "const a = []; let i = 0; for (;;) a.push('k' + i++)",
        "const m = new Map(); let i = 0; for (;;) m.set(i++, { a: i })",
        "let o = {}; for (;;) o = { o }",
        "const f = []; for (;;) f.push(() => f)",
        "(() => { const a = []; for (;;) a.push({}) })()",
    ] {
        let error = build(code).unwrap_err();
        assert_eq!(error.code, ErrorCode::ScriptMemory, "{code}: {error}");
    }
}

#[test]
fn a_forged_start_time_is_rejected() {
    let error = build(
        "const s = osc(); const Item = at(0, s).constructor
export default scene([at(0, s), new Item(1e300, 0)])",
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::DurationLimit, "{error}");
}
