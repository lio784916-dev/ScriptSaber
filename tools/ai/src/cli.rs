use std::collections::BTreeMap;

pub struct VerifyArgs {
    pub ids: Vec<String>,
    pub fail_fast: bool,
    pub base: Option<String>,
    pub scope: Vec<String>,
    pub allow_test_change: Vec<String>,
    pub allow_deps: Vec<String>,
    pub params: BTreeMap<String, String>,
}

pub fn verify_args(args: &[String]) -> Result<VerifyArgs, String> {
    let mut parsed = VerifyArgs {
        ids: Vec::new(),
        fail_fast: false,
        base: None,
        scope: Vec::new(),
        allow_test_change: Vec::new(),
        allow_deps: Vec::new(),
        params: BTreeMap::new(),
    };
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--fail-fast" => parsed.fail_fast = true,
            "--base" => parsed.base = Some(value(&mut iter, "--base")?),
            "--scope" => parsed.scope.push(value(&mut iter, "--scope")?),
            "--allow-test-change" => parsed
                .allow_test_change
                .push(value(&mut iter, "--allow-test-change")?),
            "--allow-deps" => parsed.allow_deps.push(value(&mut iter, "--allow-deps")?),
            "--param" => {
                let raw = value(&mut iter, "--param")?;
                add_param(&mut parsed.params, &raw)?;
            }
            value if value.starts_with("--") => {
                return Err(format!("unknown option: {value}"));
            }
            value => parsed.ids.push(value.to_string()),
        }
    }
    if parsed.ids.is_empty() && parsed.base.is_none() {
        return Err("no command or group given".to_string());
    }
    Ok(parsed)
}

pub struct RunArgs {
    pub instruction: Option<String>,
    pub file: Option<String>,
    pub model: Option<String>,
    pub timeout: Option<u64>,
    pub write: bool,
    pub checks: Vec<String>,
    pub scope: Vec<String>,
    pub allow_test_change: Vec<String>,
    pub allow_deps: Vec<String>,
    pub params: BTreeMap<String, String>,
}

pub fn run_args(args: &[String]) -> Result<RunArgs, String> {
    let mut parsed = RunArgs {
        instruction: None,
        file: None,
        model: None,
        timeout: None,
        write: false,
        checks: Vec::new(),
        scope: Vec::new(),
        allow_test_change: Vec::new(),
        allow_deps: Vec::new(),
        params: BTreeMap::new(),
    };
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--write" => parsed.write = true,
            "--check" => parsed.checks.push(value(&mut iter, "--check")?),
            "--scope" => parsed.scope.push(value(&mut iter, "--scope")?),
            "--allow-test-change" => parsed
                .allow_test_change
                .push(value(&mut iter, "--allow-test-change")?),
            "--allow-deps" => parsed.allow_deps.push(value(&mut iter, "--allow-deps")?),
            "--param" => {
                let raw = value(&mut iter, "--param")?;
                add_param(&mut parsed.params, &raw)?;
            }
            "--model" => parsed.model = Some(value(&mut iter, "--model")?),
            "--timeout" => {
                let raw = value(&mut iter, "--timeout")?;
                let seconds = raw
                    .parse::<u64>()
                    .map_err(|_| format!("invalid --timeout: {raw}"))?;
                if seconds == 0 {
                    return Err("--timeout must be positive".to_string());
                }
                parsed.timeout = Some(seconds);
            }
            "--file" => parsed.file = Some(value(&mut iter, "--file")?),
            value if value.starts_with("--") => {
                return Err(format!("unknown option: {value}"));
            }
            value => {
                if parsed.instruction.is_some() {
                    return Err("give the instruction as one argument or with --file".to_string());
                }
                parsed.instruction = Some(value.to_string());
            }
        }
    }
    let write_options = !parsed.checks.is_empty()
        || !parsed.scope.is_empty()
        || !parsed.allow_test_change.is_empty()
        || !parsed.allow_deps.is_empty()
        || !parsed.params.is_empty();
    if !parsed.write && write_options {
        return Err(
            "--check, --param, --scope, --allow-test-change and --allow-deps need --write"
                .to_string(),
        );
    }
    match (&parsed.instruction, &parsed.file) {
        (Some(_), Some(_)) => {
            return Err(
                "give the instruction as one argument or with --file, not both".to_string(),
            );
        }
        (None, None) => return Err("missing the instruction".to_string()),
        _ => {}
    }
    if parsed.model.as_deref().is_some_and(str::is_empty) {
        return Err("--model is empty".to_string());
    }
    Ok(parsed)
}

fn add_param(params: &mut BTreeMap<String, String>, raw: &str) -> Result<(), String> {
    let Some((name, value)) = raw.split_once('=') else {
        return Err(format!("--param needs <name>=<value>: {raw}"));
    };
    if name.is_empty() {
        return Err("--param needs a name".to_string());
    }
    params.insert(name.to_string(), value.to_string());
    Ok(())
}

fn value(iter: &mut std::slice::Iter<'_, String>, option: &str) -> Result<String, String> {
    iter.next()
        .cloned()
        .ok_or_else(|| format!("{option} needs a value"))
}
