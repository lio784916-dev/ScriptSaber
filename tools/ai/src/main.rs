mod cli;
mod config;
mod diff;
mod output;
mod paths;
mod process;
mod verify;

use std::process::ExitCode;

const USAGE: &str = "\
Usage:
  ai verify ID|GROUP [ID|GROUP...] [--fail-fast] [--param NAME=VALUE]...
  ai verify [ID|GROUP...] --base COMMIT [--scope GLOB]... [--allow-test-change GLOB]... [--allow-deps GLOB]...

Options:
  --base COMMIT              Inspect the diff between COMMIT and the working tree
  --scope GLOB               Require changed paths to match a glob (repeatable)
  --allow-test-change GLOB   Allow test changes on matching paths (repeatable)
  --allow-deps GLOB          Allow dependency changes on matching paths (repeatable)
  --param NAME=VALUE         Value for a parameter declared by a command (repeatable)
  --fail-fast                Stop after the first failure
";

fn main() -> ExitCode {
    match execute() {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::from(2)
        }
    }
}

fn execute() -> Result<u8, String> {
    let args: Vec<String> = std::env::args().collect();
    let Some(subcommand) = args.get(1) else {
        return Err(format!("missing subcommand\n\n{USAGE}"));
    };
    if subcommand != "verify" {
        return Err(format!("unknown subcommand: {subcommand}\n\n{USAGE}"));
    }
    let args = cli::verify_args(&args[2..])?;

    let paths = paths::discover()?;
    let config = config::load(&paths.root.join("tasks").join("commands.toml"))?;
    let order = config::resolve(&config, &args.ids)?;
    config::validate(&config, &order)?;
    validate_params(&config, &order, &args.params)?;

    let diff = match &args.base {
        Some(base) => Some(diff::inspect(
            &paths.root,
            &diff::Options {
                base: base.clone(),
                scope: args.scope.clone(),
                allow_test_change: args.allow_test_change.clone(),
                allow_deps: args.allow_deps.clone(),
            },
        )?),
        None => None,
    };

    let run_id = output::new_run_id();
    let run_dir = paths
        .original_root
        .join("target")
        .join("ai")
        .join("runs")
        .join(&run_id);
    std::fs::create_dir_all(run_dir.join("logs"))
        .map_err(|e| format!("cannot create {}: {e}", run_dir.display()))?;

    let runner = verify::Runner {
        config: &config,
        root: &paths.root,
        original_root: &paths.original_root,
        game_dir: &paths.game_dir,
        run_dir: &run_dir,
        params: &args.params,
    };

    let diff_failed = diff.as_ref().is_some_and(|result| !result.ok);
    let mut commands = Vec::new();
    if !(diff_failed && args.fail_fast) {
        for id in &order {
            let result = runner.run(id)?;
            let failed = !result.ok;
            commands.push(result);
            if failed && args.fail_fast {
                break;
            }
        }
    }

    let ok = !diff_failed && commands.iter().all(|command| command.ok);
    let result = output::ResultFile {
        run_id,
        ok,
        root: paths.root.display().to_string(),
        diff,
        commands,
    };
    let result_path = run_dir.join("result.json");
    output::write_result(&result_path, &result)?;
    output::write_done(&run_dir, &result, &result_path)?;
    output::print_summary(&result, &result_path);
    Ok(if ok { 0 } else { 1 })
}

fn validate_params(
    config: &config::Config,
    order: &[String],
    params: &std::collections::BTreeMap<String, String>,
) -> Result<(), String> {
    for name in params.keys() {
        let declared = order
            .iter()
            .any(|id| config.commands[id].params.contains(name));
        if !declared {
            return Err(format!("unknown param: {name}"));
        }
    }
    for id in order {
        for param in &config.commands[id].params {
            if param == "requirePixels" {
                continue;
            }
            if !params.contains_key(param) {
                return Err(format!("{id}: --param {param}=<value> is required"));
            }
        }
    }
    if let Some(value) = params.get("requirePixels")
        && !value.is_empty()
    {
        verify::parse_pixels(value)?;
    }
    Ok(())
}
