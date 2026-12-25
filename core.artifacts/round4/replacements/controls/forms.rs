fn first<T>(cells: &mut Vec<T>, x: T) {
    cells[0] = x;
}
fn branch(v: &mut Vec<String>, s: String, left: bool) {
    if left { v[0] = s; } else { v[1] = s; }
}
fn looped(v: &mut Vec<String>, values: Vec<String>) {
    for x in values { v[0] = x; }
}
fn ordered(v: &mut Vec<(String, String)>, s: String) {
    v[0].1 = s;
}
fn earlier(v: &mut Vec<String>, x: String, y: String) {
    v[1] = { v[0] = x; y };
}
