fn main() {
    let found = 'search: {
        for item in 0..3 {
            if item == 2 {
                break 'search true;
            }
        }
        false
    };
    println!("done");
    println!("{found}");
}
