use proc_macro::TokenStream;
use quote::{ToTokens, format_ident, quote};
use syn::{
    __private::TokenStream2, Attribute, FnArg, GenericArgument, GenericParam, Generics, ImplItem, Item,
    ItemImpl, ItemTrait, LitStr, Path, PathArguments, ReceiverKind, ReturnType, Safety, Signature, TraitItem,
    Type, TypeParamBound, Visibility, WherePredicate, parse_macro_input, parse_quote,
};

use crate::view::ViewArgs;

pub fn design_calls_impl(attr: TokenStream, stream: TokenStream) -> TokenStream {
    let root = parse_macro_input!(attr as ViewArgs).root;
    let item = parse_macro_input!(stream as Item);
    if !cfg!(feature = "design") {
        return item.into_token_stream().into();
    }
    let calls = match &item {
        Item::Impl(block) => impl_calls(&root, block),
        Item::Trait(block) => Ok(trait_calls(&root, block)),
        _ => Err(syn::Error::new_spanned(
            &item,
            "`design_calls` goes on an impl block or a trait",
        )),
    };
    match calls {
        Ok(calls) => quote! {
            #item
            const _: () = {
                #[#root::__internal_macro_deps::ctor::ctor(unsafe, crate_path = #root::__internal_macro_deps::ctor)]
                fn register() {
                    #(#calls)*
                }
            };
        }
        .into(),
        Err(error) => error.to_compile_error().into(),
    }
}

fn impl_calls(root: &Path, block: &ItemImpl) -> syn::Result<Vec<TokenStream2>> {
    let Type::Path(self_path) = &*block.self_ty else {
        return Err(syn::Error::new_spanned(
            &block.self_ty,
            "`design_calls` needs a named type",
        ));
    };
    if block.trait_.is_some() || !block.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &block.self_ty,
            "`design_calls` goes on a plain impl block with no generics",
        ));
    }
    let owner = self_path
        .path
        .segments
        .last()
        .map_or_else(String::new, |segment| segment.ident.to_string());
    let self_ty = &block.self_ty;
    let mut calls = Vec::new();
    for item in &block.items {
        let ImplItem::Fn(method) = item else {
            continue;
        };
        if !matches!(method.vis, Visibility::Public(_)) {
            continue;
        }
        let call = Call {
            root,
            owner: &owner,
            target: quote!(#self_ty),
            function: quote!(<#self_ty>::),
            sig: &method.sig,
            statics: true,
        };
        if let Some(tokens) = call.tokens() {
            let cfgs = cfgs(&method.attrs);
            calls.push(quote! { #(#cfgs)* #tokens });
        }
    }
    Ok(calls)
}

/// The methods of a trait every view has, like `ViewData`, are called on
/// any view, so they are kept under `*`.
fn trait_calls(root: &Path, block: &ItemTrait) -> Vec<TokenStream2> {
    let name = &block.ident;
    let mut calls = Vec::new();
    for item in &block.items {
        let TraitItem::Fn(method) = item else {
            continue;
        };
        if needs_sized(&method.sig) {
            continue;
        }
        let call = Call {
            root,
            owner: "*",
            target: quote!(dyn #root::ui::View),
            function: quote!(#name::),
            sig: &method.sig,
            statics: false,
        };
        if let Some(tokens) = call.tokens() {
            let cfgs = cfgs(&method.attrs);
            calls.push(quote! { #(#cfgs)* #tokens });
        }
    }
    calls
}

fn cfgs(attrs: &[Attribute]) -> Vec<&Attribute> {
    attrs.iter().filter(|attr| attr.path().is_ident("cfg")).collect()
}

fn needs_sized(sig: &Signature) -> bool {
    sig.generics.where_clause.as_ref().is_some_and(|clause| {
        clause.predicates.iter().any(|predicate| {
            let WherePredicate::Type(predicate) = predicate else {
                return false;
            };
            predicate.bounded_ty.to_token_stream().to_string() == "Self"
                && predicate
                    .bounds
                    .iter()
                    .any(|bound| bound.to_token_stream().to_string() == "Sized")
        })
    })
}

enum Receiver {
    Ref,
    Weak,
    Static,
}

enum Argument {
    Plain { ty: Box<Type>, by_ref: bool },
    Closure { inputs: Vec<Type> },
}

struct Call<'a> {
    root:     &'a Path,
    owner:    &'a str,
    target:   TokenStream2,
    function: TokenStream2,
    sig:      &'a Signature,
    statics:  bool,
}

impl Call<'_> {
    fn tokens(&self) -> Option<TokenStream2> {
        let sig = self.sig;
        if sig.asyncness.is_some() || matches!(sig.safety, Safety::Unsafe(_)) {
            return None;
        }
        let receiver = receiver(sig)?;
        if !generics_named_by_inputs(sig) {
            return None;
        }
        let root = self.root;
        let name = &sig.ident;
        let owner = LitStr::new(self.owner, name.span());
        let name_str = LitStr::new(&name.to_string(), name.span());

        let mut lets = Vec::new();
        let mut passes = Vec::new();
        let typed: Vec<&Type> = sig
            .inputs
            .iter()
            .filter_map(|input| match input {
                FnArg::Typed(typed) => Some(&*typed.ty),
                FnArg::Receiver(_) => None,
            })
            .collect();
        for (index, ty) in typed.iter().enumerate() {
            let arg = format_ident!("a{index}");
            match argument(ty, &sig.generics)? {
                Argument::Plain { ty, by_ref } => {
                    lets.push(quote! {
                        let #arg = <#ty as #root::ui::design::FromValue>::from_value(&args[#index])?;
                    });
                    passes.push(if by_ref { quote!(&#arg) } else { quote!(#arg) });
                }
                Argument::Closure { inputs } => {
                    lets.push(quote! {
                        let #arg = #root::ui::design::closure_of(&args[#index])?;
                    });
                    let params: Vec<_> = (0..inputs.len()).map(|param| format_ident!("p{param}")).collect();
                    passes.push(quote! {
                        move |#(#params: #inputs),*| {
                            #arg.call(vec![#(#root::ui::design::IntoValue::into_value(#params)),*]);
                        }
                    });
                }
            }
        }
        let count = typed.len();
        let function = &self.function;
        let target = &self.target;
        let tokens = match receiver {
            Receiver::Ref => quote! {
                #root::ui::design::register_call(#owner, #name_str, |target, args| {
                    #root::ui::design::arity(args, #count)?;
                    #(#lets)*
                    <#target as #root::ui::design::DesignTarget>::with_ref(target, |this| {
                        #root::ui::design::IntoValue::into_value(#function #name(this, #(#passes),*))
                    })
                });
            },
            Receiver::Weak => quote! {
                #root::ui::design::register_call(#owner, #name_str, |target, args| {
                    #root::ui::design::arity(args, #count)?;
                    #(#lets)*
                    <#target as #root::ui::design::DesignTarget>::with_weak(target, |this| {
                        #root::ui::design::IntoValue::into_value(#function #name(this, #(#passes),*))
                    })
                });
            },
            Receiver::Static if self.statics => quote! {
                #root::ui::design::register_static(#owner, #name_str, |args| {
                    #root::ui::design::arity(args, #count)?;
                    #(#lets)*
                    Ok(#root::ui::design::IntoValue::into_value(#function #name(#(#passes),*)))
                });
            },
            Receiver::Static => return None,
        };
        Some(tokens)
    }
}

fn receiver(sig: &Signature) -> Option<Receiver> {
    let Some(receiver) = sig.receiver() else {
        return Some(Receiver::Static);
    };
    match &receiver.kind {
        ReceiverKind::Reference(_, _, mutability) => mutability.is_none().then_some(Receiver::Ref),
        ReceiverKind::Typed(_, ty) => {
            let Type::Path(path) = &**ty else {
                return None;
            };
            let weak = path.path.segments.last().is_some_and(|segment| segment.ident == "Weak");
            weak.then_some(Receiver::Weak)
        }
        _ => None,
    }
}

fn argument(ty: &Type, generics: &Generics) -> Option<Argument> {
    match ty {
        Type::Reference(reference) if reference.lifetime.is_none() => Some(Argument::Plain {
            ty:     Box::new(owned(&reference.elem, generics)?),
            by_ref: true,
        }),
        Type::Reference(_) => None,
        Type::ImplTrait(imp) => from_bounds(imp.bounds.iter().collect(), generics),
        Type::Path(path) => match generic_bounds(path, generics) {
            Some(bounds) => from_bounds(bounds, generics),
            None => Some(Argument::Plain {
                ty:     Box::new(concrete(ty, generics)?),
                by_ref: false,
            }),
        },
        _ => Some(Argument::Plain {
            ty:     Box::new(concrete(ty, generics)?),
            by_ref: false,
        }),
    }
}

fn owned(elem: &Type, generics: &Generics) -> Option<Type> {
    match elem {
        Type::Path(path) if path.path.is_ident("str") => Some(parse_quote!(String)),
        Type::Slice(slice) => {
            let item = concrete(&slice.elem, generics)?;
            Some(parse_quote!(Vec<#item>))
        }
        _ => concrete(elem, generics),
    }
}

/// The type the reader builds for an argument of type `ty`, or `None` when
/// it names a generic, a reference or `Self` that it cannot stand in for.
fn concrete(ty: &Type, generics: &Generics) -> Option<Type> {
    match ty {
        Type::ImplTrait(imp) => plain_of_bounds(&imp.bounds.iter().collect::<Vec<_>>(), generics),
        Type::Tuple(tuple) => {
            let items = tuple
                .elems
                .iter()
                .map(|item| concrete(item, generics))
                .collect::<Option<Vec<_>>>()?;
            Some(parse_quote!((#(#items),*)))
        }
        Type::Path(path) => {
            if let Some(bounds) = generic_bounds(path, generics) {
                return plain_of_bounds(&bounds, generics);
            }
            if path.qself.is_some() || path.path.is_ident("Self") {
                return None;
            }
            let mut path = path.clone();
            for segment in &mut path.path.segments {
                if let PathArguments::AngleBracketed(arguments) = &mut segment.arguments {
                    for argument in &mut arguments.args {
                        match argument {
                            GenericArgument::Type(inner) => *inner = concrete(inner, generics)?,
                            GenericArgument::Lifetime(_) => {}
                            _ => return None,
                        }
                    }
                }
                if matches!(segment.arguments, PathArguments::Parenthesized(_)) {
                    return None;
                }
            }
            Some(Type::Path(path))
        }
        Type::Array(array) => {
            let item = concrete(&array.elem, generics)?;
            let len = &array.len;
            let len_text = len.to_token_stream().to_string();
            let generic_len = generics.params.iter().any(|param| match param {
                GenericParam::Const(param) => param.ident == len_text,
                _ => false,
            });
            (!generic_len).then(|| parse_quote!([#item; #len]))
        }
        _ => None,
    }
}

fn generic_bounds<'a>(path: &syn::TypePath, generics: &'a Generics) -> Option<Vec<&'a TypeParamBound>> {
    let ident = path.path.get_ident()?;
    let param = generics.params.iter().find_map(|param| match param {
        GenericParam::Type(param) if param.ident == *ident => Some(param),
        _ => None,
    })?;
    let mut bounds: Vec<&TypeParamBound> = param.bounds.iter().collect();
    if let Some(clause) = &generics.where_clause {
        for predicate in &clause.predicates {
            if let WherePredicate::Type(predicate) = predicate
                && let Type::Path(bounded) = &predicate.bounded_ty
                && bounded.path.is_ident(ident)
            {
                bounds.extend(predicate.bounds.iter());
            }
        }
    }
    Some(bounds)
}

const MARKERS: &[&str] = &[
    "Send", "Sync", "Copy", "Clone", "Sized", "Unpin", "Default", "Debug",
];

fn main_bound<'a>(bounds: &[&'a TypeParamBound]) -> Option<&'a syn::TraitBound> {
    bounds.iter().find_map(|bound| match bound {
        TypeParamBound::Trait(bound) => {
            let last = bound.path.segments.last()?;
            (!MARKERS.contains(&last.ident.to_string().as_str())).then_some(bound)
        }
        _ => None,
    })
}

fn from_bounds(bounds: Vec<&TypeParamBound>, generics: &Generics) -> Option<Argument> {
    let bound = main_bound(&bounds)?;
    let last = bound.path.segments.last()?;
    if ["Fn", "FnMut", "FnOnce"].contains(&last.ident.to_string().as_str()) {
        let PathArguments::Parenthesized(arguments) = &last.arguments else {
            return None;
        };
        let inputs = arguments
            .inputs
            .iter()
            .map(|input| (!mentions_generic(&input.ty, generics)).then(|| input.ty.clone()))
            .collect::<Option<Vec<_>>>()?;
        // A design closure gives back nothing, so it stands in only for a
        // closure that returns nothing or a generic like `R` of `on_tap`.
        let returns_nothing = match &arguments.output {
            ReturnType::Default => true,
            ReturnType::Type(_, output) => match &**output {
                Type::Path(path) => generic_bounds(path, generics).is_some(),
                Type::Tuple(tuple) => tuple.elems.is_empty(),
                _ => false,
            },
        };
        return returns_nothing.then_some(Argument::Closure { inputs });
    }
    Some(Argument::Plain {
        ty:     Box::new(plain_of_bounds(&bounds, generics)?),
        by_ref: false,
    })
}

fn plain_of_bounds(bounds: &[&TypeParamBound], generics: &Generics) -> Option<Type> {
    let bound = main_bound(bounds)?;
    let last = bound.path.segments.last()?;
    let first_type = || match &last.arguments {
        PathArguments::AngleBracketed(arguments) => {
            arguments.args.iter().find_map(|argument| match argument {
                GenericArgument::Type(ty) => Some(ty),
                _ => None,
            })
        }
        _ => None,
    };
    match last.ident.to_string().as_str() {
        "ToLabel" | "Display" | "ToString" | "ToImage" => Some(parse_quote!(String)),
        "AsRef" => {
            let inner = first_type()?;
            (inner.to_token_stream().to_string() == "str").then(|| parse_quote!(String))
        }
        "Into" => concrete(first_type()?, generics),
        "ToF32" => Some(parse_quote!(f32)),
        "IntoIterator" => {
            let PathArguments::AngleBracketed(arguments) = &last.arguments else {
                return None;
            };
            let item = arguments.args.iter().find_map(|argument| match argument {
                GenericArgument::AssocType(assoc) if assoc.ident == "Item" => Some(&assoc.ty),
                _ => None,
            })?;
            let item = concrete(item, generics)?;
            Some(parse_quote!(Vec<#item>))
        }
        _ => None,
    }
}

fn mentions_generic(ty: &Type, generics: &Generics) -> bool {
    let text = ty.to_token_stream().to_string();
    text.contains("impl ")
        || generics.params.iter().any(|param| match param {
            GenericParam::Type(param) => text
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|word| param.ident == word),
            _ => false,
        })
}

/// A generic type of a method that no argument names, like `To` of
/// `add_transition::<From, To>()`, cannot be inferred from a call by name.
fn generics_named_by_inputs(sig: &Signature) -> bool {
    let inputs: Vec<String> = sig
        .inputs
        .iter()
        .filter_map(|input| match input {
            FnArg::Typed(typed) => Some(typed.ty.to_token_stream().to_string()),
            FnArg::Receiver(_) => None,
        })
        .collect();
    sig.generics.params.iter().all(|param| match param {
        GenericParam::Type(param) => {
            let name = param.ident.to_string();
            inputs
                .iter()
                .any(|input| input.split(|c: char| !c.is_alphanumeric() && c != '_').any(|word| word == name))
        }
        _ => true,
    })
}
