#![allow(unused)]

struct Words {
    r#type: String,
    café: String,
}

struct Page {
    r#match: Words,
    title: String,
}

fn across(mut page: Page) {
    let a = &mut page
        .r#match // Both fields belong to these words.
        .café;
    let b = &page.r#match.r#type;
    a.push('!');
    println!("{b}");
}

fn together(page: &Page) {
    println!("{}", (page.r#match).r#type);
    println!("{}", page.r#match.café);
}

fn beside(mut page: Page) {
    let part = (page.r#match).café;
    let other = page.r#match.r#type;
    page.r#match = Words {
        r#type: part,
        café: other,
    };
}

fn shadow(mut page: Page, next: Page) {
    let word = &mut page.r#match.café;
    {
        let page = next;
        let first = page.r#match.café;
        word.push('!');
    }
    page.r#match.r#type = String::new();
}

mod private {
    pub struct Customer {
        pub name: String,
        id: u32,
    }
}

struct Order {
    buyer: private::Customer,
    code: String,
}

fn first(mut order: Order, next: String) {
    let name = order.buyer.name;
    order.buyer.name = next;
    let other = order.code;
}
