#![allow(unused)]

fn stamp(book: &mut String, page: usize) {}

fn reserved(mut pages: Vec<usize>) {
    let old = &pages;
    let result = (pages.push(
        0
    )
    );
    let done = pages;
}

fn immediate(mut book: String) {
    let view = &book;
    let result = (stamp(
        &mut book,
        1
    )
    );
    let done = book;
}

fn through(mut r: &mut String) {
    let result = (stamp(
        r,
        2
    )
    );
}

fn at_brace(mut pages: Vec<usize>) {
    let old = &pages;
    let delivered = {
        (pages.push(3)
        )
    };
    let done = pages;
}
