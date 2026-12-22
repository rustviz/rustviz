struct Printer {
    paper: Option<String>,
    printed: Vec<String>,
}

impl Printer {
    fn print(&mut self, text: &str) -> Option<usize> {
        let sheet = self.paper.take()?;
        let page = format!("{sheet}: {text}");
        self.printed.push(page);
        Some(self.printed.len())
    }
}

fn main() {
    let mut printer = Printer { paper: Some(String::from("A4")), printed: Vec::new() };
    println!("{:?}", printer.print("hello"));
    println!("{:?}", printer.print("again"));
    printer.paper = Some(String::from("A5"));
    println!("{:?}", printer.print("bye"));
}
