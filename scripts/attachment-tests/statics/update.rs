static mut COUNT: u32 = 0;
static WORDS: [&str; 2] = ["a", "b"];

fn bump() { unsafe { COUNT = COUNT + 1; } }

fn main() {
    bump();
    unsafe { COUNT += 1; }
    let n = WORDS.len();
    for w in WORDS.iter() { println!("{w}"); }
    println!("{n}");
}
