pub struct VerifyArgs {
    pub ids: Vec<String>,
    pub fail_fast: bool,
    pub base: Option<String>,
    pub scope: Vec<String>,
    pub allow_test_change: Vec<String>,
    pub allow_deps: Vec<String>,
}

pub fn verify_args(args: &[String]) -> Result<VerifyArgs, String> {
    let mut parsed = VerifyArgs {
        ids: Vec::new(),
        fail_fast: false,
        base: None,
        scope: Vec::new(),
        allow_test_change: Vec::new(),
        allow_deps: Vec::new(),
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

fn value(iter: &mut std::slice::Iter<'_, String>, option: &str) -> Result<String, String> {
    iter.next()
        .cloned()
        .ok_or_else(|| format!("{option} needs a value"))
}
