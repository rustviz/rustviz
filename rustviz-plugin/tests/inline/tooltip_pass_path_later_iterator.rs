const OMIT: usize = 1; // rustviz: hide
fn main() {
    let a = [1, 2];
    for first in &a {
        println!("{first}");
    }
    for second in &a {
        println!("{second}");
    }
    for last in &a {
        println!("{last}");
    }
}
