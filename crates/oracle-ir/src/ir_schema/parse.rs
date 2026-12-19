//! Read schema tables from Rust declarations. The build script reads this crate's own
//! declarations once; tools can still read other sources at run time.
use crate::ir_schema::{Fields, Schema, Ty, TypeDef};
use syn::{Fields as SynFields, GenericArgument, Item, PathArguments, Type};

pub fn from_sources(sources: &[&str]) -> Result<Schema, String> {
    let mut schema = Schema::default();
    for source in sources {
        let file = syn::parse_file(source).map_err(|e| e.to_string())?;
        for item in file.items {
            add(&mut schema, &item);
        }
    }
    Ok(schema)
}

/// Name each enum variant by its Serde constructor, as compact authoring code writes it.
pub fn serde_variant_names(schema: &mut Schema, sources: &[&str]) -> Result<(), String> {
    for source in sources {
        let file = syn::parse_file(source).map_err(|e| e.to_string())?;
        for item in file.items {
            let Item::Enum(item) = item else {
                continue;
            };
            let Some(TypeDef::Enum { variants, .. }) =
                schema.types.get_mut(&item.ident.to_string())
            else {
                continue;
            };
            for variant in item.variants {
                let old = variant.ident.to_string();
                for attr in variant.attrs.iter().filter(|a| a.path().is_ident("serde")) {
                    attr.parse_nested_meta(|meta| {
                        if meta.path.is_ident("rename") {
                            let new: syn::LitStr = meta.value()?.parse()?;
                            if let Some((name, _)) = variants.iter_mut().find(|(n, _)| *n == old) {
                                *name = new.value();
                            }
                        } else if meta.input.peek(syn::Token![=]) {
                            let _: syn::Lit = meta.value()?.parse()?;
                        }
                        Ok(())
                    })
                    .map_err(|e| e.to_string())?;
                }
            }
        }
    }
    Ok(())
}

fn add(schema: &mut Schema, item: &Item) {
    match item {
        Item::Struct(item) => {
            schema.types.insert(
                item.ident.to_string(),
                TypeDef::Struct(fields(&item.fields)),
            );
        }
        Item::Enum(item) => {
            let adjacent = item
                .attrs
                .iter()
                .any(|a| a.path().is_ident("serde") && attribute_has_tag(a));
            let variants = item
                .variants
                .iter()
                .map(|v| (v.ident.to_string(), fields(&v.fields)))
                .collect();
            schema
                .types
                .insert(item.ident.to_string(), TypeDef::Enum { adjacent, variants });
        }
        _ => {}
    }
}

fn attribute_has_tag(attribute: &syn::Attribute) -> bool {
    let mut found = false;
    let _ = attribute.parse_nested_meta(|meta| {
        found |= meta.path.is_ident("tag");
        if meta.input.peek(syn::Token![=]) {
            let value = meta.value()?;
            let _: syn::Lit = value.parse()?;
        }
        Ok(())
    });
    found
}

fn fields(fields: &SynFields) -> Fields {
    match fields {
        SynFields::Unit => Fields::Unit,
        SynFields::Unnamed(items) => {
            Fields::Tuple(items.unnamed.iter().map(|f| ty(&f.ty)).collect())
        }
        SynFields::Named(items) => Fields::Named(
            items
                .named
                .iter()
                .filter_map(|f| Some((f.ident.as_ref()?.to_string(), ty(&f.ty))))
                .collect(),
        ),
    }
}

fn generic(segment: &syn::PathSegment) -> Option<&Type> {
    let PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    arguments.args.iter().find_map(|a| match a {
        GenericArgument::Type(ty) => Some(ty),
        _ => None,
    })
}

fn ty(value: &Type) -> Ty {
    match value {
        Type::Path(path) => {
            let Some(segment) = path.path.segments.last() else {
                return Ty::Opaque;
            };
            match (segment.ident.to_string().as_str(), generic(segment)) {
                ("Vec", Some(inner)) => Ty::Vec(Box::new(ty(inner))),
                ("Option", Some(inner)) => Ty::Option(Box::new(ty(inner))),
                ("Box", Some(inner)) => ty(inner),
                (name, None) => Ty::Named(name.to_string()),
                _ => Ty::Opaque,
            }
        }
        Type::Tuple(items) => Ty::Tuple(items.elems.iter().map(ty).collect()),
        _ => Ty::Opaque,
    }
}
