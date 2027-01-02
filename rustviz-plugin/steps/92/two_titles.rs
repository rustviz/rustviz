#[cfg(any())]
fn title() -> String { String::from("Maps") }
fn title() -> i32 { 42 } // rustviz: hide

fn read() {
    let x = title();
    let y = x;
    let again = &x;
}
