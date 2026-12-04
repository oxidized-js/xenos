//! Turns an enum with #[api(status = ..., code = "...")] into impl IntoCoreResponse

use darling::{ast::Data, FromDeriveInput, FromVariant};
use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, DeriveInput, Generics, Ident, Type};

#[derive(FromDeriveInput)]
#[darling(attributes(api), supports(enum_any))]
struct ApiErrorInput {
	ident: Ident,
	generics: Generics,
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
	msg: Option<String>
}

pub fn expand(input: TokenStream) -> TokenStream {
	let input = parse_macro_input!(input as DeriveInput);
	let parsed = match ApiErrorInput::from_derive_input(&input) {
		Ok(v) => v,
		Err(e) => return e.write_errors().into(),
	};

	let enum_name = &parsed.ident;
	let (impl_generics, ty_generics, where_clause) = parsed.generics.split_for_impl();
	let variants = parsed.data.take_enum().unwrap();

	let arms = variants.into_iter().map(|v| {
		let var_ident = &v.ident;
		let status = v.status;
		let code = &v.code;

		let pattern = match v.fields.style {
			darling::ast::Style::Unit => quote! { Self::#var_ident },
			darling::ast::Style::Tuple => quote! { Self::#var_ident(..) },
			darling::ast::Style::Struct => quote! { Self::#var_ident { .. } },
		};

		let message_expr = match v.msg {
			Some(static_msg) => quote! { #static_msg.to_string() },
			None => quote! { self.to_string() },
		};

		quote! {
            #pattern => {
                let payload = ::std::format!(
                    r#"{{"error":{{"code":{:?},"message":{:?}}}}}"#,
                    #code,
                    #message_expr
                );
                ::oxide_core::CoreResponse::json(payload).status(#status)
            }
        }
	});

	quote! {
        impl #impl_generics ::oxide_core::IntoCoreResponse for #enum_name #ty_generics #where_clause {
            fn into_core_response(self) -> ::oxide_core::CoreResponse {
                match self {
                    #(#arms),*
                }
            }
        }
    }
		.into()
}
