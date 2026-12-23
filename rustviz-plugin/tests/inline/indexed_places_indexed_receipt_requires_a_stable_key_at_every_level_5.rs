pub fn trait_call(v: &Vec<i32>) -> &i32 {
            std::ops::Index::index(v, 0)
        }
