struct Timer {
    label: String,
}
impl Drop for Timer {
    fn drop(&mut self) {
        println!("{} done", self.label);
    }
}
fn work(steps: u32) -> Result<u32, String> {
    let timer = Timer { label: format!("work {steps}") };
    if steps > 3 {
        return Err(format!("{} is too long", timer.label));
    }
    let inner = Timer { label: String::from("inner") };
    let result = steps * 2;
    drop(inner);
    Ok(result)
}
fn main() {
    for steps in [2, 5] {
        match work(steps) {
            Ok(n) => println!("{n}"),
            Err(e) => println!("{e}"),
        }
    }
}
