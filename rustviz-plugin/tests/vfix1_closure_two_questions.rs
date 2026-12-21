fn main() {
    let both = |a: &str, b: &str| -> Result<Vec<i32>, std::num::ParseIntError> {
        let mut out = Vec::new();
        out.push(a.parse::<i32>()?);
        out.push(b.parse::<i32>()?);
        Ok(out)
    };
    println!("{:?}", both("1", "2"));
}
