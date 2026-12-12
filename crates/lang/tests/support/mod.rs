use scriptsaber_lang::{Diagnostic, open};

#[allow(dead_code)]
#[track_caller]
pub fn reject(source: &str, message: &str) -> Diagnostic {
    let error = open(source.as_bytes()).expect_err(source);
    assert!(error.message.contains(message), "{source}: {error}");
    error
}

#[allow(dead_code)]
#[track_caller]
pub fn reject_at(source: &str, target: &str, message: &str) {
    let error = reject(source, message);
    assert_eq!(error.byte_offset, source.find(target).unwrap(), "{error}");
}

#[allow(dead_code)]
pub fn blade(expression: &str) -> String {
    format!("blade {{ let body = {expression} }} grip {{}} trail {{}}")
}
