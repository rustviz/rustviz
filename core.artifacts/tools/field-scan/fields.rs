//! Feed one source path per line as program_name TAB path. Print
//! independent token coordinates for field declarations and occurrences.
use serde_json::{json, Value};
use std::io::{self, BufRead};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};

struct Fields<'a> {
    text: &'a str,
    spans: Vec<Value>,
}
impl Fields<'_> {
    fn note(&mut self, field: &impl Spanned, role: &str) {
        let span = field.span();
        let row = span.start().line;
        let start = span.byte_range().start;
        let before = self.text[..start].rfind('\n').map_or(0, |p| p + 1);
        self.spans.push(json!([
            row,
            start - before,
            span.byte_range().end - before,
            role
        ]));
    }
}
impl<'a> Visit<'a> for Fields<'_> {
    fn visit_macro(&mut self, m: &'a syn::Macro) {
        use syn::{parse::Parser, punctuated::Punctuated, Expr, Token};
        if let Ok(args) = Punctuated::<Expr, Token![,]>::parse_terminated.parse2(m.tokens.clone()) {
            for expr in &args {
                Visit::visit_expr(self, expr);
            }
        }
    }
    fn visit_expr_path(&mut self, e: &'a syn::ExprPath) {
        self.note(e, "value path");
        visit::visit_expr_path(self, e)
    }
    fn visit_field(&mut self, f: &'a syn::Field) {
        if let Some(name) = &f.ident {
            self.note(name, "declaration");
        }
        visit::visit_field(self, f);
    }
    fn visit_expr_field(&mut self, f: &'a syn::ExprField) {
        self.note(&f.member, "access");
        visit::visit_expr_field(self, f)
    }
    fn visit_field_value(&mut self, f: &'a syn::FieldValue) {
        self.note(&f.member, "constructor");
        visit::visit_field_value(self, f)
    }
    fn visit_field_pat(&mut self, f: &'a syn::FieldPat) {
        self.note(&f.member, "pattern");
        visit::visit_field_pat(self, f)
    }
}
fn main() {
    for pair in io::stdin().lock().lines() {
        let pair = pair.unwrap();
        let (tag, path) = pair.split_once('\t').unwrap();
        let raw = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
        let text = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
        let mut fields = Fields {
            text,
            spans: Vec::new(),
        };
        match syn::parse_file(text) {
            Ok(file) => {
                fields.visit_file(&file);
                println!("{}", json!([tag, fields.spans]));
            }
            Err(e) => println!("{}", json!([tag, e.to_string()])),
        }
    }
}
