#[derive(Debug)]
struct Book {
    title: String,
    times_read: u32,
}

fn read(mut book: Book) -> Book {
    println!("reading {}", book.title);
    book.times_read += 1;
    book
}

fn throw_away(book: Book) {
    println!("{} goes into the bin", book.title);
}

fn main() {
    let mut novel = Book {
        title: String::from("The Long Road"),
        times_read: 0,
    };
    for _ in 0..2 {
        novel = read(novel);
    }
    println!("{:?}", novel);

    if novel.times_read > 1 {
        throw_away(novel);
    } else {
        println!("keeping {}", novel.title);
    }
}
