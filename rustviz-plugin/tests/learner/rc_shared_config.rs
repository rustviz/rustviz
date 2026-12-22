use std::rc::Rc;

struct Service {
    name: String,
    config: Rc<String>,
}

fn main() {
    let config = Rc::new(String::from("debug=true"));
    let web = Service {
        name: String::from("web"),
        config: Rc::clone(&config),
    };
    let db = Service {
        name: String::from("db"),
        config,
    };
    println!("{} {}", web.name, web.config);
    drop(web);
    println!("{} {}", db.name, db.config);
}
