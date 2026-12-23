// combo: recursive_enum + nested_match: nested match moves one sub-expression by value while leaving a sibling Box unmoved
enum Expr {
    Lit(i32),
    Pair(Box<Expr>, Box<Expr>),
}

fn fold_left_lit(expr: Expr) -> (i32, Option<Box<Expr>>) {
    match expr {
        Expr::Pair(lhs, rhs) => match *lhs {
            Expr::Lit(v) => (v, Some(rhs)),
            other => (0, Some(Box::new(Expr::Pair(Box::new(other), rhs)))),
        },
        Expr::Lit(v) => (v, None),
    }
}

fn main() {
    let e = Expr::Pair(Box::new(Expr::Lit(3)), Box::new(Expr::Lit(4)));
    let _ = fold_left_lit(e);
}
