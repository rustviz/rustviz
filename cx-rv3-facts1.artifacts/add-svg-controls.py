from svg_edits import change,run
c='book/c8_09_string_add'
t='book/c13_06_iter_map_collect'
f='book/x14_nested_string_fn'
aggregate='operator_result_struct_fields'
dest='operator_result_destination_1351'
chain='rv3_issues/1765_two_phase_multiline_insert'
restore='shapes/v13_s35_concat_reassign_self'
for stem,mark,x,y in [
    (c,'s1>+@L4:arrow:move','s1','s2'),
    (c,'s1>+@L4:arrow:move','Move','Copy'),
    (c,'s1>+@L4:arrow:move','to +.','to add.'),
    (c,'s1@L2-4:line:full_privilege','into +','into sum'),
    (c,'s1@L2-4:line:full_privilege','on L4','on L3'),
    (c,'+>s3@L4:arrow:move','s3 gets','s1 gets'),
    (c,'+>s3@L4:arrow:move','of +.','of -.'),
    (c,'s2@L4:call:pass_by_static_reference','s2’s contents','s1’s contents'),
    (c,'s2@L4:call:pass_by_static_reference','str','i32'),
    (c,'s2@L4:call:pass_by_static_reference','the conversion','the borrow'),
    (c,'s2@L4:dot:static_lend+static_reacquire','borrow of s2','borrow of s1'),
    (c,'s2@L4:dot:static_lend+static_reacquire','the addition','the subtraction'),
    (c,'s1@L4:dot:move','into +.','into -.'),
    (t,'x>+@L3:arrow:copy','Copy','Move'),
    (t,'x>+@L3:arrow:copy','x to','y to'),
    (t,'x@L3:dot:duplicate+hold_end+init_ref_param+ref_go_out_of_scope','direct use of x','direct use of y'),
    (t,'+>caller@L3:arrow:copy','closure','function'),
    (t,'+>caller@L3:arrow:copy','of +.','of add.'),
    (f,'+>caller@L2:arrow:move','function','closure'),
    (f,'s@b3_p0>+@L2:arrow:move','from s','from r'),
    (aggregate,'self@b10_p0.label@L10:dot:move','self.label','other.label'),
    (aggregate,'self@b10_p0.label@L10:dot:move','Move','Copy'),
    (aggregate,'other.label@L10:call:pass_by_static_reference','other.label','self.label'),
    (aggregate,'+>caller@L10:arrow:move','field label','field name'),
    (aggregate,'+>caller@L10:arrow:move','the return value','the argument'),
    ('ctor_not_actor_873','+>o@L21:arrow:move','the String in o','the String in a'),
    (dest,'+>x@b15_p0@L29:arrow:move','replacement','copy'),
    (dest,'x@b15_p0@L29:dot:owner_drop_at_reassign+acquire','replacement String','new vector'),
    (dest,'x@b15_p0@L29:dot:owner_drop_at_reassign+acquire','mut on x','mut on s'),
    (dest,'s@b18_p7@L39:dot:move','s in take','s in move_it'),
    (dest,'s@b18_p7@L39:dot:move','+ with s','+ with t'),
    (restore,'+>s1@L6:arrow:move','s1','s2'),
    (restore,'s1@L6:dot:move+acquire','destructor for s1','destructor for s2'),
    (restore,'s1@L6:dot:move+acquire','from +','from add'),
    (chain,'insert>r@L6:arrow:move','result of +','result of -'),
    (chain,'insert>r@L6:arrow:move','insert','push'),
    (chain,'+>@L5:fn:call','String::from','String::new'),
    (chain,'+>@L5:fn:call','the resulting slice','the String'),
    ('nrfix2_operator_calls','+>joined@L33:arrow:move','String::from','String::new'),
    ('nrfix2_operator_calls','+>r@b6_p1@L27:arrow:move','L29','L27'),
    ('aggregate_reborrow_1657','r@L6:dot:duplicate+static_reacquire','of *r','of r'),
    ('aggregate_reborrow_1657','s@L17:dot:duplicate+static_reacquire','of *s','of *r'),
]:
    change(stem,mark,'addition',x,y)
run()
