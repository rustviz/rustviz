enum Expr {
    Number(f64),
    Add(Box<Expr>, Box<Expr>),
    Divide(Box<Expr>, Box<Expr>),
}

fn eval(expr: &Expr) -> Result<f64, String> {
    match expr {
        Expr::Number(n) => Ok(*n),
        Expr::Add(a, b) => Ok(eval(a)? + eval(b)?),
        Expr::Divide(a, b) => {
            let divisor = eval(b)?;
            if divisor == 0.0 {
                return Err("Division by zero".to_string());
            }
            let number = eval(a)?;
            Ok(number / divisor)
        }
    }
}

fn main() {
    let sum = Expr::Add(Box::new(Expr::Number(4.0)), Box::new(Expr::Number(6.0)));
    let half = Expr::Divide(Box::new(sum), Box::new(Expr::Number(2.0)));
    match eval(&half) {
        Ok(result) => println!("Result: {}", result),
        Err(message) => println!("Error: {}", message),
    }
}
