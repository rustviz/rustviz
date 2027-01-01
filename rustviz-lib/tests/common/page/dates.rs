//! Check the number a reader sees against the cited syntax.
//! The compiler can include extra parentheses in the diagnostic.
use super::*;
use syn::{spanned::Spanned, visit::Visit};

pub(super) fn conflict(source: &Source<'_>, sentence: &str, at: [usize; 3]) -> usize {
    let line = sentence
        .rsplit_once(" on L")
        .unwrap()
        .1
        .split_once(',')
        .unwrap()
        .0
        .parse::<usize>()
        .unwrap();
    let expected = if sentence.contains("’s arguments were ready, on L") {
        // The closing delimiter of this call can lie inside
        // several grouping parentheses. Only the inner one counts.
        struct Arguments {
            callee: usize,
            end: Option<usize>,
        }
        impl<'a> Visit<'a> for Arguments {
            fn visit_expr_call(&mut self, call: &'a syn::ExprCall) {
                if call.func.span().byte_range().start == self.callee {
                    self.end = Some(call.paren_token.span.close().start().line);
                }
                syn::visit::visit_expr_call(self, call);
            }
            fn visit_expr_method_call(&mut self, call: &'a syn::ExprMethodCall) {
                if call.method.span().byte_range().start == self.callee {
                    self.end = Some(call.paren_token.span.close().start().line);
                }
                syn::visit::visit_expr_method_call(self, call);
            }
        }
        let file = syn::parse_file(source.text).unwrap();
        let mut args = Arguments {
            callee: source.bytes(at).start - file.shebang.as_deref().map_or(0, str::len),
            end: None,
        };
        args.visit_file(&file);
        args.end.expect("call named by the conflict")
    } else {
        at[0]
    };
    assert_eq!(line, expected, "{sentence}");
    line
}
