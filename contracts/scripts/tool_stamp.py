#!/usr/bin/env python3
"""The stellar tool writes its own version into each wasm: `25.2.0#<commit>` from the release downloads,
`25.2.0#` without the commit from Homebrew. Those 40 characters are about the tool, not the contract. This writes
the release's stamp, so that the whole file can be compared. It changes nothing else and no other version."""
import sys

VERSION = b"25.2.0#"
RELEASE = VERSION + b"28484880988199233a7e8e87c97cb12dac323cb3"
KEY = b"\x00\x00\x00\x06cliver\x00\x00"


def text(value):
    """An XDR string: length, bytes, padding to four."""
    return len(value).to_bytes(4, "big") + value + bytes(-len(value) % 4)


def number(data, at):
    """LEB128: (value, position after it)."""
    value = shift = 0
    while True:
        byte = data[at]
        at += 1
        value |= (byte & 127) << shift
        shift += 7
        if byte < 128:
            return value, at


def leb(value):
    out = bytearray()
    while value > 127:
        out.append(value & 127 | 128)
        value >>= 7
    return bytes(out + bytes([value]))


def stamp(wasm):
    out, at = bytearray(wasm[:8]), 8
    while at < len(wasm):
        size, start = number(wasm, at + 1)
        body = wasm[start:start + size]
        if wasm[at] == 0:
            body = body.replace(KEY + text(VERSION), KEY + text(RELEASE))
        out += bytes([wasm[at]]) + leb(len(body)) + body
        at = start + size
    return bytes(out)


if __name__ == "__main__":
    for path in sys.argv[1:]:
        with open(path, "rb") as file:
            wasm = file.read()
        with open(path, "wb") as file:
            file.write(stamp(wasm))
