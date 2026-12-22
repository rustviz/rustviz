// A comment inside a comment ends where the outer one does.
fn main() {
    let name = String::from("Ada"); /* outer /* inner */ still
    a comment */ let kept = name;
    println!("{kept}");
}
