// shape: option juggling: Option::take and mem::replace on owned Strings.
// Found by ver13 (probes/shapes/s23_option_take_replace.rs).
use std::mem;

fn main() {
    let mut slot = Some(String::from("first"));
    let taken = slot.take();
    let mut name = String::from("old");
    let prev = mem::replace(&mut name, String::from("new"));
    println!("{:?} {:?} {prev} {name}", slot, taken);
}
