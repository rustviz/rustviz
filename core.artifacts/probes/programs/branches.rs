fn tick(_: u8) -> bool { true }
fn walk(mut a: bool, b: bool, x: Option<u8>) {
    if a { tick(1); } else { tick(2); }
    if !a { tick(3); } else { tick(4); }
    if a && tick(5) { tick(6); } else { tick(7); }
    if a || tick(8) { tick(9); } else { tick(10); }
    while a {
        tick(11);
        a = false;
    }
    while let Some(_) = x {
        tick(12);
        break;
    }
    if let Some(_) = x { tick(13); } else { tick(14); }
    if !a && (b || tick(15)) { tick(16); }
}
