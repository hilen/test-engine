use super::{Parsed, Token};
use crate::ui::CodeScope;

pub(super) fn parse(code: &str) -> Parsed {
    let mut parsed = Parsed {
        tokens: Vec::new(),
        scopes: Vec::new(),
    };
    let mut at = 0;
    let mut after_fn = false;
    while at < code.len() {
        let start = at;
        let rest = &code[start..];
        let first = rest.as_bytes()[0];
        let token = match first {
            b'/' if rest.starts_with("//") => {
                let end = rest.find('\n').map_or(code.len() + 1, |i| start + i + 1);
                parsed.scopes.push((start..end, CodeScope::Comment));
                at = end.min(code.len());
                Token::Comment
            }
            b'"' | b'\'' | b'`' => {
                at += 1;
                while let Some(&byte) = code.as_bytes().get(at) {
                    at += 1;
                    if byte == first {
                        break;
                    }
                    if byte == b'\\' && first != b'`' && at < code.len() {
                        at += 1;
                    }
                }
                parsed.scopes.push((start..at, CodeScope::String));
                Token::String
            }
            b'0'..=b'9' => {
                at += rest.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
                Token::Number
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                at += rest.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
                let word = &code[start..at];
                let next = code[at..].trim_start();
                let declares = after_fn;
                after_fn = word == "fn";
                match word {
                    "fn" | "if" | "else" | "while" | "for" | "in" | "break" | "continue" | "return"
                    | "and" | "or" | "not" | "xor" | "shl" | "shr" | "import" | "static" | "struct"
                    | "enum" | "impl" | "const" | "let" | "mut" | "match" => Token::Keyword,
                    "true" | "false" | "None" => Token::Constant,
                    _ if declares => Token::Function,
                    _ if first.is_ascii_uppercase() => Token::Type,
                    _ if next.starts_with(':') => Token::Parameter,
                    "self" => Token::Keyword,
                    _ if next.starts_with('(') => Token::Function,
                    _ => continue,
                }
            }
            _ => {
                at += rest.chars().next().unwrap().len_utf8();
                continue;
            }
        };
        parsed.tokens.push((start..at, token));
    }
    parsed
}
