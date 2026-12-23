fn main() {
    let mut count = 0;
    let mut click = || {
        count += 1;
        println!("Click!");
    };

    click();
    click();
    click();

    println!("Clicked {} times", count);
}
