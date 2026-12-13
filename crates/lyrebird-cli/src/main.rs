//! `lyrebirdc`: file I/O and argument plumbing over `lyrebird-core`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use lyrebird_core::{Diagnostics, Options, Target};

#[derive(Parser)]
#[command(
    name = "lyrebirdc",
    version,
    about = "TypeScript -> polyglot transpiler"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Transpile a .ts file.
    Transpile {
        input: PathBuf,
        /// Comma-separated targets, e.g. `python`.
        #[arg(long, short, value_delimiter = ',', value_parser = parse_target, required = true)]
        target: Vec<Target>,
        /// Output file (single target only). Defaults to stdout.
        #[arg(long, short, conflicts_with = "out_dir")]
        out: Option<PathBuf>,
        /// Output directory; writes `<stem>.<ext>` per target.
        #[arg(long)]
        out_dir: Option<PathBuf>,
        /// Base-class source (e.g. CCXT's `ts/src/base/Exchange.ts`); its method names are
        /// renamed per target like the class's own. Repeatable.
        #[arg(long)]
        base: Vec<PathBuf>,
        /// Emit CCXT exchange modules (generated header, imports, `ImplicitAPI`).
        #[arg(long)]
        ccxt: bool,
        /// Typed output where the target has it (C#); untyped otherwise.
        #[arg(long)]
        typed: bool,
    },
    /// Parse and validate against the subset; no output.
    Check { input: PathBuf },
}

fn parse_target(s: &str) -> Result<Target, String> {
    Target::from_name(s).ok_or_else(|| {
        let names: Vec<_> = Target::ALL.iter().map(|t| t.name()).collect();
        format!(
            "unknown target `{s}` (expected one of: {})",
            names.join(", ")
        )
    })
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprint!("{msg}");
            ExitCode::FAILURE
        }
    }
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path)
        .map_err(|e| format!("error: cannot read {}: {e}\n", path.display()))
}

fn report(path: &Path, diags: Diagnostics) -> String {
    diags
        .iter()
        .map(|d| format!("{}:{d}\n", path.display()))
        .collect()
}

fn run(cli: Cli) -> Result<(), String> {
    match cli.command {
        Command::Check { input } => {
            let source = read(&input)?;
            lyrebird_core::check(&source).map_err(|d| report(&input, d))
        }
        Command::Transpile {
            input,
            target,
            out,
            out_dir,
            base,
            ccxt,
            typed,
        } => {
            let mut options = Options {
                ccxt,
                typed,
                ..Options::default()
            };
            for path in &base {
                let source = read(path)?;
                let names = lyrebird_core::base_methods(&source).map_err(|d| report(path, d))?;
                options.base_methods.extend(names);
                let params = lyrebird_core::base_params(&source).map_err(|d| report(path, d))?;
                options.base_params.extend(params);
            }
            let source = read(&input)?;
            // A CCXT exchange's parents: the module its parent class is imported from
            // (`../bitopro.js` for a WS exchange), else `<parent>.ts` next to it.
            if ccxt {
                // CCXT keeps its WS exchanges in `ts/src/pro/`.
                options.ws = input
                    .parent()
                    .and_then(|d| d.file_name())
                    .is_some_and(|d| d == "pro");
                let mut at = input.clone();
                let mut next = lyrebird_core::parent_import(&source);
                while let Some((name, from)) = next.clone().filter(|(n, _)| n != "Exchange") {
                    let path = match from {
                        Some(f) => at
                            .parent()
                            .unwrap_or(std::path::Path::new("."))
                            .join(f.replace(".js", ".ts")),
                        None => at.with_file_name(format!("{name}.ts")),
                    };
                    let parent = read(&path)?;
                    next = lyrebird_core::parent_import(&parent);
                    options.parents.push(parent);
                    at = path;
                }
                // Typed C# types implicit API results from `abstract/<exchange>.ts`.
                if typed
                    && let Some((_, Some(from))) = next
                    && from.contains("abstract/")
                {
                    let path = at
                        .parent()
                        .unwrap_or(std::path::Path::new("."))
                        .join(from.replace(".js", ".ts"));
                    if let Ok(api) = std::fs::read_to_string(&path) {
                        let returns =
                            lyrebird_core::api_returns(&api).map_err(|d| report(&path, d))?;
                        options.api_returns = returns;
                    }
                }
            }
            let outputs = lyrebird_core::transpile_with(&source, &target, &options)
                .map_err(|d| report(&input, d))?;
            if let Some(dir) = out_dir {
                std::fs::create_dir_all(&dir)
                    .map_err(|e| format!("error: {}: {e}\n", dir.display()))?;
                let stem = input.file_stem().unwrap_or_default().to_string_lossy();
                for o in outputs {
                    let path = dir.join(format!("{stem}.{}", o.target.extension()));
                    std::fs::write(&path, o.code)
                        .map_err(|e| format!("error: {}: {e}\n", path.display()))?;
                }
                return Ok(());
            }
            if outputs.len() > 1 {
                return Err("error: multiple targets need --out-dir\n".into());
            }
            let code = &outputs[0].code;
            match out {
                Some(path) => std::fs::write(&path, code)
                    .map_err(|e| format!("error: {}: {e}\n", path.display())),
                None => {
                    print!("{code}");
                    Ok(())
                }
            }
        }
    }
}
