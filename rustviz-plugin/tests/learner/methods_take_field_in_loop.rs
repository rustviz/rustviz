struct Printer {
    page: Option<String>,
}

impl Printer {
    fn eject(&mut self) -> usize {
        let mut sheets = 0;
        while let Some(page) = self.page.take() {
            println!("{page}");
            sheets += 1;
        }
        sheets
    }
}

fn main() {
    let mut printer = Printer { page: Some(String::from("one")) };
    println!("{}", printer.eject());
    println!("{}", printer.page.is_none());
}
