// shape: shadowing: a name shadowed in an inner block by a clone.
// Found by ver13 (probes/shapes/s32_shadow_inner_block_clone.rs).
fn eat(s: String) {
    println!("{s}");
}

fn main() {
    let s = String::from("outer");
    {
        let s = s.clone();
        eat(s);
    }
    println!("{s}");
}
