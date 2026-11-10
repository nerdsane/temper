//! The `#[actor]` attribute. See the `temperd` crate for what it means.
//!
//! This crate runs at compile time, so the determinism rules that hold for handlers do not apply to it.
use proc_macro::TokenStream;
use proc_macro2::Span;
use quote::{ToTokens, quote, quote_spanned};
use std::collections::BTreeSet;
use syn::{
    Ident, Item, LitInt, LitStr, Token, Type, parenthesized,
    parse::{Parse, ParseStream},
    parse_macro_input,
    punctuated::Punctuated,
    spanned::Spanned,
};

/// The most bytes a declared name may hold. An address is `<name>/<key>`, and addresses stop at 256 bytes.
const MOST_NAME_BYTES: usize = 64;

struct Args {
    name: LitStr,
    state_version: Option<LitInt>,
    handles: Vec<Type>,
    handles_span: Span,
}

impl Parse for Args {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let mut name = None;
        let mut state_version = None;
        let mut handles = None;
        let mut handles_span = Span::call_site();
        while !input.is_empty() {
            let key: Ident = input.parse()?;
            match key.to_string().as_str() {
                "name" => {
                    input.parse::<Token![=]>()?;
                    name = Some(input.parse::<LitStr>()?);
                }
                "state_version" => {
                    input.parse::<Token![=]>()?;
                    state_version = Some(input.parse::<LitInt>()?);
                }
                "handles" => {
                    handles_span = key.span();
                    let list;
                    parenthesized!(list in input);
                    let items = Punctuated::<Type, Token![,]>::parse_terminated(&list)?;
                    handles = Some(items.into_iter().collect::<Vec<_>>());
                }
                other => {
                    return Err(syn::Error::new(
                        key.span(),
                        format!(
                            "`#[actor]` takes `name`, `state_version` and `handles`, not `{other}`"
                        ),
                    ));
                }
            }
            if !input.is_empty() {
                input.parse::<Token![,]>()?;
            }
        }
        let name = name.ok_or_else(|| {
            syn::Error::new(Span::call_site(), "`#[actor]` needs `name = \"...\"`, the name its addresses use, which must never change")
        })?;
        let handles = handles.ok_or_else(|| {
            syn::Error::new(
                Span::call_site(),
                "`#[actor]` needs `handles(...)`: Rust cannot find an actor's `impl Handler<M>` blocks, so the list names each message, `Response<M>` and `Timer<P>`",
            )
        })?;
        Ok(Self {
            name,
            state_version,
            handles,
            handles_span,
        })
    }
}

/// Why a name is not allowed. A name may hold only `a-z`, `0-9`, `-` and `_`, because an address is `<name>/<key>`,
/// and with a slash in a name two different actors could have one address.
fn name_problem(name: &str) -> Option<String> {
    if name.is_empty() {
        return Some("an actor's name cannot be empty".into());
    }
    if name.len() > MOST_NAME_BYTES {
        return Some(format!(
            "an actor's name may hold at most {MOST_NAME_BYTES} bytes"
        ));
    }
    name.chars()
        .find(|c| !(c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-' || *c == '_'))
        .map(|c| {
            format!("an actor's name may hold only a-z, 0-9, - and _, and {name:?} holds {c:?}")
        })
}

fn tokens(ty: &Type) -> String {
    ty.to_token_stream().to_string().replace(' ', "")
}

fn expand(args: Args, item: Item) -> syn::Result<proc_macro2::TokenStream> {
    let (ident, generics) = match &item {
        Item::Struct(s) => (&s.ident, &s.generics),
        Item::Enum(e) => (&e.ident, &e.generics),
        other => {
            return Err(syn::Error::new(
                other.span(),
                "`#[actor]` goes on a struct or an enum",
            ));
        }
    };
    if !generics.params.is_empty() {
        return Err(syn::Error::new(
            generics.span(),
            "`#[actor]` cannot go on a generic type, because each actor type needs one fixed name. Declare one concrete wrapper type for each instantiation, each with its own name",
        ));
    }
    if let Some(problem) = name_problem(&args.name.value()) {
        return Err(syn::Error::new(args.name.span(), problem));
    }
    if args.handles.is_empty() {
        return Err(syn::Error::new(
            args.handles_span,
            "`handles(...)` is empty, so nothing could reach this actor",
        ));
    }
    let mut seen = BTreeSet::new();
    for ty in &args.handles {
        if !seen.insert(tokens(ty)) {
            return Err(syn::Error::new(
                ty.span(),
                format!("`{}` is on the list twice", tokens(ty)),
            ));
        }
    }
    let name = &args.name;
    let version = args
        .state_version
        .map_or_else(|| quote!(0), |v| v.to_token_stream());
    let accepts = args.handles.iter().map(|ty| {
        quote_spanned! {ty.span()=> impl ::temperd::Accepts<#ty> for #ident {} }
    });
    let tags = args.handles.iter().map(|ty| {
        quote_spanned! {ty.span()=> <#ty as ::temperd::Delivery>::tag() }
    });
    let arms = args.handles.iter().map(|ty| {
        quote_spanned! {ty.span()=>
            if tag == <#ty as ::temperd::Delivery>::tag() {
                let delivery = <#ty as ::temperd::Delivery>::decode_from(incoming)?;
                // No binding for the output: for a `Response` or a `Timer` it is `()`, which an author's clippy would report.
                return ::core::result::Result::Ok(<#ty as ::temperd::Delivery>::encode_output(
                    &<Self as ::temperd::Handler<#ty>>::handle(self, delivery, ctx).await?,
                ));
            }
        }
    });
    Ok(quote! {
        #item
        #(#accepts)*
        impl ::temperd::Registered for #ident {
            const NAME: &'static str = #name;
            const STATE_VERSION: u32 = #version;
            fn tags() -> ::std::vec::Vec<::std::string::String> {
                ::std::vec![#(#tags),*]
            }
            fn dispatch<'a>(
                &'a mut self,
                tag: &'a str,
                incoming: ::temperd::Incoming<'a>,
                ctx: &'a mut ::temperd::Ctx<Self>,
            ) -> ::temperd::Boxed<'a, ::std::vec::Vec<u8>> {
                ::std::boxed::Box::pin(async move {
                    #(#arms)*
                    ::core::result::Result::Err(::std::format!("{} has no handler for {tag}", #name))
                })
            }
        }
    })
}

/// Declare an actor type: its fixed name, its state version, and each message, `Response<M>` and `Timer<P>` it accepts.
///
/// ```ignore
/// #[actor(name = "account", state_version = 1, handles(Deposit, Transfer, Credit, Response<Credit>, Timer<RetryCredit>))]
/// struct Account { state: AccountState }
/// ```
#[proc_macro_attribute]
pub fn actor(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(attr as Args);
    let parsed = parse_macro_input!(item as Item);
    match expand(args, parsed.clone()) {
        Ok(out) => out.into(),
        // The type stays declared, so one wrong attribute does not also report every use of the type.
        Err(error) => {
            let error = error.to_compile_error();
            quote!(#parsed #error).into()
        }
    }
}
