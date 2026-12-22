struct Excerpt<'a> {
    part: &'a str,
    page: u32,
}

impl<'a> Excerpt<'a> {
    fn first_word(&self) -> &'a str {
        match self.part.split(' ').next() {
            Some(word) => word,
            None => "",
        }
    }
}

fn main() {
    let novel = String::from("Call me Ishmael. Some years ago");
    let word;
    {
        let excerpt = Excerpt { part: &novel[..16], page: 1 };
        word = excerpt.first_word();
        println!("page {}", excerpt.page);
    }
    println!("{}", word);
}
