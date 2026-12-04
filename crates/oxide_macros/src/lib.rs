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

/// Because oxide_core already depends on oxide_macros, we can put a `#[generate_http_methods] `attribute macro
/// on `impl CoreServer` in oxide_core/src/server.rs to inject get, post, put, patch, and delete into
/// `CoreServer` at compile time.
///
/// This also allowed the JS bridge to keep calling server.get(...) / server.post(...)
/// while the Rust side uses `#[get("/...")]` + server.register_routes().await?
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
            pub async fn #ident<F, Fut>(&self, pattern: &str, handler: F) -> ::oxide_core::Result<()>
            where
                F: ::std::ops::Fn(::oxide_core::CoreRequest) -> Fut + ::std::marker::Send + ::std::marker::Sync + 'static,
                Fut: ::std::future::Future<Output = ::oxide_core::CoreResponse> + ::std::marker::Send + 'static,
            {
                self.on(#http_verb, pattern, handler).await
            }
        };
		impl_block.items.push(method_item);
	}

	quote::quote!(#impl_block).into()
}