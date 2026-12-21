"""Only the final reborrow and its own cut. Leave the inner C8 keys alone."""
from rv3_link_forwarded_call import forwarded


def run(b):
    forwarded(b, {"Borrow", "LoanEnd"})
