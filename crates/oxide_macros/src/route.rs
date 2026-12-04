use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{parse_macro_input, FnArg, ItemFn, LitStr};

pub fn expand(method: &str, attr: TokenStream, item: TokenStream) -> TokenStream {
	let path = parse_macro_input!(attr as LitStr);
	let func = parse_macro_input!(item as ItemFn);

	// Extract the function signature
	let fn_name = &func.sig.ident;
	// Is the function private or public
	let vis = &func.vis;
	// Wrap the original function
	let wrapper_name = format_ident!("_oxide_route_{}", fn_name);

	// Generate extraction logic for each function param
	let mut extractions = Vec::new();
	let mut call_args = Vec::new();
	let mut param_idx: usize = 0;

	for (i, arg) in func.sig.inputs.iter().enumerate() {
		let FnArg::Typed(pat_type ) = arg else {
			return syn::Error::new_spanned(arg, "`self` is not supported").into_compile_error().into();
		};
		let ty = &pat_type.ty;
		let arg_ident = format_ident!("__args__{}", i);

		// Increment path-param if the type name contains `PathParam`
		let is_path_param = quote!(#ty).to_string().contains("PathParam");
		let idx = if is_path_param {
			let current = param_idx;
			param_idx += 1;
			current
		} else { 0 };

		extractions.push(quote! {
			let #arg_ident = match <#ty as ::oxide_core::FromCoreRequest>::from_core_request(&__req, #idx) {
				Ok(val) => val,
				Err(resp) => return resp
			};
		});
		call_args.push(arg_ident);
	}

	// Compile-time check: `{param}` count in route pattern must match `PathParam<T>` count
	let expected_params = count_route_params(&path.value());
	if expected_params != param_idx {
		let msg = format!(
			"Route `{}` defines {} path parameter(s), but handler `{}` takes {} `PathParam<T>` argument(s)",
			path.value(),
			expected_params,
			fn_name,
			param_idx
		);
		return syn::Error::new_spanned(&path, msg).to_compile_error().into();
	}
	quote! {
		#vis #func

		#[doc(hidden)]
		#[allow(non_snake_case)]
		fn #wrapper_name(__req: ::oxide_core::CoreRequest) ->  ::oxide_core::BoxFuture {
			::std::boxed::Box::pin(async move {
				#(#extractions)*
				let __res = #fn_name(#(#call_args), *).await;
				::oxide_core::IntoCoreResponse::into_core_response(__res)
			})
		}
		::oxide_core::inventory::submit! {
			::oxide_core::RegisteredRoute {
				method: #method,
				pattern: #path,
				handler: #wrapper_name
			}
		}
	}.into()
}

fn count_route_params(pattern: &str) -> usize {
	let mut count = 0;
	let mut chars = pattern.chars().peekable();

	while let Some(ch) = chars.next() {
		if ch == '{' {
			// Skip escaped `{{` in matchit patterns
			if chars.peek() == Some(&'{') {
				chars.next();
				continue;
			}
			// Count once we hit the closing `}`
			for inner in chars.by_ref() {
				if inner == '}' {
					count += 1;
					break;
				}
			}
		}
	}

	count
}