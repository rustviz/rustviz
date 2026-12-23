pub struct Row { pub left: String, pub right: String }
        fn edit(s: &mut String) { s.push('!'); }
        pub fn fields(mut rows: Vec<Row>) {
            edit(&mut rows[0].right); edit(&mut rows[1].left);
        }
