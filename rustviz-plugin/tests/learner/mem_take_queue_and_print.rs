// Fixed error[E0507]: cannot move out of `self.queue` which is behind a mutable reference
#[derive(Default)]
struct Printer {
    queue: Vec<String>,
    printed: usize,
}

impl Printer {
    fn flush(&mut self) -> Result<usize, String> {
        for page in std::mem::take(&mut self.queue) {
            if page.is_empty() {
                return Err(format!("page {} is empty", self.printed + 1));
            }
            println!("[{page}]");
            self.printed += 1;
        }
        Ok(self.printed)
    }
}

fn main() {
    let mut printer = Printer::default();
    printer.queue.push(String::from("cover"));
    println!("{:?}", printer.flush());
    printer.queue.push(String::new());
    println!("{:?}", printer.flush());
}
