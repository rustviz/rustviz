// shape: option juggling: Option<&mut i32> with as_mut / replace / take and a `**r` write.
// Found by ver13b (probes/fresh/f03_option_mut_juggle.rs); class NC4.
fn main() {
    let mut a = 1;
    let mut b = 10;
    let mut slot: Option<&mut i32> = Some(&mut a);
    if let Some(r) = slot.as_mut() {
        **r += 1;
    }
    let old = slot.replace(&mut b);
    if let Some(r) = old {
        *r += 100;
    }
    let taken = slot.take();
    if let Some(r) = taken {
        *r *= 2;
    }
    let empty = slot.is_none();
    println!("{} {} {}", a, b, empty);
}
