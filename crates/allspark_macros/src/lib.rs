use proc_macro::TokenStream;
use quote::quote;
use syn::{Ident, ItemFn, parse_macro_input};

#[proc_macro_attribute]
pub fn test(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as ItemFn);
    let attrs = &input.attrs;
    let vis = &input.vis;
    let sig = &input.sig;
    let name = &sig.ident;
    let ret = &sig.output;
    let body = &input.block;

    let expanded = if sig
        .asyncness
        .is_some()
    {
        quote! {
            #[::core::prelude::v1::test]
            #(#attrs)*
            #vis fn #name() #ret {
                ::allspark::block_on(async move #body)
            }
        }
    }
    else {
        quote! {
            #[::core::prelude::v1::test]
            #(#attrs)*
            #vis fn #name() #ret #body
        }
    };

    TokenStream::from(expanded)
}

#[proc_macro_attribute]
pub fn main(attr: TokenStream, item: TokenStream) -> TokenStream {
    let arg = parse_macro_input!(attr as Option<Ident>);
    let input = parse_macro_input!(item as ItemFn);
    let attrs = &input.attrs;
    let vis = &input.vis;
    let sig = &input.sig;
    let name = &sig.ident;
    let ret = &sig.output;
    let body = &input.block;

    if sig
        .asyncness
        .is_none()
    {
        return syn::Error::new_spanned(
            sig.fn_token,
            "#[allspark::main] can only be used on async functions",
        )
        .to_compile_error()
        .into();
    }

    let keep_alive = match arg {
        Some(ref ident) if ident == "keep_alive" => true,
        Some(other) => {
            return syn::Error::new_spanned(other, "expected `keep_alive` or no arguments")
                .to_compile_error()
                .into();
        }
        None => false,
    };

    let runner = if keep_alive {
        quote! {
            ::allspark::block_on(async move {
                let __res = (async move #body).await;
                ::std::future::pending::<()>().await;
                __res
            })
        }
    }
    else {
        quote! {
            ::allspark::block_on(async move #body)
        }
    };

    TokenStream::from(quote! {
        #(#attrs)*
        #vis fn #name() #ret {
            #runner
        }
    })
}
