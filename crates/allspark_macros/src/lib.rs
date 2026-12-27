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

/// Examples
/// - `#[allspark::main(workers = 4)]`: Spawns 4 workers, program ends once `main` returns
///
/// - `#[allspark::main(workers = 4, keep_alive)]`: Spawns 4 workers, runs until explicitly stopped
///
/// - `#[allspark::main(workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4))]`:
/// Custom number of workers based on the user's cpu
#[proc_macro_attribute]
pub fn main(attr: TokenStream, item: TokenStream) -> TokenStream {
	let mut keep_alive = false;
	let mut workers: Option<syn::Expr> = None;

	if !attr.is_empty() {
		let parser = syn::meta::parser(|meta| {
			if meta.path.is_ident("keep_alive") {
				keep_alive = true;
				Ok(())
			}
			else if meta.path.is_ident("workers") {
				workers = Some(meta.value()?.parse()?);
				Ok(())
			}
			else {
				Err(meta.error("expected `keep_alive` or `workers = N`"))
			}
		});
		parse_macro_input!(attr with parser);
	}

	let input = parse_macro_input!(item as ItemFn);
	let attrs = &input.attrs;
	let vis = &input.vis;
	let sig = &input.sig;
	let name = &sig.ident;
	let ret = &sig.output;
	let body = &input.block;

	if sig.asyncness.is_none() {
		return syn::Error::new_spanned(
			sig.fn_token,
			"#[allspark::main] can only be used on async functions",
		)
			.to_compile_error()
			.into();
	}

	let core_exec = if keep_alive {
		quote! {
            let __res = (async move #body).await;
            ::std::future::pending::<()>().await;
            __res
        }
	} else {
		quote! {
            (async move #body).await
        }
	};

	let runner = match workers {
		Some(n) => quote! {
        ::allspark::run_workers(#n, #keep_alive, |_| async move #body)
    },
		None if keep_alive => quote! {
        ::allspark::block_on_forever(async move #body)
    },
		None => quote! {
        ::allspark::block_on(async move #body)
    },
	};

	TokenStream::from(quote! {
        #(#attrs)*
        #vis fn #name() #ret {
            #runner
        }
    })
}
