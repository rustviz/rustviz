fn common_friend<'a>(mine: &'a [String], yours: &[String]) -> Option<&'a String> {
    for friend in mine {
        for other in yours {
            if friend == other {
                return Some(friend);
            }
        }
    }
    None
}

fn main() {
    let mine = vec![String::from("Eva"), String::from("Omar"), String::from("Lin")];
    let yours = vec![String::from("Sam"), String::from("Lin")];

    let friend = common_friend(&mine, &yours);
    drop(yours);
    if let Some(name) = friend {
        println!("We both know {}", name);
    }
}
