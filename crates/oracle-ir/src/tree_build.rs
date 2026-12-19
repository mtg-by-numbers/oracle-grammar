//! Build-time tree conversions for every Serde-derived declaration. The
//! generator reads the same declarations the derives do, and refuses any Serde
//! attribute whose representation it does not reproduce.
use quote::{format_ident, quote};
use std::collections::BTreeSet;
use syn::{Attribute, Fields, Item};

/// A source file and the module path its public types are named by.
pub struct Module<'a> {
    pub path: &'a str,
    pub text: &'a str,
}

/// The representation a type declares.
#[derive(Default)]
struct Container {
    tagged: bool,
    exact: bool,
}

fn container(attrs: &[Attribute], name: &str) -> Container {
    let mut found = Container::default();
    let (mut tag, mut content) = (None, None);
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("serde")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("tag") {
                tag = Some(meta.value()?.parse::<syn::LitStr>()?.value());
            } else if meta.path.is_ident("content") {
                content = Some(meta.value()?.parse::<syn::LitStr>()?.value());
            } else if meta.path.is_ident("deny_unknown_fields") {
                found.exact = true;
            } else {
                return Err(meta.error("unsupported Serde attribute"));
            }
            Ok(())
        })
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    }
    match (tag.as_deref(), content.as_deref()) {
        (None, None) => {}
        (Some("kind"), Some("args")) => found.tagged = true,
        _ => panic!("{name}: only tag = \"kind\", content = \"args\" is supported"),
    }
    found
}

fn no_serde(attrs: &[Attribute], name: &str) {
    if attrs.iter().any(|attr| attr.path().is_ident("serde")) {
        panic!("{name}: Serde attributes on fields and variants are not supported");
    }
}

fn derives_serde(attrs: &[Attribute]) -> bool {
    let mut found = false;
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("derive")) {
        let _ = attr.parse_nested_meta(|meta| {
            found |= meta
                .path
                .segments
                .last()
                .is_some_and(|s| s.ident == "Serialize");
            Ok(())
        });
    }
    found
}

/// Read a named record's fields from `tree` and build `constructor { .. }`.
fn read_named(
    constructor: proc_macro2::TokenStream,
    fields: &syn::FieldsNamed,
    exact: bool,
    name: &str,
) -> proc_macro2::TokenStream {
    let names: Vec<String> = fields
        .named
        .iter()
        .map(|field| {
            no_serde(&field.attrs, name);
            field.ident.as_ref().expect("named field").to_string()
        })
        .collect();
    let reads = fields.named.iter().zip(&names).map(|(field, text)| {
        let ident = field.ident.as_ref().expect("named field");
        quote!(#ident: crate::tree::field(tree, TY, #text)?)
    });
    quote! {{
        crate::tree::record(tree, TY, &[#(#names),*], #exact)?;
        Ok(#constructor { #(#reads),* })
    }}
}

/// Write named fields bound by the same names as a record.
fn write_named(fields: &syn::FieldsNamed) -> proc_macro2::TokenStream {
    let writes = fields.named.iter().map(|field| {
        let ident = field.ident.as_ref().expect("named field");
        let text = ident.to_string();
        quote!((#text, #ident.to_tree()))
    });
    quote!(T::object(vec![#(#writes),*]))
}

fn bindings(count: usize) -> Vec<proc_macro2::Ident> {
    (0..count).map(|index| format_ident!("f{index}")).collect()
}

fn read_tuple(constructor: proc_macro2::TokenStream, count: usize) -> proc_macro2::TokenStream {
    if count == 1 {
        return quote!(Ok(#constructor(crate::tree::FromTree::from_tree(tree)?)));
    }
    let items = bindings(count);
    quote! {{
        let [#(#items),*] = crate::tree::tuple::<_, #count>(tree, TY)?;
        Ok(#constructor(#(crate::tree::FromTree::from_tree(#items)?),*))
    }}
}

fn write_tuple(items: &[proc_macro2::Ident]) -> proc_macro2::TokenStream {
    match items {
        [only] => quote!(#only.to_tree()),
        _ => quote!(T::array(vec![#(#items.to_tree()),*])),
    }
}

fn structure(path: &syn::Path, item: &syn::ItemStruct) -> proc_macro2::TokenStream {
    let name = item.ident.to_string();
    let repr = container(&item.attrs, &name);
    if repr.tagged {
        panic!("{name}: a record cannot be tagged");
    }
    let (read, write) = match &item.fields {
        Fields::Named(fields) => {
            let idents = fields.named.iter().map(|field| field.ident.as_ref());
            let write = write_named(fields);
            (
                read_named(quote!(Self), fields, repr.exact, &name),
                quote! {{ let Self { #(#idents),* } = self; #write }},
            )
        }
        Fields::Unnamed(fields) => {
            for field in &fields.unnamed {
                no_serde(&field.attrs, &name);
            }
            let items = bindings(fields.unnamed.len());
            let write = write_tuple(&items);
            (
                read_tuple(quote!(Self), items.len()),
                quote! {{ let Self(#(#items),*) = self; #write }},
            )
        }
        Fields::Unit => (
            quote! {{ crate::tree::unit(tree, TY)?; Ok(Self) }},
            quote!(T::null()),
        ),
    };
    // A newtype reads as its operand and names no error of its own.
    let ty = match &item.fields {
        Fields::Unnamed(fields) if fields.unnamed.len() == 1 => quote!(),
        _ => quote!(const TY: &str = #name;),
    };
    quote! {
        impl ToTree for #path {
            fn to_tree<T: Tree>(&self) -> T { #write }
        }
        impl FromTree for #path {
            fn from_tree<T: Tree>(tree: &T) -> Result<Self, TreeError> {
                #ty
                #read
            }
        }
    }
}

fn enumeration(path: &syn::Path, item: &syn::ItemEnum) -> proc_macro2::TokenStream {
    let name = item.ident.to_string();
    let repr = container(&item.attrs, &name);
    let mut writes = Vec::new();
    let mut units = Vec::new();
    let mut reads = Vec::new();
    for variant in &item.variants {
        no_serde(&variant.attrs, &name);
        let ident = &variant.ident;
        let text = ident.to_string();
        let (pattern, operand, read) = match &variant.fields {
            Fields::Unit => {
                units.push(quote!(#text => Ok(Self::#ident)));
                let read = if repr.tagged {
                    quote! {{ if let Some(args) = args { crate::tree::unit(args, TY)?; } Ok(Self::#ident) }}
                } else {
                    quote! {{ crate::tree::unit(tree, TY)?; Ok(Self::#ident) }}
                };
                (quote!(Self::#ident), None, read)
            }
            Fields::Unnamed(fields) => {
                for field in &fields.unnamed {
                    no_serde(&field.attrs, &name);
                }
                let items = bindings(fields.unnamed.len());
                (
                    quote!(Self::#ident(#(#items),*)),
                    Some(write_tuple(&items)),
                    read_tuple(quote!(Self::#ident), items.len()),
                )
            }
            Fields::Named(fields) => {
                let idents = fields.named.iter().map(|field| field.ident.as_ref());
                (
                    quote!(Self::#ident { #(#idents),* }),
                    Some(write_named(fields)),
                    read_named(quote!(Self::#ident), fields, repr.exact, &name),
                )
            }
        };
        writes.push(match (repr.tagged, operand) {
            (true, Some(operand)) => quote!(#pattern => crate::tree::kind(#text, Some(#operand))),
            (true, None) => quote!(#pattern => crate::tree::kind(#text, None)),
            (false, Some(operand)) => quote!(#pattern => crate::tree::variant(#text, #operand)),
            (false, None) => quote!(#pattern => T::string(#text)),
        });
        let read = match (repr.tagged, &variant.fields) {
            (true, Fields::Unit) | (false, _) => read,
            // Serde reads a missing newtype operand as a missing field.
            (true, Fields::Unnamed(fields)) if fields.unnamed.len() == 1 => {
                quote!(Ok(Self::#ident(crate::tree::operand(args, TY)?)))
            }
            (true, _) => quote! {{ let tree = crate::tree::args(args, TY)?; #read }},
        };
        reads.push(quote!(#text => #read));
    }
    let exact = repr.exact;
    let only_units = !item.variants.is_empty()
        && item
            .variants
            .iter()
            .all(|variant| matches!(variant.fields, Fields::Unit));
    if only_units && !repr.tagged {
        let idents: Vec<_> = item.variants.iter().map(|variant| &variant.ident).collect();
        let texts: Vec<_> = idents.iter().map(|ident| ident.to_string()).collect();
        return quote! {
            impl ToTree for #path {
                fn to_tree<T: Tree>(&self) -> T {
                    T::string(match self { #(Self::#idents => #texts,)* })
                }
            }
            impl FromTree for #path {
                fn from_tree<T: Tree>(tree: &T) -> Result<Self, TreeError> {
                    const TY: &str = #name;
                    match crate::tree::unit_variant(tree, TY)? {
                        #(#texts => Ok(Self::#idents),)*
                        _ => Err(TreeError::new(TY, "unknown variant")),
                    }
                }
            }
        };
    }
    let read = if repr.tagged {
        quote! {
            let (name, args) = crate::tree::tagged(tree, TY, #exact)?;
            match name {
                #(#reads,)*
                _ => Err(TreeError::new(TY, "unknown variant")),
            }
        }
    } else {
        quote! {
            if let Some(name) = tree.as_str() {
                return match name {
                    #(#units,)*
                    _ => Err(TreeError::new(TY, "unknown unit variant")),
                };
            }
            let Some((name, tree)) = tree.only_field() else {
                return Err(TreeError::new(TY, "expected a variant name or a one-field record"));
            };
            match name {
                #(#reads,)*
                _ => Err(TreeError::new(TY, "unknown variant")),
            }
        }
    };
    let write = if writes.is_empty() {
        quote!(match *self {})
    } else {
        quote!(match self { #(#writes,)* })
    };
    quote! {
        impl ToTree for #path {
            fn to_tree<T: Tree>(&self) -> T { #write }
        }
        impl FromTree for #path {
            fn from_tree<T: Tree>(tree: &T) -> Result<Self, TreeError> {
                const TY: &str = #name;
                #read
            }
        }
    }
}

/// Conversions for every public Serde-derived type, each named once.
pub fn generate(modules: &[Module<'_>]) -> String {
    let mut seen = BTreeSet::new();
    let mut out = proc_macro2::TokenStream::new();
    for module in modules {
        let file =
            syn::parse_file(module.text).unwrap_or_else(|error| panic!("{}: {error}", module.path));
        for item in &file.items {
            let (ident, attrs, generics, public) = match item {
                Item::Struct(item) => (&item.ident, &item.attrs, &item.generics, &item.vis),
                Item::Enum(item) => (&item.ident, &item.attrs, &item.generics, &item.vis),
                _ => continue,
            };
            if !derives_serde(attrs) || !matches!(public, syn::Visibility::Public(_)) {
                continue;
            }
            if !generics.params.is_empty() {
                panic!("{ident}: generic declarations are not supported");
            }
            if !seen.insert((module.path, ident.to_string())) {
                continue;
            }
            let path: syn::Path =
                syn::parse_str(&format!("{}::{ident}", module.path)).expect("type path");
            out.extend(match item {
                Item::Struct(item) => structure(&path, item),
                Item::Enum(item) => enumeration(&path, item),
                _ => unreachable!(),
            });
        }
    }
    out.to_string()
}
