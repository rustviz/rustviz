"""Restore the bad capitals in either position, one style and hit at a time."""
from svg_edits import add,change,run,re
issue="sentence case"
mark="(temporary)@b4_p1@L14-15:line:full_privilege_uninit"
stem="extended_temp_block_branch_1383"
def cap(stem,mark,phrase,n,style):
    key=("data-tooltip-text","data-tooltip-brief")[style]
    def edit(tag):
        def rewrite(attr):
            text=attr[0]
            spans=list(re.finditer(re.escape(phrase),text))
            i=spans[n].start()
            return text[:i]+text[i].upper()+text[i+1:]
        return re.sub(r'\b'+key+r'="[^"]*"',rewrite,tag)
    add(stem,mark,issue,edit,style)
for style in (0,1):
    for i in (0,1):
        cap(stem,mark,"this temporary",i,style)
change(stem,"(temporary)@b5_p2@L19-20:line:partial_privilege",issue,"this temporary","This temporary")
cap("break_field_out_1280","r@b18_p6.0@L70:dot:acquire","the value for",0,0)
run()
