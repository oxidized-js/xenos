//! Turns an enum with #[api(status = ..., code = "...")] into impl From<Enum> for XResponse

use darling::{FromDeriveInput, FromVariant, ast::Data};
use proc_macro::TokenStream;
use quote::quote;
use syn::{DeriveInput, Ident, Type, parse_macro_input};

#[derive(FromDeriveInput)]
#[darling(attributes(api), supports(enum_any))]
struct ApiErrorInput {
    ident: Ident,
    data: Data<ApiErrorVariant, ()>,
}

#[derive(FromVariant)]
#[darling(attributes(api))]
struct ApiErrorVariant {
    ident: Ident,
    fields: darling::ast::Fields<Type>,
    status: u16,
    code: String,
    #[darling(default)]
    msg: Option<String>,
}

pub fn expand(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);

    let parsed = match ApiErrorInput::from_derive_input(&input) {
        Ok(v) => v,
        Err(e) => {
            return e
                .write_errors()
                .into();
        }
    };

    let enum_name = &parsed.ident;

    let variants = parsed
        .data
        .take_enum()
        .unwrap();

    let arms = variants
        .into_iter()
        .map(|v| {
            let var_ident = &v.ident;

            let status = v.status;

            let code = &v.code;

            let pattern = match v
                .fields
                .style
            {
                darling::ast::Style::Unit => quote! { #enum_name::#var_ident },
                darling::ast::Style::Tuple => quote! { #enum_name::#var_ident(..) },
                darling::ast::Style::Struct => quote! { #enum_name::#var_ident { .. } },
            };

            let message_expr = match v.msg {
                Some(static_msg) => quote! { #static_msg.to_string() },
                None => quote! { err.to_string() },
            };

            quote! {
                #pattern => {
                    let payload = ::std::format!(
                        r#"{{"error":{{"code":{:?},"message":{:?}}}}}"#,
                        #code,
                        #message_expr
                    );
                    ::xenos::Response::text(payload)
                        .header("Content-Type", "application/json")
                        .status(#status)
                }
            }
        });

    quote! {
        #[doc(hidden)]
        impl ::std::convert::From<#enum_name> for ::xenos::Response {
            fn from(err: #enum_name) -> Self {
                match err {
                    #(#arms)*
                }
            }
        }
    }
    .into()
}
