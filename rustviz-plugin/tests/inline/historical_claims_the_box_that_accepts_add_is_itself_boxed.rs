enum Expr { Var(String), Num(i64), Add(Box<Expr>, Box<Expr>) }
fn main() {
    let e = Box::new(Box::new(Expr::Add(
        Box::new(Expr::Var(String::from("x"))),
        Box::new(Expr::Num(7)),
    )));
    drop(e);
}
