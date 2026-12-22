enum Expr {
    Num(i32),
    Neg(Box<Expr>),
    Add(Box<Expr>, Box<Expr>),
}
fn eval(e: &Expr) -> i32 {
    match e {
        Expr::Num(n) => *n,
        Expr::Neg(inner) => -eval(inner),
        Expr::Add(a, b) => {
            let left = eval(a);
            left + eval(b)
        }
    }
}
fn main() {
    let two = Box::new(Expr::Num(2));
    let sum = Expr::Add(two, Box::new(Expr::Neg(Box::new(Expr::Num(5)))));
    println!("{}", eval(&sum));
}
