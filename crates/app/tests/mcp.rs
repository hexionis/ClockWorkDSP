mod common;

use std::fs;

use common::{Client, folder};
use serde_json::{Value, json};

fn laser(end_hz: u32) -> String {
    format!(
        "const pitch = env([[0, 2400], [0.35, {end_hz}]], {{ curve: 'exp' }})
const amp = env([[0, 0], [0.005, 1], [0.35, 0]])
const laser = osc({{ shape: 'saw', freq: pitch, duration: 0.35 }})
  .filter({{ type: 'lowpass', freq: 6000, q: 0.9 }})
  .gain(amp)
export default scene([at(0, laser)])"
    )
}

#[test]
fn write_render_measure_fix_loop() {
    let out = folder("loop");
    let mut client = Client::start(&["--output-dir", out.to_str().unwrap()]);

    let tools = client.request("tools/list", json!({}));
    let mut names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "analyze_sound",
            "compare_sounds",
            "export_sound",
            "list_blocks",
            "render_sound"
        ]
    );

    let blocks = client.ok("list_blocks", json!({}));
    assert_eq!(blocks["blocks"].as_array().unwrap().len(), 9);
    let osc = client.ok("list_blocks", json!({ "name": "osc" }));
    assert_eq!(osc["blocks"][0]["params"][1]["max"], 20_000.0);
    client.error("list_blocks", json!({ "name": "violin" }));

    let first = client.call(
        "render_sound",
        json!({ "code": laser(180), "include_audio": true }),
    );
    let content = first["content"].as_array().unwrap();
    let types: Vec<&str> = content
        .iter()
        .map(|c| c["type"].as_str().unwrap())
        .collect();
    assert_eq!(types, ["text", "image", "audio"]);
    assert_eq!(content[1]["mimeType"], "image/png");
    assert_eq!(content[2]["mimeType"], "audio/wav");
    let text: Value = serde_json::from_str(content[0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(text, first["structuredContent"]);
    let old = &first["structuredContent"];
    // The filter adds a fraction of a millisecond of ringing.
    let duration = old["analysis"]["duration_s"].as_f64().unwrap();
    assert!((0.35..0.352).contains(&duration), "{duration}");
    assert_eq!(old["analysis"]["integrated_lufs"], Value::Null);

    let new = client.ok(
        "render_sound",
        json!({ "code": laser(900), "include_spectrogram": false }),
    );
    assert_ne!(old["render_id"], new["render_id"]);
    let result = client.ok(
        "compare_sounds",
        json!({ "a": { "render_id": old["render_id"] }, "b": { "render_id": new["render_id"] } }),
    );
    let f0 = result["metrics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["metric"] == "f0_hz")
        .unwrap();
    assert!(f0["delta"].as_f64().unwrap() > 100.0, "{result}");
    assert!(result["summary"].as_str().unwrap().contains("Perde"));

    let export = json!({ "render_id": new["render_id"], "name": "laser/v2" });
    client.ok("export_sound", export.clone());
    assert_eq!(client.error("export_sound", export)["code"], "file_exists");
    client.ok(
        "export_sound",
        json!({ "render_id": new["render_id"], "name": "laser/v2", "overwrite": true }),
    );
    let script = fs::read_to_string(out.join("laser/v2.js")).unwrap();
    assert!(script.starts_with(&laser(900)) && script.contains("seed: 0"));

    // The exported file measures the same as the render.
    let from_file = client.ok(
        "analyze_sound",
        json!({ "source": { "path": "laser/v2.wav" } }),
    );
    assert_eq!(
        from_file["analysis"]["f0_track"],
        new["analysis"]["f0_track"]
    );
    client.finish();
}

#[test]
fn errors_do_not_stop_the_server() {
    let out = folder("errors");
    let mut client = Client::start(&["--output-dir", out.to_str().unwrap()]);
    let render = |code: &str| json!({ "code": code });

    let error = client.error("render_sound", render("const a = 1\nosc({ freq: 50000 })"));
    assert_eq!(error["code"], "invalid_parameter");
    assert_eq!(error["line"], 2);
    assert_eq!(
        error["message"],
        "osc.freq 10 ile 20000 arasında olmalı, 50000 verildi (satır 2)"
    );

    for (code, expected) in [
        ("while (true) {}", "script_timeout"),
        (
            "const a = []; for (;;) a.push('x'.repeat(1e6) + a.length)",
            "script_memory",
        ),
        ("function f() { return f() + 1 }; f()", "script_stack"),
        ("let a = osc(); for (;;) a = layer(a, a)", "node_limit"),
        ("export default 1", "invalid_export"),
        (
            "let s = osc(); for (let i = 0; i < 9000; i++) s = s.echo({ time: 2 }); export default scene([at(0, s)])",
            "render_memory",
        ),
    ] {
        assert_eq!(
            client.error("render_sound", render(code))["code"],
            expected,
            "{code}"
        );
    }
    let large = format!("//{}", "x".repeat(300_000));
    assert_eq!(
        client.error("render_sound", render(&large))["code"],
        "code_too_large"
    );
    let missing = json!({ "source": { "render_id": "0000000000000000" } });
    assert_eq!(
        client.error("analyze_sound", missing)["code"],
        "render_not_found"
    );
    assert_eq!(
        client.error("analyze_sound", json!({ "source": {} }))["code"],
        "invalid_parameter"
    );
    // Malformed arguments are refused before the tool runs, with a reason.
    for (arguments, part) in [
        (json!({ "code": 5 }), "string"),
        (json!({}), "code"),
        (json!({ "code": laser(180), "sede": 3 }), "sede"),
    ] {
        let wrong = client.request(
            "tools/call",
            json!({ "name": "render_sound", "arguments": arguments }),
        );
        assert!(
            wrong["error"].is_object() || wrong["result"]["isError"] == true,
            "{wrong}"
        );
        assert!(wrong.to_string().contains(part), "{wrong}");
    }
    let long = "export default scene([at(0, osc({ duration: 21 }))])";
    let long = client.call(
        "render_sound",
        json!({ "code": long, "include_audio": true, "include_spectrogram": false }),
    );
    assert_eq!(long["content"].as_array().unwrap().len(), 1);
    assert!(long.to_string().contains("20 saniyeden uzun"), "{long}");

    client.ok("render_sound", render(&laser(180)));
    client.finish();
}

#[test]
fn paths_cannot_leave_the_allowed_folders() {
    let root = folder("paths");
    let (out, input) = (root.join("out"), root.join("in"));
    fs::create_dir_all(&input).unwrap();
    let mut client = Client::start(&[
        "--output-dir",
        out.to_str().unwrap(),
        "--input-dir",
        input.to_str().unwrap(),
    ]);
    let id = client.ok("render_sound", json!({ "code": laser(180) }))["render_id"].clone();
    client.ok("export_sound", json!({ "render_id": id, "name": "ok" }));
    fs::copy(out.join("ok.wav"), root.join("secret.wav")).unwrap();
    fs::copy(out.join("ok.wav"), input.join("given.wav")).unwrap();
    fs::write(input.join("text.wav"), "not audio").unwrap();

    let absolute = root.join("evil");
    for name in [
        "../evil",
        "a/../../evil",
        absolute.to_str().unwrap(),
        "a//b",
        "",
        "NUL",
        "a.b",
        "C:evil",
        "..\\evil",
    ] {
        let error = client.error("export_sound", json!({ "render_id": id, "name": name }));
        assert_eq!(error["code"], "path_not_allowed", "{name}");
    }
    let secret = root.join("secret.wav");
    for path in [
        "../secret.wav",
        secret.to_str().unwrap(),
        "",
        ".",
        "a/../../secret.wav",
    ] {
        let error = client.error("analyze_sound", json!({ "source": { "path": path } }));
        assert_eq!(error["code"], "path_not_allowed", "{path}");
    }
    client.ok(
        "analyze_sound",
        json!({ "source": { "path": "given.wav" } }),
    );
    for path in ["text.wav", "missing.wav"] {
        let error = client.error("analyze_sound", json!({ "source": { "path": path } }));
        assert_eq!(error["code"], "invalid_audio_file", "{path}");
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(&root, out.join("link")).unwrap();
        symlink(root.join("evil.wav"), out.join("file.wav")).unwrap();
        symlink(root.join("secret.wav"), input.join("leak.wav")).unwrap();
        for name in ["link/evil", "file"] {
            let error = client.error(
                "export_sound",
                json!({ "render_id": id, "name": name, "overwrite": true }),
            );
            assert_eq!(error["code"], "path_not_allowed", "{name}");
        }
        // A refused overwrite leaves the old files alone, with nothing extra.
        client.ok("export_sound", json!({ "render_id": id, "name": "half/a" }));
        fs::remove_file(out.join("half/a.js")).unwrap();
        symlink(root.join("evil.js"), out.join("half/a.js")).unwrap();
        let before = fs::read(out.join("half/a.wav")).unwrap();
        let error = client.error(
            "export_sound",
            json!({ "render_id": id, "name": "half/a", "overwrite": true }),
        );
        assert_eq!(error["code"], "path_not_allowed");
        assert_eq!(fs::read(out.join("half/a.wav")).unwrap(), before);
        assert_eq!(fs::read_dir(out.join("half")).unwrap().count(), 2);
        for path in ["link/secret.wav", "leak.wav"] {
            let error = client.error("analyze_sound", json!({ "source": { "path": path } }));
            assert_eq!(error["code"], "path_not_allowed", "{path}");
        }
    }
    client.finish();
    let mut left: Vec<String> = fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["in", "out", "secret.wav"]);
}
