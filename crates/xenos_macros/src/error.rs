use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{Attribute, Data, DeriveInput, Fields, Ident, LitStr,  parse_macro_input};

enum ErrorAttr {
    Message(String),
    Transparent,
    None,
}

fn parse_error_attr(attrs: &[Attribute]) -> syn::Result<ErrorAttr> {
    for attr in attrs {
        if attr
            .path()
            .is_ident("error")
        {
            if let Ok(lit) = attr.parse_args::<LitStr>() {
                return Ok(ErrorAttr::Message(lit.value()));
            }
            if let Ok(ident) = attr.parse_args::<Ident>() {
                if ident == "transparent" {
                    return Ok(ErrorAttr::Transparent);
                }
            }
            return Err(syn::Error::new_spanned(
                attr,
                "expected `#[error(\"...\")]` or `#[error(transparent)]`",
            ));
        }
    }
    Ok(ErrorAttr::None)
}

fn rewrite_positional(fmt: &str, is_unnamed: bool) -> String {
    if !is_unnamed {
        return fmt.to_owned();
    }
    let mut out = String::with_capacity(fmt.len() + 8);
    let mut chars = fmt
        .chars()
        .peekable();
    while let Some(ch) = chars.next() {
        out.push(ch);
        if ch == '{' {
            if chars.peek() == Some(&'{') {
                out.push(
                    chars
                        .next()
                        .unwrap(),
                );
            } else if chars
                .peek()
                .is_some_and(|c| c.is_ascii_digit())
            {
                out.push('_');
            }
        }
    }
    out
}

fn build_arms(
    ctor: proc_macro2::TokenStream,
    fallback_name: &Ident,
    attrs: &[Attribute],
    fields: &Fields,
    enum_name: &Ident,
    generics: &syn::Generics,
    display_arms: &mut Vec<proc_macro2::TokenStream>,
    source_arms: &mut Vec<proc_macro2::TokenStream>,
    from_impls: &mut Vec<proc_macro2::TokenStream>,
) -> syn::Result<()> {
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
    let is_unnamed = matches!(fields, Fields::Unnamed(_));
    let mut bindings = Vec::new();
    let mut source_bind = None;

    for (i, f) in fields
        .iter()
        .enumerate()
    {
        let bind = f
            .ident
            .clone()
            .unwrap_or_else(|| format_ident!("_{}", i));
        let is_from = f
            .attrs
            .iter()
            .any(|a| {
                a.path()
                    .is_ident("from")
            });
        let is_src = is_from
            || bind == "source"
            || f.attrs
                .iter()
                .any(|a| {
                    a.path()
                        .is_ident("source")
                });

        if is_src {
            source_bind = Some(bind.clone());
        }
        if is_from {
            let ty = &f.ty;
            from_impls.push(quote! {
                impl #impl_generics ::std::convert::From<#ty> for #enum_name #ty_generics #where_clause {
                    fn from(err: #ty) -> Self { #ctor(err) }
                }
            });
        }
        bindings.push(bind);
    }

    let pat = match fields {
        Fields::Unit => quote! { #ctor },
        Fields::Unnamed(_) => quote! { #ctor(#(#bindings),*) },
        Fields::Named(_) => quote! { #ctor { #(#bindings),* } },
    };

    match parse_error_attr(attrs)? {
        ErrorAttr::Transparent => {
            let first = bindings
                .first()
                .ok_or_else(|| syn::Error::new_spanned(fields, "`#[error(transparent)]` requires a field"))?;
            display_arms.push(quote! { #pat => ::std::fmt::Display::fmt(#first, f) });
            source_arms.push(quote! { #pat => ::std::error::Error::source(#first) });
        }
        ErrorAttr::Message(raw) => {
            let fmt = rewrite_positional(&raw, is_unnamed);
            display_arms.push(quote! { #pat => { #(let _ = &#bindings;)* ::std::write!(f, #fmt) } });
            if let Some(src) = source_bind {
                source_arms.push(quote! { #pat => ::std::option::Option::Some(#src) });
            }
        }
        ErrorAttr::None => {
            let text = fallback_name.to_string();
            display_arms.push(quote! { #pat => ::std::write!(f, #text) });
            if let Some(src) = source_bind {
                source_arms.push(quote! { #pat => ::std::option::Option::Some(#src) });
            }
        }
    }
    Ok(())
}

pub fn expand(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input
        .generics
        .split_for_impl();

    let (mut display_arms, mut source_arms, mut from_impls) = (Vec::new(), Vec::new(), Vec::new());

    let res = match &input.data {
        Data::Enum(e) => e
            .variants
            .iter()
            .try_for_each(|v| {
                let v_ident = &v.ident;
                build_arms(
                    quote!(Self::#v_ident),
                    v_ident,
                    &v.attrs,
                    &v.fields,
                    name,
                    &input.generics,
                    &mut display_arms,
                    &mut source_arms,
                    &mut from_impls,
                )
            }),
        Data::Struct(s) => build_arms(
            quote!(Self),
            name,
            &input.attrs,
            &s.fields,
            name,
            &input.generics,
            &mut display_arms,
            &mut source_arms,
            &mut from_impls,
        ),
        Data::Union(_) => Err(syn::Error::new_spanned(&input, "unions are not supported")),
    };

    if let Err(e) = res {
        return e
            .into_compile_error()
            .into();
    }

    let source_fn = (!source_arms.is_empty()).then(|| {
        quote! {
            fn source(&self) -> ::std::option::Option<&(dyn ::std::error::Error + 'static)> {
                match self { #(#source_arms,)* _ => ::std::option::Option::None }
            }
        }
    });

    quote! {
        impl #impl_generics ::std::fmt::Display for #name #ty_generics #where_clause {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                match self { #(#display_arms,)* }
            }
        }
        impl #impl_generics ::std::error::Error for #name #ty_generics #where_clause { #source_fn }
        #(#from_impls)*
    }
    .into()
}
