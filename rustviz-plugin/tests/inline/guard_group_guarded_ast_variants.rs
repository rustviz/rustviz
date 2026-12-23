// Num can skip the guard.
enum Ast {
    Add(Box<Ast>, Box<Ast>),
    Sub(Box<Ast>, Box<Ast>),
    Num(i32),
}

fn simplify(node: Ast) -> Ast {
    match node {
        Ast::Add(a, b) | Ast::Sub(a, b) if matches!(*b, Ast::Num(0)) => *a,
        other => other,
    }
}

fn main() {
    let e = Ast::Sub(Box::new(Ast::Num(7)), Box::new(Ast::Num(0)));
    let _ = simplify(e);
}
