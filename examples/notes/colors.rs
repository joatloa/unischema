//! Gives every note a color.

use unischema::{EntityName, FieldDef, FieldType, Schema, SchemaError};

use crate::notes::Note;

pub fn register(schema: &mut Schema) -> Result<(), SchemaError> {
    let color = FieldDef::new("color", "color", FieldType::String)
        .with_max_length(10)
        .with_allowed_values(["yellow", "green", "blue"])
        .with_default_value("yellow")
        .with_input(true);

    schema.require_entity_mut(Note::NAME)?.add_field(color)
}
