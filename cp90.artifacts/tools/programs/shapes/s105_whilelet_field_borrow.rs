struct Printer {
    jobs: Vec<String>,
    pages: usize,
}

fn print_all(printer: &mut Printer) {
    let jobs = &mut printer.jobs;
    while let Some(job) = jobs.pop() {
        println!("printing {job}");
        printer.pages += 1;
    }
    println!("{} pages", printer.pages);
}
