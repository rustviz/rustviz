// combo: recursive_enum + panic_unwind: when evaluating the left Box<Expr> panics, the unwind cleanup path drops the un-evaluated right Box<Expr>
enum Expr {
    Val(i32),
    Div(Box<Expr>, Box<Expr>),
}

fn eval(expr: Expr) -> i32 {
    match expr {
        Expr::Val(n) => n,
        Expr::Div(lhs, rhs) => {
            let a = eval(*lhs);
            let b = eval(*rhs);
            if b == 0 {
                panic!("div by zero");
            }
            a / b
        }
    }
}

fn main() {
    let e = Expr::Div(Box::new(Expr::Val(10)), Box::new(Expr::Val(2)));
    let _ = eval(e);
}
