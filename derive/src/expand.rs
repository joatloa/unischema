//! Writes the implementation of `Entity`.

use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned};
use syn::{
    Data, DeriveInput, Error, Fields, Ident, Result, Type, Visibility, ext::IdentExt,
    spanned::Spanned,
};

use crate::attributes::{EntityOptions, FieldOptions, Role};

/// One field of the struct.
struct Member<'a> {
    ident: &'a Ident,
    ty: &'a Type,
    /// The logical name.
    name: String,
    options: FieldOptions,
}

pub(crate) fn expand(input: &DeriveInput) -> Result<TokenStream> {
    let options = EntityOptions::parse(input)?;
    let members = members(input)?;
    let id = single(input, &members, Role::Id)?
        .ok_or_else(|| Error::new_spanned(&input.ident, "one field has to be `#[field(id)]`"))?;
    for role in [Role::CreatedAt, Role::Additional] {
        single(input, &members, role)?;
    }

    // ----- Collect the Parts
    let entity = &input.ident;
    let name = &options.name;
    let id_type = id.ty;
    let id_field = id.ident;
    let id_name = &id.name;
    let description = describe(&options, &members)?;
    let constants = members.iter().filter_map(|member| {
        let visibility = &input.vis;
        member.constant(visibility, entity)
    });
    let checks = members.iter().filter_map(Member::type_check);
    let columns = members
        .iter()
        .filter(|member| member.options.role.is_column())
        .map(|member| &member.name);
    let updated_at = match single(input, &members, Role::UpdatedAt)? {
        Some(member) => {
            let name = &member.name;
            quote!(::core::option::Option::Some(#name))
        }
        None => quote!(::core::option::Option::None),
    };
    let reads = members.iter().map(Member::read);
    let writes = members.iter().map(Member::write);
    let is_encrypted = members
        .iter()
        .any(|member| member.options.role == Role::Encrypted);
    let unencrypted = (!is_encrypted).then(|| {
        quote! {
            #[automatically_derived]
            impl ::unischema::rows::Unencrypted for #entity {}
        }
    });

    // ----- Build the Implementation
    Ok(quote! {
        #[automatically_derived]
        impl ::unischema::EntityName for #entity {
            const NAME: &'static str = #name;
        }

        #unencrypted

        #[automatically_derived]
        impl #entity {
            #(#constants)*
        }

        const _: () = {
            #(#checks)*
        };

        #[automatically_derived]
        impl ::unischema::rows::Entity for #entity {
            type Id = #id_type;

            const FIELDS: &'static [&'static str] = &[#(#columns),*];
            const ID: &'static str = #id_name;
            const UPDATED_AT: ::core::option::Option<&'static str> = #updated_at;

            fn describe()
            -> ::core::result::Result<::unischema::EntityDef, ::unischema::SchemaError> {
                #description
            }

            fn id(&self) -> &Self::Id {
                &self.#id_field
            }

            fn read(
                row: &mut ::unischema::rows::RowReader<'_>,
            ) -> ::core::result::Result<Self, ::unischema::rows::RowError> {
                ::core::result::Result::Ok(Self { #(#reads),* })
            }

            fn write(
                &mut self,
                row: &mut ::unischema::rows::RowWriter<'_>,
            ) -> ::core::result::Result<(), ::unischema::rows::RowError> {
                #(#writes)*
                ::core::result::Result::Ok(())
            }
        }
    })
}

// -------------------- Members --------------------

fn members(input: &DeriveInput) -> Result<Vec<Member<'_>>> {
    let unsupported = || {
        Error::new_spanned(
            &input.ident,
            "Entity can only be derived for a struct with named fields and without generics",
        )
    };
    let Data::Struct(data) = &input.data else {
        return Err(unsupported());
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(unsupported());
    };
    if !input.generics.params.is_empty() {
        return Err(unsupported());
    }

    fields
        .named
        .iter()
        .map(|field| {
            let ident = field.ident.as_ref().ok_or_else(unsupported)?;
            Ok(Member {
                ident,
                ty: &field.ty,
                name: ident.unraw().to_string(),
                options: FieldOptions::parse(field)?,
            })
        })
        .collect()
}

/// Finds the member with a role that only one can have.
fn single<'a, 'b>(
    input: &DeriveInput,
    members: &'a [Member<'b>],
    role: Role,
) -> Result<Option<&'a Member<'b>>> {
    let mut found = members.iter().filter(|member| member.options.role == role);
    let first = found.next();

    match found.next() {
        None => Ok(first),
        Some(second) => Err(Error::new_spanned(
            second.ident,
            format!("`{}` has two fields with the same role", input.ident),
        )),
    }
}

impl Member<'_> {
    /// The constant that filters and updates use.
    fn constant(&self, visibility: &Visibility, entity: &Ident) -> Option<TokenStream> {
        let (ty, name) = (self.ty, &self.name);
        let constant = format_ident!("{}", name.to_uppercase(), span = self.ident.span());
        let kind = match self.options.role {
            Role::Additional | Role::Skip => return None,
            Role::Encrypted => quote!(EncryptedField),
            _ => quote!(Field),
        };
        let doc = format!("The field `{name}`, for filters and updates.");

        Some(quote! {
            #[doc = #doc]
            #visibility const #constant: ::unischema::rows::#kind<#entity, #ty> =
                ::unischema::rows::#kind::new(#name);
        })
    }

    /// Fails to compile if the type does not suit the role.
    fn type_check(&self) -> Option<TokenStream> {
        let is_id = self.options.role == Role::Id || self.options.references.is_some();
        let message = match self.options.role {
            _ if is_id => "an ID has to be stored as text",
            Role::Encrypted => "only text can be encrypted",
            _ => return None,
        };
        let ty = self.ty;

        Some(quote_spanned! {ty.span()=>
            ::core::assert!(::unischema::rows::is_text::<#ty>(), #message);
        })
    }

    fn read(&self) -> TokenStream {
        let (ident, name) = (self.ident, &self.name);
        let value = match self.options.role {
            Role::Additional => quote!(row.additional()?),
            Role::Skip => quote!(::core::default::Default::default()),
            Role::Encrypted => quote!(row.encrypted(#name)?),
            _ => quote!(row.value(#name)?),
        };

        quote!(#ident: #value)
    }

    fn write(&self) -> TokenStream {
        let (ident, name) = (self.ident, &self.name);
        match self.options.role {
            Role::Skip => TokenStream::new(),
            Role::Additional => quote!(row.additional(&mut self.#ident)?;),
            Role::Encrypted => quote!(row.encrypted(#name, &self.#ident);),
            Role::CreatedAt => quote!(row.created_at(#name, &mut self.#ident);),
            Role::UpdatedAt => quote!(row.updated_at(#name, &mut self.#ident);),
            Role::Id | Role::Column => quote!(row.value(#name, &self.#ident);),
        }
    }
}

// -------------------- Description --------------------

fn describe(options: &EntityOptions, members: &[Member<'_>]) -> Result<TokenStream> {
    // ----- Fields
    let fields = members
        .iter()
        .filter(|member| member.options.role.is_column())
        .map(|member| {
            let (name, ty) = (&member.name, member.ty);
            let options = &member.options;
            let column = options.column.as_ref().unwrap_or(name);
            let (unique, index) = (options.unique, options.index);

            // ----- Type and Reference
            let field_type = if options.role == Role::Id || options.references.is_some() {
                quote!(::unischema::FieldType::Id)
            } else {
                quote!(<#ty as ::unischema::rows::FieldValue>::TYPE)
            };
            let references = options.references.as_ref().map(|entity| {
                let on_delete = &options.on_delete;
                quote!(.with_references(#entity, ::unischema::OnDelete::#on_delete))
            });
            let max_length = options
                .max_length
                .as_ref()
                .map(|length| quote!(.with_max_length(#length)));

            quote! {
                .with_field(
                    ::unischema::FieldDef::new(#name, #column, #field_type)
                        .with_required(!<#ty as ::unischema::rows::FieldValue>::OPTIONAL)
                        .with_unique(#unique)
                        .with_index(#index)
                        #references
                        #max_length
                )?
            }
        });

    // ----- Indexes
    let indexes = options
        .indexes
        .iter()
        .map(|(fields, unique)| {
            for field in fields {
                let is_column =
                    |member: &Member<'_>| member.ident == field && member.options.role.is_column();
                if !members.iter().any(is_column) {
                    return Err(Error::new_spanned(
                        field,
                        "there is no column with this name",
                    ));
                }
            }
            let names = fields.iter().map(|field| field.unraw().to_string());
            let method = if *unique {
                quote!(with_unique_index)
            } else {
                quote!(with_index)
            };
            Ok(quote!(.#method([#(#names),*])?))
        })
        .collect::<Result<Vec<_>>>()?;

    let (name, table) = (&options.name, &options.table);
    Ok(quote! {
        let entity = ::unischema::EntityDef::new(#name, #table)
            #(#fields)*
            #(#indexes)*;
        ::core::result::Result::Ok(entity)
    })
}

// -------------------- Tests --------------------

#[cfg(test)]
mod tests {
    use quote::quote;
    use syn::parse2;

    use super::*;

    /// The error for a struct with an ID and these fields.
    fn error(attributes: TokenStream, fields: TokenStream) -> String {
        let input = quote! {
            #attributes
            struct Note { #[field(id)] id: String, #fields }
        };
        expand(&parse2(input).unwrap()).unwrap_err().to_string()
    }

    #[test]
    fn fields_with_wrong_attributes_are_rejected() {
        for (fields, message) in [
            (
                quote!(#[field(id)] a: String),
                "two fields with the same role",
            ),
            (quote!(#[field(uniqe)] a: String), "unknown attribute"),
            (quote!(#[field(skip, index)] a: String), "not columns"),
            (
                quote!(#[field(encrypted, created_at)] a: String),
                "one of these roles",
            ),
            (
                quote!(#[field(encrypted, unique)] a: String),
                "cannot have an index",
            ),
            (
                quote!(#[field(encrypted, references = "user")] a: String),
                "cannot have another role",
            ),
            (
                quote!(#[field(on_delete = "cascade")] a: String),
                "needs `references`",
            ),
            (
                quote!(#[field(references = "user", on_delete = "drop")] a: String),
                "expected \"cascade\"",
            ),
        ] {
            let error = error(TokenStream::new(), fields);
            assert!(error.contains(message), "{error}");
        }
    }

    #[test]
    fn structs_with_wrong_attributes_are_rejected() {
        for (attribute, message) in [
            (quote!(#[entity(tabel = "notes")]), "expected `name"),
            (quote!(#[entity(index(titel))]), "no column with this name"),
        ] {
            let error = error(attribute, quote!(title: String));
            assert!(error.contains(message), "{error}");
        }
    }

    #[test]
    fn other_types_are_rejected() {
        for (input, message) in [
            (
                quote!(
                    struct Note {
                        title: String,
                    }
                ),
                "`#[field(id)]`",
            ),
            (
                quote!(
                    struct Note(String);
                ),
                "named fields",
            ),
            (
                quote!(
                    enum Note {
                        A,
                    }
                ),
                "named fields",
            ),
            (
                quote!(
                    struct Note<T> {
                        #[field(id)]
                        id: T,
                    }
                ),
                "without generics",
            ),
        ] {
            let error = expand(&parse2(input).unwrap()).unwrap_err().to_string();
            assert!(error.contains(message), "{error}");
        }
    }
}
