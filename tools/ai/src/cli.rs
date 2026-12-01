pub struct VerifyArgs {
    pub ids: Vec<String>,
    pub fail_fast: bool,
}

pub fn verify_args(args: &[String]) -> Result<VerifyArgs, String> {
    let mut parsed = VerifyArgs {
        ids: Vec::new(),
        fail_fast: false,
    };
    for arg in args {
        match arg.as_str() {
            "--fail-fast" => parsed.fail_fast = true,
            value if value.starts_with("--") => {
                return Err(format!("unknown option: {value}"));
            }
            value => parsed.ids.push(value.to_string()),
        }
    }
    if parsed.ids.is_empty() {
        return Err("no command or group given".to_string());
    }
    Ok(parsed)
}
