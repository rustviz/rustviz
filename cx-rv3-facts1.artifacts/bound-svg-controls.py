"""One style, one actual target. Read each edit back through the viewer."""
from svg_edits import change,run
s='rv3_issues/1662_cond_tuple_element_lenders'
t='r@L6:dot:mutable_borrow+acquire'
for x,y in [('r gets','a gets'),('immutable','mutable'),('mut a.','mut b.'),
            ('mut a.','a.'),('original borrow continues','original borrow ends')]:
    change(s,t,'bound reborrow',x,y)
change('arm_binding_value_1327','r3@L25:dot:acquire+mutable_borrow',
       'bound reborrow','In the None arm','In the Some arm')
change('arm_binding_value_1327','r4@L34:dot:acquire+copy+static_borrow',
       'bound reborrow','When matching Some then None','In the None arm')
change('repoint_ref_cond_call_loan_1557','r@L10:dot:static_borrow+acquire',
       'bound reborrow','amp;b.','amp;a.')
change('known_bugs/1823_shared_ref_of_mut_siblings','r8.x@L91:dot:acquire',
       'bound reborrow','mut a8.','mut a9.')
change('known_bugs/1823_shared_ref_of_mut_siblings','r17@L151:dot:mutable_borrow+acquire+mutable_die+static_borrow',
       'bound reborrow','This reborrow ends here.','Tracking of the reborrow ends.')
for x,y in [('BUF gets','OTHER gets'),('mut *x.','mut x.')]:
    change('rv3_facts_review_1854','x@b35_p1>caller@L141:arrow:mutable_borrow',
           'bound reborrow',x,y)
run()
