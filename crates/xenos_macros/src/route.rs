use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{FnArg, Ident, ItemFn, LitStr, Path, Token, Type, parse_macro_input};

struct RouteArgs {
    pattern: LitStr,
    middlewares: Vec<Path>,
}

impl Parse for RouteArgs {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let pattern = input.parse()?;
        let mut middlewares = Vec::new();

        while !input.is_empty() {
            input.parse::<Token![,]>()?;
            if input.is_empty() {
                break;
            }

            let key: Ident = input.parse()?;
            if key != "middleware" {
                return Err(syn::Error::new_spanned(key, "expected `middleware = [fn1, fn2]`"));
            }
            input.parse::<Token![=]>()?;

            let content;
            syn::bracketed!(content in input);
            middlewares.extend(Punctuated::<Path, Token![,]>::parse_terminated(&content)?);
        }

        Ok(Self {
            pattern,
            middlewares,
        })
    }
}

pub fn expand(method: &str, attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(attr as RouteArgs);
    let func = parse_macro_input!(item as ItemFn);
    let path = &args.pattern;
    let fn_name = &func.sig.ident;
    let vis = &func.vis;
    let wrapper_name = format_ident!("_xenos_route_{}", fn_name);

    let mut extractions = Vec::new();
    let mut call_args = Vec::new();
    let mut param_idx = 0;

    for (index, arg) in func.sig.inputs.iter().enumerate() {
        let FnArg::Typed(pat_type) = arg else {
            return syn::Error::new_spanned(arg, "`self` is not supported")
                .into_compile_error()
                .into();
        };
        let ty = &pat_type.ty;
        let arg_ident = format_ident!("__arg_{index}");
        let type_name = last_segment_ident(ty).unwrap_or_default();

        let extraction = match type_name.as_str() {
            "PathParam" => {
                let index = param_idx;
                param_idx += 1;
                quote! {
                    let #arg_ident = match <#ty>::extract(&__req, #index) {
                        Ok(value) => value,
                        Err(error) => return ::xenos::Response::from(error),
                    };
                }
            }
            "QueryParams" | "State" => quote! {
                let #arg_ident = match <#ty>::extract(&__req) {
                    Ok(value) => value,
                    Err(error) => return ::xenos::Response::from(error),
                };
            },
            "JsonBody" => quote! {
                let #arg_ident = match <#ty>::extract(&__req).await {
                    Ok(value) => value,
                    Err(error) => return ::xenos::Response::from(error),
                };
            },
            "Request" => quote! {
                let #arg_ident = __req;
            },
            _ => {
                return syn::Error::new_spanned(
                    ty,
                    "unsupported parameter type (expected PathParam, QueryParams, JsonBody, State, or Request)",
                )
                .into_compile_error()
                .into();
            }
        };

        extractions.push(extraction);
        call_args.push(arg_ident);
    }

    let expected_params = count_route_params(&path.value());
    if expected_params != param_idx {
        let message = format!(
            "Route `{}` defines {} path parameter(s), but handler `{}` takes {} `PathParam<T>` argument(s)",
            path.value(),
            expected_params,
            fn_name,
            param_idx
        );
        return syn::Error::new_spanned(path, message)
            .into_compile_error()
            .into();
    }

    let middleware_list = if args.middlewares.is_empty() {
        quote! { None }
    } else {
        let middlewares = &args.middlewares;
        quote! {
            Some(&[
                #((|req, next| ::std::boxed::Box::pin(#middlewares(req, next))) as ::xenos::MiddlewareFn),*
            ])
        }
    };

    quote! {
        #vis #func

        #[doc(hidden)]
        #[allow(non_snake_case)]
        fn #wrapper_name(mut __req: ::xenos::Request) -> ::xenos::BoxFuture {
            ::std::boxed::Box::pin(async move {
                #(#extractions)*
                let response = #fn_name(#(#call_args),*).await;
                ::xenos::Response::from(response)
            })
        }

        ::xenos::inventory::submit! {
            ::xenos::RegisteredRoute {
                method: #method,
                pattern: #path,
                handler: #wrapper_name,
                middlewares: #middleware_list,
            }
        }
    }
    .into()
}

fn last_segment_ident(ty: &Type) -> Option<String> {
    if let Type::Path(type_path) = ty {
        type_path.path.segments.last().map(|segment| segment.ident.to_string())
    } else {
        None
    }
}

fn count_route_params(pattern: &str) -> usize {
    let bytes = pattern.as_bytes();
    let mut count = 0;
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index] != b'{' {
            index += 1;
        } else if bytes.get(index + 1) == Some(&b'{') {
            index += 2;
        } else if let Some(relative_end) = bytes[index + 1..].iter().position(|byte| *byte == b'}') {
            count += 1;
            index += relative_end + 2;
        } else {
            break;
        }
    }

    count
}

#[cfg(test)]
mod tests {
    use super::count_route_params;

    #[test]
    fn counts_path_parameters_and_catch_alls() {
        assert_eq!(count_route_params("/"), 0);
        assert_eq!(count_route_params("/users/{id}/posts/{post}"), 2);
        assert_eq!(count_route_params("/files/{*path}"), 1);
    }

    #[test]
    fn ignores_escaped_braces() {
        assert_eq!(count_route_params("/literal/{{id}}"), 0);
        assert_eq!(count_route_params("/literal/{{id}}/{real}"), 1);
    }

    #[test]
    fn ignores_unclosed_parameters() {
        assert_eq!(count_route_params("/users/{id"), 0);
    }
}
