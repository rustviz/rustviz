// shape: closures: a move closure around a borrowing one; an FnMut around an adder.
// Found by ver13b (probes/fresh/f06_nested_closures_move_ref.rs).
fn main() {
    let name = String::from("ferris");
    let mut count = 0;
    let greet = move || {
        let shout = || name.to_uppercase();
        format!("{}!", shout())
    };
    let mut bump = || {
        let add = |n: i32| n + 1;
        count = add(count);
    };
    bump();
    bump();
    println!("{} {}", greet(), count);
}
