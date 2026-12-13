use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{FnArg, ItemFn, LitStr, parse_macro_input};

pub fn expand(method: &str, attr: TokenStream, item: TokenStream) -> TokenStream {
    let path = parse_macro_input!(attr as LitStr);
    let func = parse_macro_input!(item as ItemFn);

    let fn_name = &func
        .sig
        .ident;
    let vis = &func.vis;
    let wrapper_name = format_ident!("_xenos_route_{}", fn_name);

    let mut extractions = Vec::new();
    let mut call_args = Vec::new();
    let mut param_idx: usize = 0;

    for (i, arg) in func
        .sig
        .inputs
        .iter()
        .enumerate()
    {
        let FnArg::Typed(pat_type) = arg else {
            return syn::Error::new_spanned(arg, "`self` is not supported")
                .into_compile_error()
                .into();
        };
        let ty = &pat_type.ty;
        let arg_ident = format_ident!("__args__{}", i);

        let is_path_param = quote!(#ty)
            .to_string()
            .contains("PathParam");
        let idx = if is_path_param {
            let current = param_idx;
            param_idx += 1;
            current
        } else {
            0
        };

        extractions.push(quote! {
            let #arg_ident = match <#ty as ::xenos::FromXRequest>::from_x_request(&mut __req, #idx).await {
                Ok(val) => val,
                Err(resp) => return resp
            };
        });
        call_args.push(arg_ident);
    }

    let expected_params = count_route_params(&path.value());
    if expected_params != param_idx {
        let msg = format!(
            "Route `{}` defines {} path parameter(s), but handler `{}` takes {} `PathParam<T>` argument(s)",
            path.value(),
            expected_params,
            fn_name,
            param_idx
        );
        return syn::Error::new_spanned(&path, msg)
            .into_compile_error()
            .into();
    }

    quote! {
        #vis #func

        #[doc(hidden)]
        #[allow(non_snake_case)]
        fn #wrapper_name(mut __req: ::xenos::XRequest) -> ::xenos::BoxFuture {
            ::std::boxed::Box::pin(async move {
                #(#extractions)*
                let __res = #fn_name(#(#call_args),*).await;
                ::xenos::IntoXResponse::into_x_response(__res)
            })
        }

        ::xenos::inventory::submit! {
            ::xenos::RegisteredRoute {
                method: #method,
                pattern: #path,
                handler: #wrapper_name
            }
        }
    }
    .into()
}

fn count_route_params(pattern: &str) -> usize {
    let mut count = 0;
    let mut chars = pattern
        .chars()
        .peekable();

    while let Some(ch) = chars.next() {
        if ch == '{' {
            if chars.peek() == Some(&'{') {
                chars.next();
                continue;
            }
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

#[cfg(test)]
mod tests {
    use super::count_route_params;

    #[test]
    fn counts_static_and_dynamic_segments() {
        assert_eq!(count_route_params("/"), 0);
        assert_eq!(count_route_params("/users"), 0);
        assert_eq!(count_route_params("/users/{id}"), 1);
        assert_eq!(count_route_params("/users/{id}/posts/{post}"), 2);
        assert_eq!(count_route_params("/files/{*path}"), 1);
    }

    #[test]
    fn ignores_escaped_braces() {
        assert_eq!(count_route_params("/literal/{{id}}"), 0);
        assert_eq!(count_route_params("/literal/{{id}}/{real}"), 1);
    }

    #[test]
    fn unclosed_parameters_do_not_count() {
        assert_eq!(count_route_params("/users/{id"), 0);
        assert_eq!(count_route_params("/users/{id}/{post"), 1);
    }
}
