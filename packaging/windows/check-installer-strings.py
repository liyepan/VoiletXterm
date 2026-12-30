#!/usr/bin/env python3
"""Decompress a solid-LZMA Unicode NSIS installer and verify its Chinese strings."""
import lzma
import sys

def extract(path):
    with open(path, "rb") as f:
        data = f.read()
    signature = bytes.fromhex("efbeadde") + b"NullsoftInst"
    i = data.find(signature)
    if i < 0:
        raise SystemExit("NSIS signature not found")
    s = i + len(signature) + 8  # skip header length and archive length
    p = data[s]
    lc = p % 9
    rem = p // 9
    lp = rem % 5
    pb = rem // 5
    dic = int.from_bytes(data[s + 1:s + 5], "little")
    dec = lzma.LZMADecompressor(
        format=lzma.FORMAT_RAW,
        filters=[{"id": lzma.FILTER_LZMA1, "lc": lc, "lp": lp, "pb": pb, "dict_size": dic}],
    )
    return dec.decompress(data[s + 5:])

def main():
    sys.stdout.reconfigure(encoding="utf-8")
    out = extract(sys.argv[1])
    expected = "启动 VoiletXterm"
    encoded = expected.encode("utf-16le") + bytes([0, 0])
    pos = out.find(encoded)
    print("decompressed bytes:", len(out))
    if pos < 0:
        raise SystemExit("FAIL: compiled installer does not contain UTF-16 string: " + expected)
    print("OK: compiled installer contains UTF-16 string:", expected, "at offset", pos)
    bad = "启动".encode("utf-8").decode("cp1252", errors="ignore")
    if bad and out.find(bad.encode("utf-16le")) >= 0:
        raise SystemExit("FAIL: mojibake string found: " + bad)

if __name__ == "__main__":
    main()
