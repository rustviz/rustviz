// Fixed error[E0381]: used binding `number` is possibly-uninitialized
fn seat(row: &str) -> Result<u32, String> {
    let number: u32;
    if let Some(digits) = row.strip_prefix("row ") {
        number = digits.parse().map_err(|_| format!("bad number {digits}"))?;
    } else {
        return Err(format!("not a row: {row}"));
    }
    println!("row {number}");
    Ok(number * 10)
}

fn main() {
    for row in ["row 4", "row x", "door"] {
        match seat(row) {
            Ok(first) => println!("seats from {first}"),
            Err(problem) => println!("{problem}"),
        }
    }
}
