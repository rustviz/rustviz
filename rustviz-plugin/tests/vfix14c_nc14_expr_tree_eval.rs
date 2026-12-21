// vfix14c NC14 (ver14 probe n16, without its `eval`): `inner` is bound only
// in the `Expr::Neg` arm, and its drop at L18 belongs to that arm's path.
enum Expr {
    Num(i64),
    Add(Box<Expr>, Box<Expr>),
    Neg(Box<Expr>),
}

fn is_num(e: &Expr) -> bool {
    matches!(e, Expr::Num(_))
}

fn simplify(e: Expr) -> Expr {
    match e {
        Expr::Neg(inner) => match *inner {
            Expr::Neg(x) => simplify(*x),
            other => Expr::Neg(Box::new(simplify(other))),
        },
        Expr::Add(l, r) => Expr::Add(Box::new(simplify(*l)), Box::new(simplify(*r))),
        num => num,
    }
}

fn main() {
    let e = Expr::Neg(Box::new(Expr::Neg(Box::new(Expr::Num(5)))));
    let s = simplify(e);
    println!("{}", is_num(&s));
}
