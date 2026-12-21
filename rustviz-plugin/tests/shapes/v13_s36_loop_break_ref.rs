// shape: loops: loop { break &v[i] } with a reference value.
// Found by ver13 (probes/shapes/s36_loop_break_ref.rs).
fn main() {
    let v = vec![String::from("x"), String::from("yy")];
    let mut i = 0;
    let found = loop {
        if v[i].len() == 2 {
            break &v[i];
        }
        i += 1;
    };
    println!("{found}");
}
