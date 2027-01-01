fn main() {
    let mut menu = String::from("Soup");
    let bread = true;
    let salad = false;

    if bread && salad {
        menu.push_str(", bread and salad");
    } else if bread || salad {
        let side = if bread {
            String::from(", bread")
        } else {
            String::from(", salad")
        };
        menu.push_str(&side);
    }
    println!("{menu}");
}
