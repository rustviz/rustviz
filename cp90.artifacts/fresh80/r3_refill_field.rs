struct Printer {
    model: String,
    paper: Vec<String>,
}

fn main() {
    let mut printer = Printer {
        model: String::from("LX-20"),
        paper: vec![String::from("page 1"), String::from("page 2")],
    };

    let printed = printer.paper;
    println!("Printed {} pages", printed.len());

    printer.paper = Vec::new();
    printer.paper.push(String::from("page 3"));

    println!("{} holds {} page", printer.model, printer.paper.len());
}
