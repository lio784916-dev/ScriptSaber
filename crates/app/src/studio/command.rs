use scriptsaber_authoring::diagnostic_value;

use super::{Atlas, Intent, Layout, Result, Studio, Value, json};

impl Studio {
    pub(crate) fn open_reply(&self) -> Value {
        let (stop, count, _) = self.session.selected_step();
        json!({
            "diagnostics": self.source.diagnostics.len(),
            "steps": count,
            "stop": stop,
        })
    }

    pub(crate) fn run_command(
        &mut self,
        command: &str,
        fields: &[&str],
        layout: &Layout,
        atlas: &Atlas,
        publish: impl FnOnce(Value) -> Result<()>,
    ) -> Result<Intent> {
        let (stop, count, _) = self.session.selected_step();
        match fields {
            ["diagnostics"] => publish(Value::Array(
                self.source
                    .diagnostics
                    .iter()
                    .map(diagnostic_value)
                    .collect(),
            ))?,
            ["steps"] => {
                let mut result = self.session.steps().into_json();
                result["stop"] = json!(stop);
                publish(result)?;
            }
            ["step", requested] => {
                let next = if *requested == "last" {
                    count
                } else {
                    requested
                        .parse()
                        .map_err(|_| "studio step requires a nonnegative step number or last")?
                };
                self.select_step(next, layout, atlas, |view| {
                    publish(json!({"stop": view["stop"]}))
                })?;
                return Ok(Intent::ShowSource);
            }
            _ => return Err(format!("Unknown Studio command: {command}").into()),
        }
        Ok(Intent::None)
    }
}
