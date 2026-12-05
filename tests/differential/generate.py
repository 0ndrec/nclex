"""Write the reference tokens, line facts and decodings that tests/differential.rs
compares nclex with.

Run with the nctab version pinned in .github/workflows/ci.yml:

    uv run --no-project --with nctab==0.2.1 python tests/differential/generate.py

The output is deterministic, so CI regenerates it and checks that the committed
file is unchanged.
"""

import json
import random
import sys
from pathlib import Path

from nctab.core.model import Word
from nctab.core.parse import dialect as reference_dialect
from nctab.core.parse import split_lines, tokenize
from nctab.profiles.loader import load_profile

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "tests" / "differential" / "reference.jsonl"
SEED = 6983
PROGRAMS_PER_DIALECT = 300

# Pieces that exercise every lexical rule. Inputs stay inside the documented
# deviations: ASCII only, every `#` followed by a variable (Q3), and numbers of at
# most 18 digits (L-5.2).
PIECES = (
    list("GXYZNMFIJKDORSTPgxyzACUW")
    + ["IF", "WHILE", "GOTO", "GO TO", "DO", "END", "THEN", "ELSE", "EQ", "GT"]
    + list("0123456789") * 3
    + list(".+-[]();/%= \t@")
    + ["#1", "#100", "#[", "(", ")", ";", "  ", "/1", "/3"]
)
ENDINGS = ["\n", "\r\n", "\r"]


def random_program(rng: random.Random) -> str:
    lines = []
    for _ in range(rng.randint(1, 6)):
        content = "".join(rng.choice(PIECES) for _ in range(rng.randint(0, 14)))
        lines.append((content, rng.choice(ENDINGS)))
    if rng.random() < 0.3:  # no final terminator
        lines[-1] = (lines[-1][0], "")
    return "".join(content + ending for content, ending in lines)


def token_record(token) -> list:
    if isinstance(token, Word):
        value = token.value if isinstance(token.value, str) else format(token.value, "f")
        return ["word", token.text, token.addr, value]
    return [token.kind, token.text, None, None]


def record(dialect: str, text: str) -> dict:
    profile = load_profile(dialect)
    describe = reference_dialect(profile).describe
    lines = []
    for content, eol in split_lines(text):
        tokens, issues = tokenize(content, profile)
        kind, block, skipped = describe(tokens)
        facts = [kind.value, None if block is None else str(block), skipped]
        tokens_out = [token_record(t) for t in tokens]
        lines.append([content, eol, tokens_out, [i.code for i in issues], facts])
    return {"dialect": dialect, "text": text, "lines": lines}


DECODING_OUTPUT = ROOT / "tests" / "differential" / "decoding.jsonl"
ENCODING_NAMES = {"utf-8": "utf8", "cp1251": "cp1251", "latin-1": "latin1"}

# Byte strings at the edges of decoding: the byte order mark, invalid UTF-8 of
# every shape, Windows-1251 text and its one undefined byte.
DECODING_CASES = [
    b"",
    b"G0 X1\r\n",
    "N10 (é中)\n".encode(),
    b"\xef\xbb\xbf",
    b"\xef\xbb\xbfG0\n",
    b"\xef\xbb\xbf\xef\xbb\xbfG0",
    b"\xef\xbb",
    b"(\xcf\xd0\xc8\xc2\xc5\xd2)\r\n",
    b"(\x98)",
    b"(\x98\xcf)",
    b"\xff\xfe",
]
INVALID_UTF8 = [
    b"\x80", b"\xbf", b"\xc0\x80", b"\xc1\xbf", b"\xc2", b"\xe2\x82", b"\xe0\x80\x80",
    b"\xed\xa0\x80", b"\xf0\x80\x80\x80", b"\xf4\x90\x80\x80", b"\xf5", b"\xff",
    b"\xf0\x9f\x98", b"\xe2\x28\xa1",
]


def decoding_records(rng: random.Random) -> list:
    from nctab.core.io import decode_bytes

    cases = list(DECODING_CASES)
    for bad in INVALID_UTF8:
        cases += [b"\xef\xbb\xbf(" + bad + b")", b"X" + bad, bad + b"\xc3\xa9"]
    pieces = [b"G0", b" ", b"\r\n", b"\xc3\xa9", b"\xcf", b"\x98", b"\xef\xbb\xbf"] + INVALID_UTF8
    for _ in range(200):
        cases.append(b"".join(rng.choice(pieces) for _ in range(rng.randint(0, 8))))
    records = []
    for data in cases:
        text, encoding, bom = decode_bytes(data)
        records.append({"bytes": data.hex(), "text": text, "encoding": ENCODING_NAMES[encoding], "bom": bom})
    return records


def jsonl(records: list) -> bytes:
    return "".join(
        json.dumps(r, ensure_ascii=True, separators=(",", ":")) + "\n" for r in records
    ).encode("ascii")


def main() -> None:
    DECODING_OUTPUT.write_bytes(jsonl(decoding_records(random.Random(SEED))))
    records = []
    for path in sorted((ROOT / "corpus").glob("*.nc")):
        records.append(record("fanuc-mill", path.read_bytes().decode("utf-8")))
    rng = random.Random(SEED)
    for dialect in ("fanuc-mill", "siemens-iso", "fanuc-turn"):
        for _ in range(PROGRAMS_PER_DIALECT):
            records.append(record(dialect, random_program(rng)))
    data = jsonl(records)
    if "--stdout" in sys.argv:
        sys.stdout.buffer.write(data)
    else:
        OUTPUT.write_bytes(data)


if __name__ == "__main__":
    main()
