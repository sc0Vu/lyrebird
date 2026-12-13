//! Golden fixtures: `fixtures/<case>/input.ts` against `expected/<target>.<ext>`,
//! or `expected/diagnostics.txt` for inputs every target must reject
//! (`expected/<target>.diagnostics.txt` when only one target rejects them). An optional `base.ts`
//! supplies base-class method names; an empty `ccxt` file selects CCXT module output, an empty
//! `typed` file typed output, an empty `ws` file a CCXT WS (`pro/`) exchange. An optional
//! `parent.ts` is the parent class's source; an optional `abstract.ts` is CCXT's
//! `abstract/<exchange>.ts` (typed C# types implicit API results from it).

use std::fs;
use std::path::Path;

use lyrebird_core::{Options, Target, api_returns, base_methods, base_params, transpile_with};

#[test]
fn fixtures() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let mut failures = Vec::new();
    let mut cases = 0;
    for entry in fs::read_dir(&root).unwrap() {
        let dir = entry.unwrap().path();
        let source = fs::read_to_string(dir.join("input.ts")).unwrap();
        let name = dir.file_name().unwrap().to_string_lossy().to_string();
        cases += 1;
        let base = fs::read_to_string(dir.join("base.ts")).ok();
        let options = Options {
            base_methods: base
                .as_deref()
                .map(|b| base_methods(b).unwrap())
                .unwrap_or_default(),
            base_params: base
                .as_deref()
                .map(|b| base_params(b).unwrap())
                .unwrap_or_default(),
            ccxt: dir.join("ccxt").exists(),
            typed: dir.join("typed").exists(),
            parents: fs::read_to_string(dir.join("parent.ts"))
                .into_iter()
                .collect(),
            ws: dir.join("ws").exists(),
            api_returns: fs::read_to_string(dir.join("abstract.ts"))
                .map(|a| api_returns(&a).unwrap())
                .unwrap_or_default(),
        };
        let transpile =
            |t: Target| transpile_with(&source, &[t], &options).map(|mut v| v.remove(0));
        let diag_file = dir.join("expected/diagnostics.txt");
        if diag_file.exists() {
            let want = fs::read_to_string(&diag_file).unwrap();
            for &t in Target::ALL {
                match transpile(t) {
                    Ok(_) => failures.push(format!(
                        "{name}/{}: expected diagnostics, got output",
                        t.name()
                    )),
                    Err(d) if d.to_string() != want => failures.push(format!(
                        "{name}/{}: diagnostics differ\n--- want\n{want}--- got\n{d}",
                        t.name()
                    )),
                    Err(_) => {}
                }
            }
            continue;
        }
        for &t in Target::ALL {
            // `expected/<target>.diagnostics.txt`: only this target rejects the input.
            let diag_file = dir.join(format!("expected/{}.diagnostics.txt", t.name()));
            if let Ok(want) = fs::read_to_string(&diag_file) {
                match transpile(t) {
                    Ok(_) => failures.push(format!(
                        "{name}/{}: expected diagnostics, got output",
                        t.name()
                    )),
                    Err(d) if d.to_string() != want => failures.push(format!(
                        "{name}/{}: diagnostics differ\n--- want\n{want}--- got\n{d}",
                        t.name()
                    )),
                    Err(_) => {}
                }
                continue;
            }
            let path = dir.join(format!("expected/{}.{}", t.name(), t.extension()));
            let Ok(want) = fs::read_to_string(&path) else {
                failures.push(format!("{name}: missing {}", path.display()));
                continue;
            };
            match transpile(t) {
                Ok(out) if out.code == want => {}
                Ok(out) => failures.push(format!(
                    "{name}/{}: output differs\n--- want\n{want}--- got\n{}",
                    t.name(),
                    out.code
                )),
                Err(d) => {
                    failures.push(format!("{name}/{}: unexpected diagnostics\n{d}", t.name()))
                }
            }
        }
    }
    assert!(cases > 0, "no fixtures found");
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
