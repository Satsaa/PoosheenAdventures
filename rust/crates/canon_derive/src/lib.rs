//! `#[derive(Canon)]`: see the `canon` crate for the attributes.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TS;
use quote::quote;
use syn::{parse_macro_input, Data, DeriveInput, Fields, LitInt, LitStr};

#[derive(Default)]
struct Attrs {
    rename: Option<String>,
    rename_all: Option<String>,
    tag: Option<String>,
    skip: bool,
    null: bool,
    flag: bool,
    up: Option<u32>,
}

fn attrs(a: &[syn::Attribute]) -> Attrs {
    let mut out = Attrs::default();
    for at in a {
        if !at.path().is_ident("canon") {
            continue;
        }
        at.parse_nested_meta(|m| {
            if m.path.is_ident("rename") {
                out.rename = Some(m.value()?.parse::<LitStr>()?.value());
            } else if m.path.is_ident("rename_all") {
                out.rename_all = Some(m.value()?.parse::<LitStr>()?.value());
            } else if m.path.is_ident("tag") {
                out.tag = Some(m.value()?.parse::<LitStr>()?.value());
            } else if m.path.is_ident("skip") {
                out.skip = true;
            } else if m.path.is_ident("null") {
                out.null = true;
            } else if m.path.is_ident("flag") {
                out.flag = true;
            } else if m.path.is_ident("up") {
                out.up = Some(m.value()?.parse::<LitInt>()?.base10_parse()?);
            } else {
                return Err(m.error("unknown canon attribute"));
            }
            Ok(())
        })
        .expect("bad #[canon(...)]");
    }
    out
}

fn camel(s: &str) -> String {
    let mut out = String::new();
    let mut up = false;
    for c in s.trim_start_matches("r#").chars() {
        if c == '_' {
            up = true;
        } else if up {
            out.extend(c.to_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    out
}

fn case(s: &str, rule: Option<&str>) -> String {
    match rule {
        Some("lowercase") => s.to_lowercase(),
        Some("camelCase") => {
            let mut c = s.chars();
            c.next().map(|f| f.to_lowercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
        Some("kebab-case") => {
            let mut out = String::new();
            for (i, ch) in s.chars().enumerate() {
                if ch.is_uppercase() && i > 0 {
                    out.push('-');
                }
                out.extend(ch.to_lowercase());
            }
            out
        }
        _ => s.to_owned(),
    }
}

/// (to_cv statements pushing into `__f`, from_cv field initialisers) for named fields
fn named_fields(fields: &syn::FieldsNamed, ty_name: &str, access: impl Fn(&syn::Ident) -> TS) -> (Vec<TS>, Vec<TS>) {
    let mut ser = Vec::new();
    let mut de = Vec::new();
    for f in &fields.named {
        let id = f.ident.as_ref().unwrap();
        let a = attrs(&f.attrs);
        if a.skip {
            de.push(quote! { #id: ::core::default::Default::default() });
            continue;
        }
        let key = a.rename.clone().unwrap_or_else(|| camel(&id.to_string()));
        let acc = access(id);
        if let Some(n) = a.up {
            ser.push(quote! { __f.push((#key.to_owned(), ::canon::CV::Up(#n))); });
            de.push(quote! { #id: ::core::default::Default::default() });
            continue;
        }
        let is_opt = matches!(&f.ty, syn::Type::Path(p) if p.path.segments.last().is_some_and(|s| s.ident == "Option"));
        if a.flag {
            // a TS `true | undefined` flag as a `bool`: written only when true, absent reads as false
            ser.push(quote! { if *#acc { __f.push((#key.to_owned(), ::canon::CV::Bool(true))); } });
            de.push(quote! { #id: ::canon::field(__o, #key).map(<bool as ::canon::Canon>::from_cv).transpose()?.unwrap_or(false) });
            continue;
        }
        if is_opt && !a.null {
            ser.push(quote! { if let ::core::option::Option::Some(__x) = #acc { __f.push((#key.to_owned(), ::canon::Canon::to_cv(__x))); } });
        } else {
            ser.push(quote! { __f.push((#key.to_owned(), ::canon::Canon::to_cv(#acc))); });
        }
        de.push(quote! { #id: ::canon::req(__o, #key, #ty_name)? });
    }
    (ser, de)
}

#[proc_macro_derive(Canon, attributes(canon))]
pub fn derive(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = &input.ident;
    let name_s = name.to_string();
    let top = attrs(&input.attrs);
    let (ig, tg, wc) = input.generics.split_for_impl();
    let body = match &input.data {
        Data::Struct(s) => match &s.fields {
            Fields::Named(fields) => {
                let (ser, de) = named_fields(fields, &name_s, |id| quote! { &self.#id });
                quote! {
                    fn to_cv(&self) -> ::canon::CV {
                        let mut __f: ::std::vec::Vec<(::std::string::String, ::canon::CV)> = ::std::vec::Vec::new();
                        #(#ser)*
                        ::canon::CV::Obj(__f)
                    }
                    fn from_cv(v: &::canon::serde_json::Value) -> ::canon::Result<Self> {
                        let __o = ::canon::as_obj(v, #name_s)?;
                        Ok(Self { #(#de),* })
                    }
                }
            }
            Fields::Unnamed(u) if u.unnamed.len() == 1 => quote! {
                fn to_cv(&self) -> ::canon::CV { ::canon::Canon::to_cv(&self.0) }
                fn from_cv(v: &::canon::serde_json::Value) -> ::canon::Result<Self> { Ok(Self(::canon::Canon::from_cv(v)?)) }
            },
            _ => panic!("Canon: unsupported struct shape for {name_s}"),
        },
        Data::Enum(e) => {
            let rule = top.rename_all.as_deref();
            if let Some(tag) = &top.tag {
                // a union of objects told apart by a field
                let mut ser = Vec::new();
                let mut de = Vec::new();
                for v in &e.variants {
                    let vid = &v.ident;
                    let va = attrs(&v.attrs);
                    let key = va.rename.clone().unwrap_or_else(|| case(&vid.to_string(), rule));
                    match &v.fields {
                        Fields::Named(fields) => {
                            let idents: Vec<_> = fields.named.iter().map(|f| f.ident.clone().unwrap()).collect();
                            let (fs, fd) = named_fields(fields, &format!("{name_s}::{vid}"), |id| quote! { #id });
                            ser.push(quote! { Self::#vid { #(#idents),* } => {
                                let mut __f: ::std::vec::Vec<(::std::string::String, ::canon::CV)> = ::std::vec![(#tag.to_owned(), ::canon::CV::Str(#key.to_owned()))];
                                #(#fs)*
                                ::canon::CV::Obj(__f)
                            } });
                            de.push(quote! { #key => Ok(Self::#vid { #(#fd),* }), });
                        }
                        Fields::Unit => {
                            ser.push(quote! { Self::#vid => ::canon::CV::Obj(::std::vec![(#tag.to_owned(), ::canon::CV::Str(#key.to_owned()))]), });
                            de.push(quote! { #key => Ok(Self::#vid), });
                        }
                        Fields::Unnamed(_) => panic!("Canon: tagged enum {name_s}::{vid} must have named fields"),
                    }
                }
                quote! {
                    fn to_cv(&self) -> ::canon::CV { match self { #(#ser)* } }
                    fn from_cv(v: &::canon::serde_json::Value) -> ::canon::Result<Self> {
                        let __o = ::canon::as_obj(v, #name_s)?;
                        let __t = __o.get(#tag).and_then(|t| t.as_str()).ok_or_else(|| format!("{}: no {}", #name_s, #tag))?;
                        match __t { #(#de)* other => Err(format!("{}: unknown {} {:?}", #name_s, #tag, other)) }
                    }
                }
            } else {
                // a string union
                let mut ser = Vec::new();
                let mut de = Vec::new();
                for v in &e.variants {
                    let vid = &v.ident;
                    assert!(matches!(v.fields, Fields::Unit), "Canon: {name_s}::{vid}: use tag = \"...\" for enums with data");
                    let va = attrs(&v.attrs);
                    let key = va.rename.clone().unwrap_or_else(|| case(&vid.to_string(), rule));
                    ser.push(quote! { Self::#vid => #key, });
                    de.push(quote! { ::core::option::Option::Some(#key) => Ok(Self::#vid), });
                }
                quote! {
                    fn to_cv(&self) -> ::canon::CV { ::canon::CV::Str((match self { #(#ser)* }).to_owned()) }
                    fn from_cv(v: &::canon::serde_json::Value) -> ::canon::Result<Self> {
                        match v.as_str() { #(#de)* _ => Err(format!("{}: unknown value {}", #name_s, ::canon::short(v))) }
                    }
                }
            }
        }
        Data::Union(_) => panic!("Canon: unions are not supported"),
    };
    quote! { impl #ig ::canon::Canon for #name #tg #wc { #body } }.into()
}

/// (put statements, get field initialisers) for named fields; `access` gives a field's reference
fn bin_named(fields: &syn::FieldsNamed, access: impl Fn(&syn::Ident) -> TS) -> (Vec<TS>, Vec<TS>) {
    let mut put = Vec::new();
    let mut get = Vec::new();
    for f in &fields.named {
        let id = f.ident.as_ref().unwrap();
        if attrs(&f.attrs).skip {
            get.push(quote! { #id: ::core::default::Default::default() });
            continue;
        }
        let acc = access(id);
        put.push(quote! { ::canon::bin::Bin::put(#acc, __o); });
        get.push(quote! { #id: ::canon::bin::Bin::get(__r)? });
    }
    (put, get)
}

/// `#[derive(Bin)]`: see `canon::bin`.
#[proc_macro_derive(Bin, attributes(canon))]
pub fn derive_bin(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = &input.ident;
    let name_s = name.to_string();
    let (ig, tg, wc) = input.generics.split_for_impl();
    let body = match &input.data {
        Data::Struct(s) => match &s.fields {
            Fields::Named(fields) => {
                let (put, get) = bin_named(fields, |id| quote! { &self.#id });
                quote! {
                    fn put(&self, __o: &mut ::std::vec::Vec<u8>) { #(#put)* }
                    fn get(__r: &mut ::canon::bin::Reader) -> ::canon::Result<Self> { Ok(Self { #(#get),* }) }
                }
            }
            Fields::Unnamed(u) if u.unnamed.len() == 1 => quote! {
                fn put(&self, __o: &mut ::std::vec::Vec<u8>) { ::canon::bin::Bin::put(&self.0, __o) }
                fn get(__r: &mut ::canon::bin::Reader) -> ::canon::Result<Self> { Ok(Self(::canon::bin::Bin::get(__r)?)) }
            },
            Fields::Unit => quote! {
                fn put(&self, _: &mut ::std::vec::Vec<u8>) {}
                fn get(_: &mut ::canon::bin::Reader) -> ::canon::Result<Self> { Ok(Self) }
            },
            _ => panic!("Bin: unsupported struct shape for {name_s}"),
        },
        Data::Enum(e) => {
            let mut put = Vec::new();
            let mut get = Vec::new();
            for (i, v) in e.variants.iter().enumerate() {
                let vid = &v.ident;
                let i = i as u64;
                match &v.fields {
                    Fields::Named(fields) => {
                        let idents: Vec<_> = fields.named.iter().map(|f| f.ident.clone().unwrap()).collect();
                        let (fp, fg) = bin_named(fields, |id| quote! { #id });
                        put.push(quote! { #[allow(unused_variables)] Self::#vid { #(#idents),* } => { ::canon::bin::put_len(#i as usize, __o); #(#fp)* } });
                        get.push(quote! { #i => Ok(Self::#vid { #(#fg),* }), });
                    }
                    Fields::Unnamed(u) => {
                        let idents: Vec<_> = (0..u.unnamed.len()).map(|k| quote::format_ident!("__x{k}")).collect();
                        put.push(quote! { Self::#vid(#(#idents),*) => { ::canon::bin::put_len(#i as usize, __o); #(::canon::bin::Bin::put(#idents, __o);)* } });
                        let gets = idents.iter().map(|_| quote! { ::canon::bin::Bin::get(__r)? });
                        get.push(quote! { #i => Ok(Self::#vid(#(#gets),*)), });
                    }
                    Fields::Unit => {
                        put.push(quote! { Self::#vid => ::canon::bin::put_len(#i as usize, __o), });
                        get.push(quote! { #i => Ok(Self::#vid), });
                    }
                }
            }
            quote! {
                fn put(&self, __o: &mut ::std::vec::Vec<u8>) { match self { #(#put)* } }
                fn get(__r: &mut ::canon::bin::Reader) -> ::canon::Result<Self> {
                    match <u64 as ::canon::bin::Bin>::get(__r)? { #(#get)* n => Err(format!("{}: no variant {}", #name_s, n)) }
                }
            }
        }
        Data::Union(_) => panic!("Bin: unions are not supported"),
    };
    quote! { impl #ig ::canon::bin::Bin for #name #tg #wc { #body } }.into()
}
