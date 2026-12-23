struct Cached {
    input: u32,
    output: Option<u32>,
}

impl Cached {
    fn value(&mut self) -> u32 {
        match self.output {
            Some(output) => output,
            None => {
                println!("Calculating...");
                let output = self.input * 100;
                self.output = Some(output);
                output
            }
        }
    }

    fn set_input(&mut self, input: u32) {
        self.input = input;
        self.output = None;
    }
}

fn main() {
    let mut cached = Cached { input: 3, output: None };
    println!("{}", cached.value());
    println!("{}", cached.value());
    cached.set_input(4);
    println!("{}", cached.value());
}
