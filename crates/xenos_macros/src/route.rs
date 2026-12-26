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
        let pattern: LitStr = input.parse()?;

        let mut middlewares = Vec::new();

        while !input.is_empty() {
            input.parse::<Token![,]>()?;

            if input.is_empty() {
                break;
            }

            let ident: Ident = input.parse()?;

            if ident != "middleware" {
                return Err(syn::Error::new_spanned(ident, "expected `middleware`"));
            }

            input.parse::<Token![=]>()?;

            let content;

            syn::bracketed!(content in input);

            middlewares.extend(Punctuated::<Path, Token![,]>::parse_terminated(&content)?);
        }

        Ok(RouteArgs {
            pattern,
            middlewares,
        })
    }
}

pub fn expand(method: &str, attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(attr as RouteArgs);

    let func = parse_macro_input!(item as ItemFn);

    let path = &args.pattern;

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
        let FnArg::Typed(pat_type) = arg
        else {
            return syn::Error::new_spanned(arg, "`self` is not supported")
                .into_compile_error()
                .into();
        };

        let ty = &pat_type.ty;

        let arg_ident = format_ident!("__arg_{}", i);

        let type_name = last_segment_ident(ty).unwrap_or_default();

        let extract_stmt = match type_name.as_str() {
            "PathParam" => {
                let idx = param_idx;

                param_idx += 1;

                quote! {
                    let #arg_ident = match <#ty>::extract(&__req, #idx) {
                        Ok(v) => v,
                        Err(e) => return e.into(),
                    };
                }
            }
            "QueryParams" | "State" => quote! {
                let #arg_ident = match <#ty>::extract(&__req) {
                    Ok(v) => v,
                    Err(e) => return e.into(),
                };
            },
            "JsonBody" => quote! {
                let #arg_ident = match <#ty>::extract(&mut __req).await {
                    Ok(v) => v,
                    Err(e) => return e.into(),
                };
            },
            "Request" => quote! {
                let #arg_ident = __req;
            },
            _ => {
                return syn::Error::new_spanned(
					ty,
					"unsupported parameter type (expected PathParam, QueryParams, JsonBody, State, or XRequest)",
				).into_compile_error().into();
            }
        };

        extractions.push(extract_stmt);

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

        return syn::Error::new_spanned(path, msg).into_compile_error().into();
    }

    let mw_tokens = if args.middlewares.is_empty() {
        quote! { None }
    }
    else {
        let mws = &args.middlewares;

        quote! {
            Some(&[
                #((|__req, __next| ::std::boxed::Box::pin(#mws(__req, __next))) as ::xenos::MiddlewareFn),*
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
                let __res = #fn_name(#(#call_args),*).await;
                ::xenos::Response::from(__res)
            })
        }

        ::xenos::inventory::submit! {
            ::xenos::RegisteredRoute {
                method: #method,
                pattern: #path,
                handler: #wrapper_name,
                middlewares: #mw_tokens,
            }
        }
    }
    .into()
}

fn last_segment_ident(ty: &Type) -> Option<String> {
    if let Type::Path(tp) = ty {
        tp.path
            .segments
            .last()
            .map(|s| {
                s.ident
                    .to_string()
            })
    }
    else {
        None
    }
}

fn count_route_params(pattern: &str) -> usize {
    pattern
        .split('{')
        .skip(1)
        .filter(|s| !s.starts_with('{') && s.contains('}'))
        .count()
}
