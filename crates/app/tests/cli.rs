mod common;

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use common::{cli, folder};
use serde_json::Value;

/// Every script from the table in ARCHITECTURE.md, section 8.
const ENDLESS: [&str; 7] = [
    "while(true){}",
    "while(true){try{while(true){}}catch(e){}}",
    "/(a+)+$/.test(\"a\".repeat(40)+\"b\")",
    "const a=new Array(1e6).fill(0); for(;;) a.fill(1)",
    "const a=new Array(5e5).fill(\"xy\"); for(;;) a.join(\"\")",
    "const s=JSON.stringify(\"x\".repeat(1e7)); for(;;) JSON.parse(s)",
    "const s=\"x\".repeat(3e7); for(;;) s.indexOf(\"xy\")",
];

fn json(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).unwrap()
}

#[test]
fn endless_scripts_stop_within_three_seconds() {
    let dir = folder("endless");
    std::thread::scope(|scope| {
        for (i, code) in ENDLESS.iter().enumerate() {
            let file = dir.join(format!("{i}.js"));
            let out = dir.join("out");
            scope.spawn(move || {
                fs::write(&file, code).unwrap();
                let start = Instant::now();
                let output = cli(&[
                    "render",
                    file.to_str().unwrap(),
                    "--output-dir",
                    out.to_str().unwrap(),
                ]);
                assert!(
                    start.elapsed() < Duration::from_secs(3),
                    "{code}: {:?}",
                    start.elapsed()
                );
                assert!(!output.status.success());
                assert_eq!(json(&output.stdout)["code"], "script_timeout", "{code}");
            });
        }
    });
}

#[test]
fn renders_are_byte_identical_for_the_same_seed() {
    let dir = folder("bytes");
    let file = dir.join("noise.js");
    fs::write(
        &file,
        "export default scene([at(0, noise({ color: 'brown', duration: 0.3 }).echo())])",
    )
    .unwrap();
    let render = |name: &str, seed: &str| {
        let out = dir.to_str().unwrap();
        let args = [
            "render",
            file.to_str().unwrap(),
            "--output-dir",
            out,
            "--name",
            name,
            "--seed",
            seed,
        ];
        let output = cli(&args);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        assert!(dir.join(format!("{name}.png")).exists());
        fs::read(dir.join(format!("{name}.wav"))).unwrap()
    };
    let first = render("a", "1");
    assert_eq!(first, render("b", "1"));
    assert_ne!(first, render("c", "2"));

    let again = cli(&[
        "render",
        file.to_str().unwrap(),
        "--output-dir",
        dir.to_str().unwrap(),
        "--name",
        "a",
    ]);
    assert_eq!(json(&again.stdout)["code"], "file_exists");
    let analyzed = cli(&["analyze", dir.join("a.wav").to_str().unwrap()]);
    assert_eq!(json(&analyzed.stdout)["analysis"]["channels"], 1);
}

#[test]
fn limits_can_be_changed_by_the_caller() {
    let dir = folder("limits");
    let file = dir.join("long.js");
    fs::write(&file, "export default scene([at(0, osc({ duration: 3 }))])").unwrap();
    let args = [
        "render",
        file.to_str().unwrap(),
        "--output-dir",
        dir.to_str().unwrap(),
        "--max-audio-seconds",
        "2",
    ];
    let output = cli(&args);
    assert_eq!(json(&output.stdout)["code"], "duration_limit");
    let mut args = args;
    args[4..].copy_from_slice(&["--max-render-seconds", "0.001"]);
    assert_eq!(json(&cli(&args).stdout)["code"], "render_timeout");
}

#[test]
fn every_bundled_sound_renders_cleanly() {
    let sounds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sounds");
    let dir = folder("sounds");
    let mut count = 0;
    for entry in fs::read_dir(sounds).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "js") {
            continue;
        }
        let output = cli(&[
            "render",
            path.to_str().unwrap(),
            "--output-dir",
            dir.to_str().unwrap(),
        ]);
        let result = json(&output.stdout);
        assert!(output.status.success(), "{}: {result}", path.display());
        assert_eq!(result["render"]["non_finite_samples"], 0);
        assert_eq!(
            result["render"]["output_gain_db"],
            0.0,
            "{}",
            path.display()
        );
        count += 1;
    }
    assert!(count > 0);
}
