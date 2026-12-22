trait Logger {
    fn log(&mut self, line: &str);
}

struct Screen;
struct Memory(Vec<String>);

impl Logger for Screen {
    fn log(&mut self, line: &str) { println!("{}", line); }
}

impl Logger for Memory {
    fn log(&mut self, line: &str) { self.0.push(line.to_string()); }
}

fn main() {
    let quiet = true;
    let mut memory = Memory(Vec::new());
    let mut screen = Screen;
    let logger: &mut dyn Logger = if quiet { &mut memory } else { &mut screen };
    logger.log("start");
    logger.log("stop");
    println!("{} lines", memory.0.len());
}
