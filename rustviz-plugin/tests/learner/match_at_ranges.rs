fn main() {
    let ages = [3, 15, 40];
    for age in ages {
        let label = match age {
            n @ 0..=12 => format!("child {n}"),
            n @ (13 | 14 | 15) => {
                let left = 18 - n;
                format!("teen, {left} to go")
            }
            n if n < 18 => String::from("almost"),
            _ => String::from("adult"),
        };
        println!("{label}");
    }
}
