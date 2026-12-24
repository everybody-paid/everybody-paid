#!/usr/bin/env python3
"""Recomputes the record hash of a site from its entries. Standard library only.

A second, independent implementation of contracts/site/src/record.rs, for checking the others against it.
Usage: python3 scripts/tip_reference.py docs/vectors/opened.json
"""
import base64
import hashlib
import json
import struct
import sys

U32, U64, I128, BYTES, STRING, SYMBOL, VEC, MAP, ADDRESS, VOID = 3, 5, 10, 13, 14, 15, 16, 17, 18, 1


def u32(n):
    return struct.pack(">I", n)


def opaque(raw):
    return u32(len(raw)) + raw + b"\0" * (-len(raw) % 4)


def symbol(text):
    return u32(SYMBOL) + opaque(text.encode())


def address(text):
    raw = base64.b32decode(text)
    kind = {"G": u32(0) + u32(0), "C": u32(1)}[text[0]]  # account with an ed25519 key, or contract
    return u32(ADDRESS) + kind + raw[1:33]


def vec(items):
    return u32(VEC) + u32(1) + u32(len(items)) + b"".join(items)


def struct_map(fields):
    ordered = sorted(fields.items(), key=lambda kv: kv[0].encode())
    return u32(MAP) + u32(1) + u32(len(ordered)) + b"".join(symbol(k) + v for k, v in ordered)


def value(kind, v):
    return {
        "u32": lambda: u32(U32) + u32(v),
        "u64": lambda: u32(U64) + struct.pack(">Q", int(v)),
        "i128": lambda: u32(I128) + struct.pack(">qQ", int(v) >> 64, int(v) & (2**64 - 1)),
        "hash": lambda: u32(BYTES) + opaque(bytes.fromhex(v)),
        "string": lambda: u32(STRING) + opaque(v.encode()),
        "address": lambda: address(v),
    }[kind]()


def terms_xdr(t):
    return struct_map({
        "title": value("string", t["title"]),
        "client": address(t["client"]),
        "token": address(t["token"]),
        "deed": value("hash", t["deed"]),
        "adjudicators": vec([address(a) for a in t["adjudicators"]]),
        "periods": struct_map({k: value("u64", v) for k, v in t["periods"].items()}),
        "min_own_bps": value("u32", t["min_own_bps"]),
        "vault": address(t["vault"]) if t["vault"] else u32(VOID),
    })


def entry_xdr(x):
    return struct_map({
        "seq": value("u32", x["seq"]),
        "at": value("u64", x["at"]),
        "kind": symbol(x["kind"]),
        "lot": value("u32", x["lot"]),
        "by": address(x["by"]),
        "amounts": vec([value("i128", a) for a in x["amounts"]]),
        "doc": value("hash", x["doc"]),
    })


def tip(site, terms, entries):
    current = hashlib.sha256(address(site) + terms_xdr(terms)).digest()
    for number, entry in enumerate(entries, start=1):
        if entry["seq"] != number:
            raise SystemExit(f"entry {number} is missing")
        current = hashlib.sha256(current + entry_xdr(entry)).digest()
    return current.hex()


if __name__ == "__main__":
    with open(sys.argv[1], encoding="utf-8") as f:
        record = json.load(f)
    found = tip(record["site"], record["terms"], record["entries"])
    print(found)
    if found != record["tip"]:
        raise SystemExit("does not match the tip in the file")
