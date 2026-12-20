"""Order codes and invoice numbers built on crockford and damm."""

from idkit import crockford, damm

ORDER_PREFIX = "ORD-"


def order_code(order_id):
    """The printed code for an order: ORD- and the id in Crockford Base32 with its check symbol."""
    if not isinstance(order_id, int) or order_id < 1:
        raise ValueError("order ids start at 1")
    return ORDER_PREFIX + crockford.encode(order_id, checksum=True)


def parse_order_code(code):
    """The order id in a code a person typed back in (any case, spaces around it ignored)."""
    text = code.strip()
    if text[: len(ORDER_PREFIX)].upper() != ORDER_PREFIX:
        raise ValueError(f"not an order code: {code!r}")
    return crockford.decode(text[len(ORDER_PREFIX):], checksum=True)


def invoice_number(sequence):
    """The printed invoice number: the sequence as six digits, then its Damm check digit."""
    if not isinstance(sequence, int) or not 0 < sequence < 1_000_000:
        raise ValueError("invoice sequences run from 1 to 999999")
    body = f"{sequence:06d}"
    return body + damm.check_digit(body)


def is_invoice_number(text):
    """Whether text is a seven-digit invoice number with a valid check digit."""
    return len(text) == 7 and damm.is_valid(text)
