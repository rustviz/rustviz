// Fixed error[E0499]: cannot borrow `playlist` as mutable more than once at a time
fn main() {
    let mut playlist = vec!["rain", "sun", "wind"];
    {
        let editor = &mut playlist;
        editor.push("snow");
        if editor.len() > 3 {
            editor.remove(0);
        }
    }
    let guest = &mut playlist;
    guest.push("fog");
    println!("{playlist:?}");
}
