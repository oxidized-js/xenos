mod api_error;
mod route;

use proc_macro::TokenStream;

#[proc_macro_derive(ApiError, attributes(api))]
pub fn derive_api_error(input: TokenStream) -> TokenStream {
	api_error::expand(input)
}

#[proc_macro_attribute]
pub fn get(attr: TokenStream, item: TokenStream) -> TokenStream{
	route::expand("GET", attr, item)
}

#[proc_macro_attribute]
pub fn post(attr: TokenStream, item: TokenStream) -> TokenStream {
	route::expand("POST", attr, item)
}

#[proc_macro_attribute]
pub fn put(attr: TokenStream, item: TokenStream) -> TokenStream {
	route::expand("PUT", attr, item)
}

#[proc_macro_attribute]
pub fn patch(attr: TokenStream, item: TokenStream) -> TokenStream {
	route::expand("PATCH", attr, item)
}

#[proc_macro_attribute]
pub fn delete(attr: TokenStream, item: TokenStream) -> TokenStream {
	route::expand("DELETE", attr, item)
}

/// Inject `get`, `post`, `put`, `patch`, and `delete` builder methods into an
/// `impl` block (currently `impl XenosServer` in `xenos/src/server.rs`).
///
/// The `xenos` crate exposes this behind its opt-in `http-methods` feature so
/// users can rely on the `#[get("/...")]` / `#[post("/...")]` route macros and
/// `register_routes()` instead. The JS bridge still uses `server.route(...)`
/// directly and does not need either API.
#[proc_macro_attribute]
pub fn generate_http_methods(_attr: TokenStream, item: TokenStream) -> TokenStream {
	let mut impl_block = syn::parse_macro_input!(item as syn::ItemImpl);

	let methods = [
		("get", "GET"),
		("post", "POST"),
		("put", "PUT"),
		("patch", "PATCH"),
		("delete", "DELETE")
	];

	for (fn_name, http_verb) in methods {
		let ident = quote::format_ident!("{}", fn_name);
		let method_item: syn::ImplItem = syn::parse_quote! {
            pub async fn #ident<F, Fut>(&self, pattern: &str, handler: F) -> ::xenos::Result<()>
            where
                F: ::std::ops::Fn(::xenos::XRequest) -> Fut + ::std::marker::Send + ::std::marker::Sync + 'static,
                Fut: ::std::future::Future<Output = ::xenos::XResponse> + ::std::marker::Send + 'static,
            {
                self.on(#http_verb, pattern, handler).await
            }
        };
		impl_block.items.push(method_item);
	}

	quote::quote!(#impl_block).into()
}