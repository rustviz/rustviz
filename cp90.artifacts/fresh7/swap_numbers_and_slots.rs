fn swap(a: &mut i32, b: &mut i32) {
    let temp = *a;
    *a = *b;
    *b = temp;
}

fn main() {
    let mut x = 5;
    let mut y = 10;
    swap(&mut x, &mut y);
    println!("x = {}, y = {}", x, y);

    let mut slots = vec![String::from("potion"), String::from("map"), String::from("rope")];
    slots.swap(0, 2);
    let taken = std::mem::take(&mut slots[1]);
    println!("Took the {}", taken);
    println!("Slots: {:?}", slots);
}
