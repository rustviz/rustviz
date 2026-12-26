fn marked() { let same = 7; let second = same; // rustviz: skip
    let visible = second;
    let _ = (visible, same);
}

fn shadow() {
    let one = String::from("a");
    let one = one; // rustviz : skip
    let one = one;
    drop(one);
}

fn similar() {
    let label = "// rustviz: skip";
    let other = label; /* // rustviz: skip */
    let after = other; // rustviz: skipper
    let _ = after;
}
fn skipped(v: i32) -> i32 { // rustviz: skip
    let x = v + 1;
    x
}
async fn asleep(v: i32) -> i32 { // rustviz: skip
    v
}
fn live() {
    let x = 1;
    let z = skipped(x);
    let f = asleep(z);
    drop(f);
}
