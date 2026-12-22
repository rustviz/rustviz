// Fixed error[E0505]: cannot move out of `text` because it is borrowed
struct Reader<'a> {
    text: &'a str,
    line: usize,
}

impl<'a> Reader<'a> {
    fn next_line(&mut self) -> Option<&'a str> {
        let found = self.text.lines().nth(self.line)?;
        self.line += 1;
        Some(found)
    }
}

fn main() {
    let text = String::from("one\ntwo\nthree");
    let count = {
        let mut reader = Reader { text: &text, line: 0 };
        while let Some(line) = reader.next_line() {
            println!("{line}");
        }
        reader.line
    };
    let archive = text;
    println!("{count} lines, {} bytes", archive.len());
}
