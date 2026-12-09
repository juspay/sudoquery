//! `#[authorized]` and `declare_resource!` for dashboard-server's OpenFGA
//! checks. The generated code refers to `crate::authz`, so they only work
//! inside dashboard-server.

use proc_macro::TokenStream;
use proc_macro2::Span;
use quote::quote;
use syn::{FnArg, Ident, ItemFn, Path, parse_macro_input, parse_quote};

const RESOURCE_ALIAS: &str = "__authz_resource";

/// `declare_resource!(Workspace)` makes `#[authorized(CanEdit)]` in this
/// file mean `crate::authz::workspace::CanEdit`.
#[proc_macro]
pub fn declare_resource(input: TokenStream) -> TokenStream {
    let resource = parse_macro_input!(input as Ident);
    let module = Ident::new(&snake_case(&resource.to_string()), resource.span());
    let alias = Ident::new(RESOURCE_ALIAS, Span::call_site());
    quote! {
        #[allow(unused_imports)]
        use crate::authz::#module as #alias;
    }
    .into()
}

/// Injects `_authz: crate::authz::AuthZ<P>` as the handler's first
/// argument, so the check runs before any other extractor, the request body
/// included, and registers the handler in `crate::authz::ActionRegistry`.
#[proc_macro_attribute]
pub fn authorized(attr: TokenStream, item: TokenStream) -> TokenStream {
    let permission = parse_macro_input!(attr as Path);
    let mut handler = parse_macro_input!(item as ItemFn);

    if handler.sig.asyncness.is_none() {
        return error(
            handler.sig.fn_token,
            "#[authorized] goes on an async handler",
        );
    }
    if let Some(FnArg::Receiver(receiver)) = handler.sig.inputs.first() {
        return error(receiver, "#[authorized] handlers cannot take self");
    }

    let permission = resolve(permission);
    handler
        .sig
        .inputs
        .insert(0, parse_quote!(_authz: crate::authz::AuthZ<#permission>));

    let handler_name = handler.sig.ident.to_string();
    quote! {
        ::inventory::submit! {
            crate::authz::ActionRegistry::new(
                file!(),
                #handler_name,
                <#permission as crate::authz::Permission>::OBJECT_TYPE,
                <#permission as crate::authz::Permission>::RELATION,
            )
        }

        #handler
    }
    .into()
}

fn resolve(permission: Path) -> Path {
    if permission.leading_colon.is_some() {
        return permission;
    }
    let first = permission.segments.first().map(|s| s.ident.to_string());
    match (permission.segments.len(), first.as_deref()) {
        (_, Some("crate" | "self" | "super")) => permission,
        (1, _) => {
            let alias = Ident::new(RESOURCE_ALIAS, Span::call_site());
            parse_quote!(#alias::#permission)
        }
        _ => parse_quote!(crate::authz::#permission),
    }
}

fn snake_case(name: &str) -> String {
    let mut snake = String::with_capacity(name.len() + 4);
    for (i, c) in name.chars().enumerate() {
        if c.is_uppercase() {
            if i > 0 {
                snake.push('_');
            }
            snake.extend(c.to_lowercase());
        } else {
            snake.push(c);
        }
    }
    snake
}

fn error(tokens: impl quote::ToTokens, message: &str) -> TokenStream {
    syn::Error::new_spanned(tokens, message)
        .to_compile_error()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(tokens: proc_macro2::TokenStream) -> String {
        let resolved = resolve(syn::parse2(tokens).unwrap());
        quote!(#resolved).to_string().replace(' ', "")
    }

    #[test]
    fn a_bare_permission_uses_the_declared_resource() {
        assert_eq!(path(quote!(CanEdit)), "__authz_resource::CanEdit");
    }

    #[test]
    fn a_qualified_permission_is_relative_to_crate_authz() {
        assert_eq!(
            path(quote!(organization::CanCreateWorkspace)),
            "crate::authz::organization::CanCreateWorkspace"
        );
    }

    #[test]
    fn absolute_paths_are_kept() {
        assert_eq!(
            path(quote!(crate::authz::workspace::CanView)),
            "crate::authz::workspace::CanView"
        );
        assert_eq!(path(quote!(::x::CanView)), "::x::CanView");
    }

    #[test]
    fn resource_names_become_module_names() {
        assert_eq!(snake_case("Workspace"), "workspace");
        assert_eq!(snake_case("Organization"), "organization");
        assert_eq!(snake_case("LiveDashboard"), "live_dashboard");
    }
}
