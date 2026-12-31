//! The `#[measure]` macro of [takoz](https://github.com/yenilikci/takoz). Use it
//! through that crate.

use proc_macro::{Delimiter, Group, Ident, Literal, Punct, Spacing, Span, TokenStream, TokenTree};

/// Measures every call of a function, async or not.
///
/// The name in the report is the module path and the function name. Give methods
/// a name of their own, because the macro cannot see their type:
///
/// ```ignore
/// #[takoz::measure]
/// fn parse() {}
///
/// #[takoz::measure("Client::get")]
/// async fn get(&self) {}
/// ```
///
/// A function that is not `async` but returns a future is measured only until it
/// returns. Wrap that future in `takoz::future` instead.
#[proc_macro_attribute]
pub fn measure(name: TokenStream, item: TokenStream) -> TokenStream {
    expand(name, item.into_iter().collect()).unwrap_or_else(|(span, message)| error(span, message))
}

type Failure = (Span, &'static str);

fn expand(name: TokenStream, mut item: Vec<TokenTree>) -> Result<TokenStream, Failure> {
    const NOT_A_FUNCTION: &str = "#[measure] needs a function with a body";

    let start = item.first().map_or_else(Span::call_site, TokenTree::span);
    let keyword = item
        .iter()
        .position(|token| is_ident(token, "fn"))
        .ok_or((start, NOT_A_FUNCTION))?;
    let Some(TokenTree::Group(body)) = item.pop() else {
        return Err((start, NOT_A_FUNCTION));
    };
    let Some(TokenTree::Ident(function)) = item.get(keyword + 1) else {
        return Err((start, NOT_A_FUNCTION));
    };
    if body.delimiter() != Delimiter::Brace {
        return Err((start, NOT_A_FUNCTION));
    }

    let name = scope_name(name, function)?;
    let is_async = item[..keyword].iter().any(|token| is_ident(token, "async"));
    let measured = if is_async {
        async_body(name, return_type(&item[keyword + 2..]), body.stream())
    } else {
        sync_body(name, body.stream())
    };
    let mut measured = Group::new(Delimiter::Brace, measured);
    measured.set_span(body.span());
    item.push(measured.into());
    Ok(item.into_iter().collect())
}

/// The string given to the macro, or `concat!(module_path!(), "::function")`.
fn scope_name(given: TokenStream, function: &Ident) -> Result<TokenStream, Failure> {
    let mut given = given.into_iter();
    match (given.next(), given.next()) {
        (None, _) => {
            let function = function.to_string();
            let function = function.strip_prefix("r#").unwrap_or(&function);
            let suffix = Literal::string(&format!("::{function}"));
            let mut parts = path(&["core", "module_path"]);
            parts.extend([
                punct('!'),
                group(Delimiter::Parenthesis, TokenStream::new()),
            ]);
            parts.extend([punct(','), suffix.into()]);
            let mut name = path(&["core", "concat"]);
            name.extend([punct('!'), group(Delimiter::Parenthesis, parts)]);
            Ok(name)
        }
        (Some(TokenTree::Literal(name)), None) if name.to_string().starts_with(['"', 'r']) => {
            Ok(TokenTree::from(name).into())
        }
        (Some(token), _) => Err((token.span(), "expected a name, as in #[measure(\"name\")]")),
    }
}

/// `let scope = ::takoz::scope(name); body`
fn sync_body(name: TokenStream, body: TokenStream) -> TokenStream {
    let mut code: TokenStream = [ident("let"), ident("_takoz_scope"), punct('=')]
        .into_iter()
        .collect();
    code.extend(path(&["takoz", "scope"]));
    code.extend([group(Delimiter::Parenthesis, name), punct(';')]);
    code.extend(body);
    code
}

/// `::takoz::future(name, async move { hint body }).await`
fn async_body(name: TokenStream, output: Option<TokenStream>, body: TokenStream) -> TokenStream {
    let mut inner = output.map_or_else(TokenStream::new, output_hint);
    inner.extend(body);
    let mut arguments = name;
    arguments.extend([
        punct(','),
        ident("async"),
        ident("move"),
        group(Delimiter::Brace, inner),
    ]);
    let mut code = path(&["takoz", "future"]);
    code.extend([
        group(Delimiter::Parenthesis, arguments),
        punct('.'),
        ident("await"),
    ]);
    code
}

/// `if let ::core::option::Option::Some(output) = ::core::option::Option::None::<T> { return output; }`
///
/// Never runs. An async block cannot name its output type, and without it the
/// body loses coercions such as `Box<Error>` to `Box<dyn Error>`.
fn output_hint(output: TokenStream) -> TokenStream {
    let mut code: TokenStream = [ident("if"), ident("let")].into_iter().collect();
    code.extend(path(&["core", "option", "Option", "Some"]));
    code.extend([
        group(Delimiter::Parenthesis, ident("output").into()),
        punct('='),
    ]);
    code.extend(path(&["core", "option", "Option", "None"]));
    code.extend([joint(':'), punct(':'), punct('<')]);
    code.extend(output);
    code.extend([punct('>')]);
    let early: TokenStream = [ident("return"), ident("output"), punct(';')]
        .into_iter()
        .collect();
    code.extend([group(Delimiter::Brace, early)]);
    code
}

/// The return type in a signature that starts after the function name. `None`
/// if there is none, or if it cannot be written inside the body.
fn return_type(signature: &[TokenTree]) -> Option<TokenStream> {
    let mut depth = 0_u32;
    let mut previous = ' ';
    let mut arguments = None;
    // The arguments are the first parentheses outside the generics, which can
    // hold some of their own: `<F: Fn(u8) -> u8>`.
    for (index, token) in signature.iter().enumerate() {
        match token {
            TokenTree::Punct(punct) => {
                match punct.as_char() {
                    '<' => depth += 1,
                    '>' if previous != '-' => depth = depth.saturating_sub(1),
                    _ => {}
                }
                previous = punct.as_char();
            }
            TokenTree::Group(group)
                if depth == 0 && group.delimiter() == Delimiter::Parenthesis =>
            {
                arguments = Some(index);
                break;
            }
            _ => previous = ' ',
        }
    }
    let output = after_arrow(&signature[arguments? + 1..])?;
    let end = output
        .iter()
        .position(|token| is_ident(token, "where"))
        .unwrap_or(output.len());
    let output = &output[..end];
    let never = matches!(output, [TokenTree::Punct(punct)] if punct.as_char() == '!');
    if never || mentions_impl(output.iter().cloned().collect()) {
        return None;
    }
    Some(output.iter().cloned().collect())
}

fn after_arrow(tokens: &[TokenTree]) -> Option<&[TokenTree]> {
    match tokens {
        [TokenTree::Punct(dash), TokenTree::Punct(tip), rest @ ..]
            if dash.as_char() == '-' && tip.as_char() == '>' =>
        {
            Some(rest)
        }
        _ => None,
    }
}

fn mentions_impl(tokens: TokenStream) -> bool {
    tokens.into_iter().any(|token| match token {
        TokenTree::Group(group) => mentions_impl(group.stream()),
        token => is_ident(&token, "impl"),
    })
}

fn is_ident(token: &TokenTree, text: &str) -> bool {
    matches!(token, TokenTree::Ident(ident) if ident.to_string() == text)
}

/// `::a::b`
fn path(segments: &[&str]) -> TokenStream {
    segments
        .iter()
        .flat_map(|segment| [joint(':'), punct(':'), ident(segment)])
        .collect()
}

// Mixed site: names made up here cannot clash with names in the function.
fn ident(text: &str) -> TokenTree {
    Ident::new(text, Span::mixed_site()).into()
}

fn punct(c: char) -> TokenTree {
    Punct::new(c, Spacing::Alone).into()
}

fn joint(c: char) -> TokenTree {
    Punct::new(c, Spacing::Joint).into()
}

fn group(delimiter: Delimiter, stream: TokenStream) -> TokenTree {
    Group::new(delimiter, stream).into()
}

/// `::core::compile_error! { message }`, reported at `span`.
fn error(span: Span, message: &str) -> TokenStream {
    let mut code = path(&["core", "compile_error"]);
    let message = TokenTree::from(Literal::string(message));
    code.extend([punct('!'), group(Delimiter::Brace, message.into())]);
    code.into_iter()
        .map(|mut token| {
            token.set_span(span);
            token
        })
        .collect()
}
