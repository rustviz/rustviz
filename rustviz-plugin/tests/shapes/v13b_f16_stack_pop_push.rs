// shape: option juggling: while let Some(top) = stack.pop() with pushes.
// Found by ver13b (probes/fresh/f16_stack_pop_push.rs).
fn main() {
    let mut stack = vec![String::from("root")];
    let mut seen = Vec::new();
    while let Some(top) = stack.pop() {
        if top.len() < 8 {
            let child = format!("{top}/c");
            stack.push(child);
        }
        seen.push(top);
    }
    println!("{:?}", seen);
}
