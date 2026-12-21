// shape: option juggling: a write through `**rr` where rr: &mut &mut i32.
// Found by ver13b (probes/sib/d1_double_ref_write.rs); class NC4.
fn main() {
    let mut x = 1;
    let mut rx = &mut x;
    let rr = &mut rx;
    **rr += 1;
    println!("{x}");
}
