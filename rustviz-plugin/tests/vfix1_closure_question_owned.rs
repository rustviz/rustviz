fn main() {
    let lines = vec![String::from("1"), String::from("x")];
    let parse_all = |items: Vec<String>| -> Result<Vec<i32>, std::num::ParseIntError> {
        let mut out = Vec::new();
        for item in items {
            let n: i32 = item.trim().parse()?;
            out.push(n);
        }
        Ok(out)
    };
    let result = parse_all(lines);
    println!("{:?}", result);
}
