//! Reads the attributes `#[entity(...)]` and `#[field(...)]`.

use syn::{
    DeriveInput, Error, Field, Ident, LitInt, LitStr, Result, Token, ext::IdentExt,
    meta::ParseNestedMeta, parenthesized, punctuated::Punctuated, spanned::Spanned,
};

// -------------------- Entity --------------------

pub(crate) struct EntityOptions {
    pub(crate) name: String,
    pub(crate) table: String,
    /// The fields of each index, and whether it is unique.
    pub(crate) indexes: Vec<(Vec<Ident>, bool)>,
}

impl EntityOptions {
    pub(crate) fn parse(input: &DeriveInput) -> Result<Self> {
        let mut name = None;
        let mut table = None;
        let mut indexes = Vec::new();

        for attribute in &input.attrs {
            if !attribute.path().is_ident("entity") {
                continue;
            }
            attribute.parse_nested_meta(|meta| {
                if meta.path.is_ident("name") {
                    name = Some(string(&meta)?);
                } else if meta.path.is_ident("table") {
                    table = Some(string(&meta)?);
                } else if meta.path.is_ident("index") {
                    indexes.push((fields(&meta)?, false));
                } else if meta.path.is_ident("unique") {
                    indexes.push((fields(&meta)?, true));
                } else {
                    return Err(meta.error(
                        "expected `name = \"...\"`, `table = \"...\"`, `index(...)` or \
                         `unique(...)`",
                    ));
                }
                Ok(())
            })?;
        }

        let name = name.unwrap_or_else(|| lower_first(&input.ident.unraw().to_string()));
        Ok(Self {
            table: table.unwrap_or_else(|| name.clone()),
            name,
            indexes,
        })
    }
}

fn string(meta: &ParseNestedMeta<'_>) -> Result<String> {
    Ok(meta.value()?.parse::<LitStr>()?.value())
}

fn fields(meta: &ParseNestedMeta<'_>) -> Result<Vec<Ident>> {
    let content;
    parenthesized!(content in meta.input);
    let fields = Punctuated::<Ident, Token![,]>::parse_terminated(&content)?;

    Ok(fields.into_iter().collect())
}

fn lower_first(name: &str) -> String {
    let mut characters = name.chars();
    let first = characters.next().map(|first| first.to_ascii_lowercase());

    first.into_iter().chain(characters).collect()
}

// -------------------- Field --------------------

/// What a field of the struct stands for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Role {
    Column,
    Id,
    Encrypted,
    CreatedAt,
    UpdatedAt,
    Additional,
    Skip,
}

impl Role {
    pub(crate) fn is_column(self) -> bool {
        !matches!(self, Self::Additional | Self::Skip)
    }
}

pub(crate) struct FieldOptions {
    pub(crate) role: Role,
    pub(crate) column: Option<String>,
    pub(crate) references: Option<String>,
    /// The variant of `OnDelete`.
    pub(crate) on_delete: Ident,
    pub(crate) max_length: Option<LitInt>,
    pub(crate) unique: bool,
    pub(crate) index: bool,
}

impl FieldOptions {
    pub(crate) fn parse(field: &Field) -> Result<Self> {
        let mut options = Self {
            role: Role::Column,
            column: None,
            references: None,
            on_delete: Ident::new("Restrict", field.span()),
            max_length: None,
            unique: false,
            index: false,
        };
        let mut has_on_delete = false;

        for attribute in &field.attrs {
            if !attribute.path().is_ident("field") {
                continue;
            }
            attribute.parse_nested_meta(|meta| {
                let path = &meta.path;
                if let Some(role) = role(&meta) {
                    if options.role != Role::Column {
                        return Err(meta.error("a field can only have one of these roles"));
                    }
                    options.role = role;
                } else if path.is_ident("column") {
                    options.column = Some(string(&meta)?);
                } else if path.is_ident("references") {
                    options.references = Some(string(&meta)?);
                } else if path.is_ident("on_delete") {
                    has_on_delete = true;
                    options.on_delete = on_delete(&meta)?;
                } else if path.is_ident("max_length") {
                    options.max_length = Some(meta.value()?.parse()?);
                } else if path.is_ident("unique") {
                    options.unique = true;
                } else if path.is_ident("index") {
                    options.index = true;
                } else {
                    return Err(meta.error(
                        "unknown attribute: expected `id`, `column`, `references`, `on_delete`, \
                         `unique`, `index`, `max_length`, `encrypted`, `created_at`, \
                         `updated_at`, `additional` or `skip`",
                    ));
                }
                Ok(())
            })?;
        }

        // ----- Check Combinations
        let error = |message| Err(Error::new_spanned(field, message));
        let describes_column = options.column.is_some()
            || options.references.is_some()
            || options.max_length.is_some()
            || options.unique
            || options.index;
        if !options.role.is_column() && describes_column {
            return error("`additional` and `skip` are not columns, so they have no options");
        }
        if options.role == Role::Encrypted
            && (options.unique || options.index || options.max_length.is_some())
        {
            return error("an encrypted value cannot have an index or a length");
        }
        if options.references.is_some() && options.role != Role::Column {
            return error("a reference cannot have another role");
        }
        if has_on_delete && options.references.is_none() {
            return error("`on_delete` needs `references`");
        }

        Ok(options)
    }
}

fn role(meta: &ParseNestedMeta<'_>) -> Option<Role> {
    [
        ("id", Role::Id),
        ("encrypted", Role::Encrypted),
        ("created_at", Role::CreatedAt),
        ("updated_at", Role::UpdatedAt),
        ("additional", Role::Additional),
        ("skip", Role::Skip),
    ]
    .into_iter()
    .find_map(|(name, role)| meta.path.is_ident(name).then_some(role))
}

fn on_delete(meta: &ParseNestedMeta<'_>) -> Result<Ident> {
    let action: LitStr = meta.value()?.parse()?;
    let variant = match action.value().as_str() {
        "cascade" => "Cascade",
        "set_null" => "SetNull",
        "restrict" => "Restrict",
        _ => {
            return Err(Error::new_spanned(
                action,
                "expected \"cascade\", \"set_null\" or \"restrict\"",
            ));
        }
    };

    Ok(Ident::new(variant, action.span()))
}
