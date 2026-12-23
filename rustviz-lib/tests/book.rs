//! The Rust Book corpus: `rustviz-plugin/tests/book/*.rs`, 127 short
//! programs in the style of The Rust Programming Language (chapters 4 to
//! 15, plus a few extras).
//!
//! The table says, per program, what its page must tell the reader and at
//! which mark, as facts (`common/facts.rs`), not as sentences. Each was
//! reviewed by hand against Rust. See `rustviz-plugin/tests/book/README.md`.
//!
//! `RV_BOOK_ONLY=c4_,m_1` runs only the programs whose id starts with one of
//! the prefixes; `RV_BOOK_DUMP=<dir>` writes every mark with its texts.
//!
//! Like the other corpora, this runs the *installed* plugin (`cargo rv-plugin`).

mod common;

use common::facts::{Fact::*, How::*};
use common::figures::{Corpus, Program, PROGRAM};

const BOOK: &[Program] = &[
    // Chapter 4: ownership, references, slices
    Program {
        id: "c4_01_clone",
        says: &[("s1@L3:dot", Ends("s1", Shared)), ("s1@L5:dot", Drops("s1")), ("s2@L5:dot", Drops("s2"))],
        ..PROGRAM
    },
    Program {
        id: "c4_02_copy_tuple",
        says: &[("p>q@L3:arrow", Copies("p", ""))],
        ..PROGRAM
    },
    Program {
        id: "c4_03_move_inner_block",
        says: &[("s1>s2@L4:arrow", Moves("s1", "s2")), ("s2@L6:dot", Drops("s2"))],
        denies: &[("s1@L9:dot", Drops("s1"))],
        ..PROGRAM
    },
    Program {
        id: "c4_04_move_let_plain",
        says: &[("s1>s2@L3:arrow", Moves("s1", "s2")), ("s2@L5:dot", Drops("s2"))],
        denies: &[("s1@L5:dot", Drops("s1"))],
        ..PROGRAM
    },
    Program {
        id: "c4_05_gives_ownership",
        says: &[("some_string>caller@L3:arrow", Moves("some_string", "caller")), ("gives_ownership>s1@L7:arrow", Gets("s1"))],
        denies: &[("some_string@L4:dot", Drops("some_string"))],
        ..PROGRAM
    },
    Program {
        id: "c4_06_nll_shared_then_mut",
        says: &[
            ("s>r1@L3:arrow", Gets("r1")),
            ("s>r2@L4:arrow", Gets("r2")),
            ("s>r3@L6:arrow", Gets("r3")),
            ("r1>s@L5:arrow", Ends("s", Shared)),
            ("s@L9:dot", Drops("s")),
        ],
        ..PROGRAM
    },
    Program {
        id: "c4_07_first_word_loop",
        says: &[("s@L1:dot", Gets("s")), ("first_word>word@L13:arrow", Gets("word"))],
        ..PROGRAM
    },
    Program {
        id: "c4_08_string_slices",
        says: &[("s>hello@L3:arrow", Gets("hello")), ("s>world@L4:arrow", Gets("world"))],
        ..PROGRAM
    },
    Program {
        id: "c4_09_first_word_str",
        says: &[
            ("s>caller@L8:arrow", Anything),
            ("s@L1:dot", Gets("s")),
            ("word>my_string@L14:arrow", Ends("my_string", Shared)),
            ("my_string@L15:dot", Drops("my_string")),
        ],
        ..PROGRAM
    },
    Program {
        id: "c4_10_str_literal_copy",
        says: &[("s>t@L3:arrow", Copies("s", ""))],
        ..PROGRAM
    },
    Program {
        id: "c4_11_array_slice",
        says: &[("a>slice@L3:arrow", Gets("slice")), ("a@L5:dot", Scope("a"))],
        ..PROGRAM
    },
    Program {
        id: "c4_12_move_then_reassign",
        says: &[("s@L1:dot", Gets("s")), ("s>takes@L7:arrow", Moves("s", "takes")), ("s@L10:dot", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "c4_13_change_then_use",
        says: &[
            ("some_string@L1:dot", Gets("some_string")),
            ("some_string@L2:dot", Borrows("*some_string", Mutable)),
            ("s@L7:dot", Borrows("s", Mutable)),
            ("s@L9:dot", Drops("s")),
        ],
        ..PROGRAM
    },
    Program {
        id: "c4_14_partial_move_field",
        says: &[("p.name>n@L8:arrow", Moves("p.name", "n")), ("n@L10:dot", Drops("n"))],
        ..PROGRAM
    },
    Program {
        id: "c4_15_mutate_copy_int",
        says: &[("x>caller@L3:arrow", Copies("x", "")), ("a>add_one@L8:arrow", Copies("a", "")), ("add_one>b@L8:arrow", Gets("b"))],
        ..PROGRAM
    },
    // Chapter 5: structs and methods
    Program {
        id: "c5_01_struct_field_read",
        says: &[("user1.username@L16:dot", Scope("user1.username")), ("user1.email@L16:dot", Scope("user1.email"))],
        ..PROGRAM
    },
    Program {
        id: "c5_02_struct_field_assign",
        says: &[
            ("user1.email@L11:dot", Drops("user1.email")),
            ("user1.username@L13:dot", Scope("user1.username")),
            ("user1.email@L13:dot", Scope("user1.email")),
        ],
        ..PROGRAM
    },
    Program {
        id: "c5_03_build_user_shorthand",
        says: &[
            ("email@L7:dot", Gets("email")),
            ("username>caller@L10:arrow", Moves("username", "caller")),
            ("email>caller@L11:arrow", Moves("email", "caller")),
            ("u.username@L18:dot", Scope("u.username")),
            ("u.email@L18:dot", Scope("u.email")),
        ],
        denies: &[("email@L13:dot", Drops("email")), ("username@L13:dot", Drops("username"))],
        ..PROGRAM
    },
    Program {
        id: "c5_04_struct_update",
        says: &[
            ("user2.username@L18:dot", Scope("user2.username")),
            ("user1.email@L18:dot", Drops("user1.email")),
            ("user2.email@L18:dot", Scope("user2.email")),
            ("user1@L18:dot", Gone("user1.username")),
            ("user1@L18:dot", Drops("user1.email")),
        ],
        ..PROGRAM
    },
    Program {
        id: "c5_05_tuple_struct",
        says: &[("black.0>r@L5:arrow", Copies("black.0", "")), ("black.2@L6:dot", Borrows("black.2", Shared)), ("black@L7:dot", Scope("black"))],
        ..PROGRAM
    },
    Program {
        id: "c5_06_method_mut_self",
        says: &[("self.n@L7:dot", Gets("self.n")), ("self@L6:dot", Gets("self")), ("c@L13:dot", Borrows("c", Mutable)), ("c@L16:dot", Scope("c"))],
        ..PROGRAM
    },
    Program {
        id: "c5_07_method_self_consume",
        says: &[("self@L6:dot", Gets("self")), ("self.name>caller@L7:arrow", Moves("self.name", "caller")), ("self@L7:dot", NoUse("self"))],
        denies: &[("p@L15:dot", Drops("p"))],
        ..PROGRAM
    },
    Program {
        id: "c5_08_assoc_fn_square",
        says: &[("Rectangle::square>sq@L13:arrow", Gets("sq")), ("sq@L15:dot", Scope("sq"))],
        ..PROGRAM
    },
    Program {
        id: "c5_09_can_hold",
        says: &[
            ("self@L7:dot", Gets("self")),
            ("other@L7:dot", Gets("other")),
            ("rect1@L15:dot", Ends("rect1", Shared)),
            ("rect2@L15:dot", Ends("rect2", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "c5_10_one_field_getter",
        says: &[("self@L6:dot", Gets("self")), ("c@L13:dot", Ends("c", Shared))],
        ..PROGRAM
    },
    Program {
        id: "c5_11_derive_debug",
        says: &[("rect1@L9:call", Borrows("rect1", Shared)), ("rect1@L11:dot", Scope("rect1"))],
        ..PROGRAM
    },
    Program {
        id: "c5_12_dbg_macro",
        says: &[("scale@L8:dot", Gets("scale")), ("rect1@L14:dot", Scope("rect1"))],
        ..PROGRAM
    },
    // Chapter 6: enums and matching
    Program {
        id: "c6_01_enum_data",
        says: &[("home>_a@L9:arrow", Moves("home", "_a")), ("loopback>_b@L10:arrow", Moves("loopback", "_b")), ("_b@L11:dot", Drops("_b"))],
        denies: &[("loopback@L11:dot", Drops("loopback"))],
        ..PROGRAM
    },
    Program {
        id: "c6_02_match_coin",
        says: &[
            ("c>value_in_cents@L19:arrow", Moves("c", "value_in_cents")),
            ("coin@L15:dot", Scope("coin")),
            ("value_in_cents>v@L19:arrow", Gets("v")),
        ],
        ..PROGRAM
    },
    Program {
        id: "c6_03_plus_one",
        says: &[("five>plus_one@L10:arrow", Copies("five", "")), ("plus_one>six@L10:arrow", Gets("six"))],
        ..PROGRAM
    },
    Program {
        id: "c6_04_match_moves_string",
        says: &[("s@L4:dot", Drops("s"))],
        denies: &[("opt@L7:dot", Drops("opt"))],
        ..PROGRAM
    },
    Program {
        id: "c6_05_match_on_ref",
        says: &[("s>opt@L4:arrow", Ends("opt", Shared)), ("s@L4:dot", Gets("s")), ("opt@L8:dot", Drops("opt"))],
        ..PROGRAM
    },
    Program {
        id: "c6_06_if_let_copy",
        says: &[("config_max>max@L3:arrow", Anything), ("max@L4:dot", Ends("max", Shared))],
        denies: &[("max@L5:dot", Drops("max")), ("config_max@L6:dot", Drops("config_max"))],
        ..PROGRAM
    },
    Program {
        id: "c6_07_if_let_else_string",
        says: &[("n@L5:dot", Sometimes(&Drops("n")))],
        denies: &[("name@L8:dot", Drops("name"))],
        ..PROGRAM
    },
    Program {
        id: "c6_08_let_else",
        says: &[
            ("s>x@L4:arrow", Anything),
            ("x>caller@L5:arrow", Moves("x", "caller")),
            ("describe>d@L9:arrow", Gets("d")),
            ("d@L11:dot", Drops("d")),
        ],
        denies: &[("s@L6:dot", Drops("s")), ("x@L6:dot", Drops("x"))],
        ..PROGRAM
    },
    Program {
        id: "c6_09_option_unwrap_or",
        says: &[("x@L4:dot", Ends("x", Shared))],
        ..PROGRAM
    },
    Program {
        id: "c6_10_match_guard",
        says: &[("n@L4:dot", Borrows("n", Shared)), ("n>x@L4:arrow", Sometimes(&Copies("n", "")))],
        ..PROGRAM
    },
    Program {
        id: "c6_11_enum_method",
        says: &[("s@L10:dot", Ends("s", Shared)), ("m@L17:dot", Ends("m", Shared)), ("m@L20:dot", Drops("m"))],
        ..PROGRAM
    },
    // Chapter 8: collections
    Program {
        id: "c8_01_vec_new_push",
        says: &[("Vec::new>v@L2:arrow", Gets("v")), ("v@L3:dot", Borrows("v", Mutable)), ("v@L6:dot", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "c8_02_vec_index_ref",
        says: &[("v>third@L3:arrow", Gets("third"))],
        ..PROGRAM
    },
    Program {
        id: "c8_03_vec_get_match",
        says: &[("v>third@L3:arrow", Borrows("v", Shared)), ("v@L8:dot", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "c8_04_vec_for_ref",
        says: &[("v>i@L3:arrow", Gets("i")), ("v@L5:dot", Ends("v", Shared)), ("v@L6:dot", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "c8_05_vec_for_mut",
        says: &[("v>i@L3:arrow", Gets("i"))],
        ..PROGRAM
    },
    Program {
        id: "c8_06_vec_push_string",
        says: &[("s>push@L4:arrow", Moves("s", "push")), ("v@L4:dot", Borrows("v", Mutable)), ("v@L6:dot", Drops("v"))],
        denies: &[("s@L6:dot", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "c8_07_vec_index_copy",
        says: &[("v@L4:dot", Borrows("v", Mutable)), ("first@L6:dot", Scope("first"))],
        ..PROGRAM
    },
    Program {
        id: "c8_08_string_push_char",
        says: &[("s@L3:dot", Borrows("s", Mutable)), ("s@L5:dot", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "c8_09_string_add",
        says: &[("s1>+@L4:arrow", Moves("s1", "")), ("s2@L6:dot", Drops("s2")), ("s3@L6:dot", Drops("s3"))],
        denies: &[("s1@L6:dot", Drops("s1"))],
        ..PROGRAM
    },
    Program {
        id: "c8_10_format_macro",
        says: &[("s@L5:dot", Gets("s")), ("s1@L7:dot", Drops("s1")), ("s@L7:dot", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "c8_11_string_chars",
        says: &[("s@L3:dot", Borrows("s", Shared)), ("s@L5:dot", Ends("s", Shared)), ("s@L6:dot", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "c8_12_hashmap_insert_get",
        says: &[
            ("scores@L5:dot", Borrows("scores", Mutable)),
            ("scores@L7:call", Borrows("scores", Shared)),
            ("team_name@L7:dot", Ends("team_name", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "c8_13_hashmap_moves_keys",
        says: &[
            ("field_name>insert@L7:arrow", Moves("field_name", "insert")),
            ("field_value>insert@L7:arrow", Moves("field_value", "insert")),
            ("map@L9:dot", Drops("map")),
        ],
        denies: &[("field_name@L9:dot", Drops("field_name"))],
        ..PROGRAM
    },
    Program {
        id: "c8_14_hashmap_entry",
        says: &[("map@L11:dot", Drops("map"))],
        ..PROGRAM
    },
    Program {
        id: "c8_15_vec_for_by_value",
        says: &[("s@L3:dot", Gets("s"))],
        denies: &[("v@L6:dot", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "c8_16_as_str",
        says: &[("s>t@L3:arrow", Borrows("s", Shared)), ("t>s@L4:arrow", Ends("s", Shared))],
        ..PROGRAM
    },
    // Chapter 9: errors
    Program {
        id: "c9_01_result_match",
        says: &[("e@L5:dot", Drops("e"))],
        denies: &[("r@L7:dot", Drops("r"))],
        ..PROGRAM
    },
    Program {
        id: "c9_02_parse_unwrap",
        says: &[("n@L2:dot", Gets("n"))],
        denies: &[("n@L4:dot", Drops("n"))],
        ..PROGRAM
    },
    Program {
        id: "c9_03_expect_string",
        says: &[("s@L5:dot", Drops("s"))],
        denies: &[("maybe@L5:dot", Drops("maybe"))],
        ..PROGRAM
    },
    Program {
        id: "c9_04_question_option",
        says: &[("v@L1:dot", Gets("v")), ("v@L2:dot", Borrows("*v", Shared)), ("v@L8:dot", Ends("v", Shared)), ("v@L9:dot", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "c9_05_early_err_return",
        says: &[("String::from>caller@L3:arrow", Anything)],
        ..PROGRAM
    },
    Program {
        id: "c9_06_panic_branch",
        says: &[("v@L3:dot", Ends("v", Shared))],
        ..PROGRAM
    },
    Program {
        id: "c9_07_question_result_string",
        says: &[("s@L1:dot", Gets("s")), ("double>r@L7:arrow", Gets("r")), ("r@L9:dot", Scope("r"))],
        ..PROGRAM
    },
    Program {
        id: "c9_08_unwrap_or_else",
        says: &[("caller>e@L3:arrow", Gets("e")), ("e@L3:dot", Drops("e"))],
        denies: &[("r@L5:dot", Drops("r"))],
        ..PROGRAM
    },
    // Chapter 10: generics, traits, lifetimes
    Program {
        id: "c10_01_largest_generic",
        says: &[
            ("largest@L5:dot", Gets("largest")),
            ("list>largest@L2:arrow", Gets("largest")),
            ("list@L1:dot", Gets("list")),
            ("result>number_list@L14:arrow", Ends("number_list", Shared)),
            ("number_list@L15:dot", Drops("number_list")),
        ],
        ..PROGRAM
    },
    Program {
        id: "c10_02_generic_struct_method",
        says: &[("self@L7:dot", Gets("self")), ("p@L14:call", Borrows("p", Shared))],
        ..PROGRAM
    },
    Program {
        id: "c10_03_trait_impl",
        says: &[("self@L11:dot", Gets("self")), ("t@L18:dot", Ends("t", Shared)), ("t.username@L19:dot", Scope("t.username"))],
        ..PROGRAM
    },
    Program {
        id: "c10_04_trait_default",
        says: &[("a@L15:dot", Ends("a", Shared)), ("a.title@L17:dot", Scope("a.title"))],
        ..PROGRAM
    },
    Program {
        id: "c10_05_impl_trait_param",
        says: &[("item@L3:dot", Gets("item")), ("s@L9:dot", Ends("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "c10_06_longest",
        says: &[("result>string1@L9:arrow", Ends("string1", Shared)), ("x@L1:dot", Gets("x"))],
        ..PROGRAM
    },
    Program {
        id: "c10_07_longest_inner_scope",
        says: &[
            ("result>string1@L10:arrow", Ends("string1", Shared)),
            ("result>string2@L10:arrow", Ends("string2", Shared)),
            ("string2@L11:dot", Drops("string2")),
        ],
        ..PROGRAM
    },
    Program {
        id: "c10_08_generic_by_value",
        says: &[("s>show@L9:arrow", Moves("s", "show")), ("n>show@L11:arrow", Copies("n", ""))],
        denies: &[("s@L13:dot", Drops("s"))],
        ..PROGRAM
    },
    // Chapter 13: closures and iterators
    Program {
        id: "c13_01_closure_param",
        says: &[("add_one@L2:dot", Gets("add_one")), ("add_one>y@L3:arrow", Gets("y"))],
        ..PROGRAM
    },
    Program {
        id: "c13_02_fnonce_move_return",
        says: &[("f@L4:dot", NoUse("f")), ("s>f@L3:arrow", Moves("s", "f")), ("t@L6:dot", Drops("t"))],
        denies: &[("s@L6:dot", Drops("s")), ("f@L6:dot", Drops("f"))],
        ..PROGRAM
    },
    Program {
        id: "c13_03_fnmut_counter",
        says: &[("inc>count@L5:arrow", Ends("count", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "c13_04_thread_spawn_move",
        says: &[("list@L4:dot", Gets("list"))],
        denies: &[("list@L8:dot", Drops("list"))],
        ..PROGRAM
    },
    Program {
        id: "c13_05_closure_to_fn",
        says: &[("k@L7:dot", Borrows("k", Shared)), ("f@L1:dot", Gets("f")), ("apply>r@L7:arrow", Gets("r"))],
        ..PROGRAM
    },
    Program {
        id: "c13_06_iter_map_collect",
        says: &[("v1@L3:dot", Borrows("v1", Shared)), ("v1@L6:dot", Drops("v1"))],
        ..PROGRAM
    },
    Program {
        id: "c13_07_into_iter_filter",
        says: &[("shoes>shoes_in_size@L11:arrow", Moves("shoes", "shoes_in_size")), ("shoes_in_size>mine@L11:arrow", Gets("mine"))],
        denies: &[("shoes@L7:dot", Drops("shoes"))],
        ..PROGRAM
    },
    Program {
        id: "c13_08_iter_mut",
        says: &[("v@L3:dot", Borrows("v", Mutable)), ("v@L5:dot", Ends("v", Mutable)), ("v@L7:dot", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "c13_09_iter_sum",
        says: &[("v1@L3:dot", Borrows("v1", Shared))],
        ..PROGRAM
    },
    Program {
        id: "c13_10_iter_next",
        says: &[
            ("v1_iter>v1@L5:arrow", Ends("v1", Shared)),
            ("v1>v1_iter@L3:arrow", Borrows("v1", Shared)),
            ("v1_iter@L4:dot", Borrows("v1_iter", Mutable)),
        ],
        ..PROGRAM
    },
    Program {
        id: "c13_11_sort_by_key_fnmut",
        says: &[
            ("num_sort_operations@L4:dot", Borrows("num_sort_operations", Mutable)),
            ("list@L4:dot", Borrows("list", Mutable)),
            ("list@L9:dot", Scope("list")),
        ],
        ..PROGRAM
    },
    Program {
        id: "c13_12_closure_borrow_then_use",
        says: &[("only_borrows>list@L5:arrow", Ends("list", Shared)), ("list@L7:dot", Drops("list"))],
        ..PROGRAM
    },
    // Chapter 15: smart pointers
    Program {
        id: "c15_01_box_deref",
        says: &[("x>Box::new@L3:arrow", Copies("x", "")), ("Box::new>y@L3:arrow", Gets("y")), ("y@L6:dot", Drops("y"))],
        ..PROGRAM
    },
    Program {
        id: "c15_02_cons_list",
        says: &[("list@L9:dot", Gets("list")), ("list>_l@L10:arrow", Moves("list", "_l")), ("_l@L11:dot", Drops("_l"))],
        denies: &[("list@L11:dot", Drops("list"))],
        ..PROGRAM
    },
    Program {
        id: "c15_03_ref_deref",
        says: &[("x>y@L3:arrow", Gets("y"))],
        ..PROGRAM
    },
    Program {
        id: "c15_04_mybox_deref_coercion",
        says: &[("self@L7:dot", Gets("self")), ("name@L12:dot", Gets("name")), ("m@L18:dot", Ends("m", Shared)), ("m.0@L19:dot", Scope("m.0"))],
        ..PROGRAM
    },
    Program {
        id: "c15_05_rc_strong_count",
        says: &[("a@L5:dot", Ends("a", Shared)), ("a@L7:dot", Drops("a")), ("b@L7:dot", Drops("b"))],
        ..PROGRAM
    },
    Program {
        id: "c15_06_rc_method_clone",
        says: &[("a@L5:dot", Ends("a", Shared)), ("b@L7:dot", Drops("b"))],
        ..PROGRAM
    },
    Program {
        id: "c15_07_refcell_borrow_mut",
        says: &[("c@L5:call", Borrows("c", Shared)), ("c@L6:call", Borrows("c", Shared)), ("c@L7:dot", Drops("c"))],
        ..PROGRAM
    },
    Program {
        id: "c15_08_rc_refcell",
        says: &[
            ("value@L6:dot", Ends("value", Shared)),
            ("value@L7:dot", Borrows("value", Shared)),
            ("a@L8:call", Borrows("a", Shared)),
            ("a@L9:dot", Drops("a")),
            ("value@L9:dot", Drops("value")),
        ],
        ..PROGRAM
    },
    Program {
        id: "c15_09_drop_early",
        says: &[("self@L6:dot", Gets("self")), ("c>drop@L13:arrow", Moves("c", "drop"))],
        denies: &[("c@L15:dot", Drops("c"))],
        ..PROGRAM
    },
    Program {
        id: "c15_10_box_string_move",
        says: &[("b>c@L3:arrow", Moves("b", "c")), ("c@L5:dot", Drops("c"))],
        denies: &[("b@L5:dot", Drops("b"))],
        ..PROGRAM
    },
    Program {
        id: "m_01_shadow_type_change",
        says: &[("spaces₂@L5:dot", Scope("spaces₂")), ("spaces@L2:dot", Gets("spaces"))],
        ..PROGRAM
    },
    Program {
        id: "m_02_shadow_inner_block",
        says: &[
            ("String::from>x@L2:arrow", Gets("x")),
            ("String::from>x₂@L4:arrow", Gets("x₂")),
            ("x₂@L6:dot", Drops("x₂")),
            ("x@L8:dot", Drops("x")),
        ],
        ..PROGRAM
    },
    Program {
        id: "m_03_nested_block_borrow",
        says: &[("a>r@L5:arrow", Gets("r")), ("b@L7:dot", Drops("b")), ("a@L9:dot", Drops("a"))],
        ..PROGRAM
    },
    Program {
        id: "m_04_loop_break_string",
        says: &[("counter@L2:dot", Gets("counter")), ("s@L10:dot", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "m_05_while_let_pop",
        says: &[("stack@L3:dot", Borrows("stack", Mutable)), ("stack@L6:dot", Drops("stack"))],
        ..PROGRAM
    },
    Program {
        id: "m_06_tuple_index",
        says: &[
            ("tup.1@L2:dot", Gets("tup.1")),
            ("tup.0>x@L3:arrow", Copies("tup.0", "")),
            ("tup.0>five_hundred@L4:arrow", Copies("tup.0", "")),
            ("five_hundred@L5:dot", Borrows("five_hundred", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "m_07_tuple_var_destructure_move",
        says: &[("pair.0>a@L3:arrow", Moves("pair.0", "a")), ("pair.1>b@L3:arrow", Moves("pair.1", "b")), ("a@L5:dot", Drops("a"))],
        ..PROGRAM
    },
    Program {
        id: "m_08_early_return_string",
        says: &[
            ("String::from>caller@L5:arrow", Anything),
            ("s>caller@L3:arrow", Moves("s", "caller")),
            ("s>pick@L10:arrow", Moves("s", "pick")),
            ("pick>r@L10:arrow", Gets("r")),
        ],
        denies: &[("s@L12:dot", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "m_09_struct_destructure",
        says: &[("p.x>x@L8:arrow", Copies("p.x", "")), ("p.y>y@L8:arrow", Copies("p.y", ""))],
        ..PROGRAM
    },
    Program {
        id: "m_10_for_range_break",
        says: &[("s@L9:dot", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "m_11_unreachable_arm",
        says: &[("s@L9:dot", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "m_12_method_chain_trim_len",
        says: &[("s@L3:dot", Borrows("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "m_13_return_ref_from_vec",
        says: &[("v@L1:dot", Gets("v")), ("f>v@L8:arrow", Ends("v", Shared)), ("v@L9:dot", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "m_14_while_counter",
        says: &[("number@L2:dot", Gets("number"))],
        ..PROGRAM
    },
    Program {
        id: "m_15_struct_vec_field_method",
        says: &[
            ("self@L6:dot", Gets("self")),
            ("s.items@L13:dot", Ends("s", Mutable)),
            ("s.items@L14:dot", Ends("s.items", Shared)),
            ("s.items@L15:dot", Scope("s.items")),
        ],
        ..PROGRAM
    },
    Program {
        id: "m_16_match_range",
        says: &[("n@L2:dot", Gets("n"))],
        ..PROGRAM
    },
    Program {
        id: "m_17_borrow_mut_then_read",
        says: &[("x>r@L3:arrow", Gets("r")), ("r>x@L4:arrow", Ends("x", Mutable)), ("x>y@L5:arrow", Copies("x", ""))],
        ..PROGRAM
    },
    Program {
        id: "m_18_const",
        says: &[("x@L4:dot", Gets("x"))],
        denies: &[("x@L6:dot", Drops("x"))],
        ..PROGRAM
    },
    Program {
        id: "x01_field_compound_assign_main",
        says: &[("c.n@L6:dot", Gets("c.n")), ("c.n@L7:dot", Gets("c.n"))],
        ..PROGRAM
    },
    Program {
        id: "x02_mut_self_field_assign_plain",
        says: &[
            ("self.n@L7:dot", Gets("self.n")),
            ("self@L6:dot", Gets("self")),
            ("c.n@L13:dot", Ends("c", Mutable)),
            ("c@L13:dot", Borrows("c", Mutable)),
            ("c.n@L14:call", Borrows("c.n", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "x03_free_fn_mut_ref_field_compound",
        says: &[("c.n@L6:dot", Gets("c.n")), ("c@L5:dot", Gets("c")), ("c.n@L11:dot", Ends("c", Mutable)), ("c@L11:dot", Borrows("c", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "x04_tuple_field_simple",
        says: &[("t.0>a@L3:arrow", Copies("t.0", "")), ("a@L4:call", Borrows("a", Shared))],
        ..PROGRAM
    },
    Program {
        id: "x05_refcell_deref_assign",
        says: &[
            ("c@L5:call", Borrows("c", Shared)),
            ("RefCell::new>c@L4:arrow", Gets("c")),
            ("c@L6:call", Borrows("c", Shared)),
            ("c@L7:dot", Scope("c")),
        ],
        ..PROGRAM
    },
    Program {
        id: "x06_const_in_expr",
        says: &[("x@L4:dot", Gets("x"))],
        ..PROGRAM
    },
    Program {
        id: "x07_cons_qualified",
        says: &[("list@L7:dot", Gets("list")), ("list>_l@L8:arrow", Moves("list", "_l")), ("_l@L9:dot", Drops("_l"))],
        ..PROGRAM
    },
    Program {
        id: "x08_mut_ref_deref_compound_main",
        says: &[("n>r@L3:arrow", Gets("r")), ("r>n@L4:arrow", Ends("n", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "x09_static_item",
        says: &[("g@L4:dot", Gets("g")), ("g@L5:call", Borrows("g", Shared))],
        ..PROGRAM
    },
    Program {
        id: "x10_existing_question_mark",
        says: &[("parse>n@L2:arrow", Anything), ("n>caller@L3:arrow", Copies("n", ""))],
        denies: &[("n@L4:dot", Drops("n"))],
        ..PROGRAM
    },
    Program {
        id: "x11_existing_shadowing_basic",
        says: &[
            ("String::from>s@L6:arrow", Gets("s")),
            ("String::from>s₂@L7:arrow", Gets("s₂")),
            ("s@L9:dot", Drops("s")),
            ("s₂@L9:dot", Drops("s₂")),
        ],
        ..PROGRAM
    },
    Program {
        id: "x12_cons_qualified_nested",
        says: &[("list@L7:dot", Gets("list")), ("list>_l@L8:arrow", Moves("list", "_l")), ("_l@L9:dot", Drops("_l"))],
        denies: &[("list@L9:dot", Drops("list"))],
        ..PROGRAM
    },
    Program {
        id: "x13_nested_same_fn_call",
        says: &[("add>x@L6:arrow", Anything)],
        ..PROGRAM
    },
    Program {
        id: "x14_nested_string_fn",
        says: &[("s@L1:dot", Gets("s")), ("s>+@L2:arrow", Moves("s", "")), ("s@L8:dot", Drops("s"))],
        denies: &[("s@L3:dot", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "x15_question_in_main_style",
        says: &[("a@L3:dot", Gets("a"))],
        ..PROGRAM
    },
    Program {
        id: "x16_match_arm_block_body",
        denies: &[("opt@L9:dot", Drops("opt"))],
        ..PROGRAM
    },
    Program {
        id: "x17_match_arm_fn_call_body",
        says: &[("s>show@L8:arrow", Moves("s", "show"))],
        denies: &[("s@L8:dot", Drops("s")), ("opt@L11:dot", Drops("opt"))],
        ..PROGRAM
    },
];

fn corpus() -> Corpus { Corpus { name: "BOOK", folder: "book", programs: BOOK.iter().collect() } }

#[test]
fn book_corpus() { corpus().check_figures(); }

/// Every program of the folder is in the table, and the other way round. The
/// Book is what most readers see first: no page of it may have a gap.
#[test]
fn the_book_is_whole() {
    let c = corpus();
    assert_eq!(c.files(), c.ids(), "rustviz-plugin/tests/book and BOOK list different programs");
    let problems = c.table_problems();
    assert!(problems.is_empty(), "BOOK:\n  {}", problems.join("\n  "));
}
