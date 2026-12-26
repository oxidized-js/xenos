use darling::{FromDeriveInput, FromField, FromMeta, FromVariant, ast};
use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{DeriveInput, Generics, Ident, Meta, Type};

#[derive(Default, Clone)]
enum ErrorMsg {
	#[default]
	None,
	Message(String),
	Transparent,
}

impl FromMeta for ErrorMsg {
	fn from_meta(item: &Meta) -> darling::Result<Self> {
		match item {
			Meta::List(list) => {
				if let Ok(lit) = list.parse_args::<syn::LitStr>() {
					Ok(ErrorMsg::Message(lit.value()))
				} else if let Ok(ident) = list.parse_args::<Ident>() {
					if ident == "transparent" {
						Ok(ErrorMsg::Transparent)
					} else {
						Err(darling::Error::unknown_value(&ident.to_string()).with_span(&ident))
					}
				} else {
					Err(darling::Error::custom(
						"expected `#[error(\"...\")]` or `#[error(transparent)]`",
					)
						.with_span(list))
				}
			}
			_ => Err(darling::Error::unsupported_format("expected `#[error(...)]`").with_span(item)),
		}
	}
}

#[derive(FromDeriveInput)]
#[darling(supports(enum_any, struct_any), forward_attrs(error))]
struct ErrorInput {
	ident: Ident,
	generics: Generics,
	data: ast::Data<ErrorVariant, ErrorField>,
	attrs: Vec<syn::Attribute>,
}

#[derive(FromVariant)]
#[darling(forward_attrs(error))]
struct ErrorVariant {
	ident: Ident,
	fields: ast::Fields<ErrorField>,
	attrs: Vec<syn::Attribute>,
}

#[derive(FromField)]
#[darling(forward_attrs(from, source))]
struct ErrorField {
	ident: Option<Ident>,
	ty: Type,
	attrs: Vec<syn::Attribute>,
}

fn parse_msg(attrs: &[syn::Attribute]) -> darling::Result<ErrorMsg> {
	match attrs.iter().find(|a| a.path().is_ident("error")) {
		Some(attr) => ErrorMsg::from_meta(&attr.meta),
		None => Ok(ErrorMsg::None),
	}
}

fn rewrite_positional(fmt: &str, is_unnamed: bool) -> String {
	if !is_unnamed {
		return fmt.to_owned();
	}
	let mut out = String::with_capacity(fmt.len() + 8);
	let mut chars = fmt.chars().peekable();
	while let Some(ch) = chars.next() {
		out.push(ch);
		if ch == '{' {
			if chars.peek() == Some(&'{') {
				out.push(chars.next().unwrap());
			} else if chars.peek().is_some_and(|c| c.is_ascii_digit()) {
				out.push('_');
			}
		}
	}
	out
}

#[allow(clippy::too_many_arguments)]
fn build_arms(
	ctor: TokenStream,
	fallback_name: &Ident,
	attrs: &[syn::Attribute],
	fields: &ast::Fields<ErrorField>,
	enum_name: &Ident,
	generics: &Generics,
	display_arms: &mut Vec<TokenStream>,
	source_arms: &mut Vec<TokenStream>,
	from_impls: &mut Vec<TokenStream>,
) -> darling::Result<()> {
	let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
	let is_unnamed = fields.style == ast::Style::Tuple;

	let mut bindings = Vec::new();
	let mut source_bind = None;

	for (i, f) in fields.iter().enumerate() {
		let bind = f.ident.clone().unwrap_or_else(|| format_ident!("_{}", i));
		let is_from = f.attrs.iter().any(|a| a.path().is_ident("from"));
		let is_src = is_from
			|| f.attrs.iter().any(|a| a.path().is_ident("source"))
			|| bind == "source";

		if is_src {
			source_bind = Some(bind.clone());
		}

		if is_from {
			let ty = &f.ty;
			let construct = match &f.ident {
				Some(field_ident) => quote! { #ctor { #field_ident: err } },
				None => quote! { #ctor(err) },
			};
			from_impls.push(quote! {
                impl #impl_generics ::std::convert::From<#ty> for #enum_name #ty_generics #where_clause {
                    fn from(err: #ty) -> Self { #construct }
                }
            });
		}

		bindings.push(bind);
	}

	let pat = match fields.style {
		ast::Style::Unit => quote! { #ctor },
		ast::Style::Tuple => quote! { #ctor(#(#bindings),*) },
		ast::Style::Struct => quote! { #ctor { #(#bindings),* } },
	};

	let msg = parse_msg(attrs)?;

	match &msg {
		ErrorMsg::Transparent => {
			if bindings.len() != 1 {
				return Err(darling::Error::custom(
					"`#[error(transparent)]` requires exactly one field",
				));
			}
			let first = &bindings[0];
			display_arms.push(quote! { #pat => ::std::fmt::Display::fmt(#first, f) });
			source_arms.push(quote! { #pat => ::std::error::Error::source(#first) });
		}
		ErrorMsg::Message(raw) => {
			let fmt = rewrite_positional(raw, is_unnamed);
			display_arms
				.push(quote! { #pat => { #(let _ = &#bindings;)* ::std::write!(f, #fmt) } });
		}
		ErrorMsg::None => {
			let text = fallback_name.to_string();
			let ignore_pat = match fields.style {
				ast::Style::Unit => quote! { #ctor },
				ast::Style::Tuple => quote! { #ctor(..) },
				ast::Style::Struct => quote! { #ctor { .. } },
			};
			display_arms.push(quote! { #ignore_pat => ::std::write!(f, #text) });
		}
	}

	if !matches!(msg, ErrorMsg::Transparent) {
		if let Some(src) = &source_bind {
			let source_pat = match fields.style {
				ast::Style::Unit => quote! { #ctor },
				ast::Style::Tuple => {
					let pats = bindings
						.iter()
						.map(|b| if b == src { quote!(#b) } else { quote!(_) });
					quote! { #ctor(#(#pats),*) }
				}
				ast::Style::Struct => quote! { #ctor { #src, .. } },
			};
			source_arms.push(quote! { #source_pat => ::std::option::Option::Some(#src) });
		}
	}

	Ok(())
}

pub fn expand(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
	expand_inner(input.into()).into()
}

fn expand_inner(input: TokenStream) -> TokenStream {
	let parsed: DeriveInput = match syn::parse2(input) {
		Ok(p) => p,
		Err(e) => return e.into_compile_error(),
	};

	let input = match ErrorInput::from_derive_input(&parsed) {
		Ok(i) => i,
		Err(e) => return e.write_errors(),
	};

	let name = &input.ident;
	let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
	let (mut display_arms, mut source_arms, mut from_impls) = (Vec::new(), Vec::new(), Vec::new());

	let res = match &input.data {
		ast::Data::Enum(variants) => variants.iter().try_for_each(|v| {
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
		ast::Data::Struct(fields) => build_arms(
			quote!(Self),
			name,
			&input.attrs,
			fields,
			name,
			&input.generics,
			&mut display_arms,
			&mut source_arms,
			&mut from_impls,
		),
	};

	if let Err(e) = res {
		return e.write_errors();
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
}
