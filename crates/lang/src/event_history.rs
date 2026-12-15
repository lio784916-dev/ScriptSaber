use scriptsaber_model::{
    ValueType,
    catalog::{Operation, operation},
};

/// Origin of an event history used by a frame expression.
#[derive(Clone, Copy)]
pub enum EventHistory {
    BuiltIn,
    Author,
}

impl EventHistory {
    /// Returns the diagnostic for an inaccessible event history.
    pub fn access_error(self, in_condition: bool) -> Option<&'static str> {
        match self {
            Self::Author if in_condition => Some("`when` cannot read part events"),
            _ => None,
        }
    }

    /// Resolves an event property in the given frame expression context.
    pub fn property(
        self,
        in_condition: bool,
        name: &str,
    ) -> Result<&'static Operation, &'static str> {
        if let Some(error) = self.access_error(in_condition) {
            return Err(error);
        }
        if in_condition && name == "elapsed" {
            return Err("`when` cannot read event elapsed");
        }
        operation(Some(ValueType::EventHistory), name)
            .filter(|op| !op.callable)
            .ok_or("expected event `elapsed` or `count`")
    }
}
