mod cli;
mod config;
mod diff;
mod output;
mod paths;
mod run;

use std::process::ExitCode;

const USAGE: &str = "\
Usage:
  ai verify ID|GROUP [ID|GROUP...] [--fail-fast]
  ai verify [ID|GROUP...] --base COMMIT [--scope GLOB]... [--allow-test-change GLOB]... [--allow-deps GLOB]...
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

    let runner = run::Runner {
        config: &config,
        root: &paths.root,
        game_dir: &paths.game_dir,
        run_dir: &run_dir,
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
