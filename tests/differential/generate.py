"""Write the reference tokens, line facts, decodings, query results, modal
states, path lengths and lint diagnostics that tests/differential.rs compares
nclex with.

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


QUERIES_OUTPUT = ROOT / "tests" / "differential" / "queries.jsonl"
QUERY_PROGRAMS_PER_DIALECT = 150
# Literals for text queries: ASCII only (deviation S-2.2).
LITERALS = ["X1", "x", "G0", "(", ")", " ", "  ", "#1", "1 (", "0.", "N", "IF", "go", ";", "/"]
CODES = ["G0", "G00", "G1", "G01", "G1.0", "G2", "G3", "G17", "G54.1", "M3", "M08", "M30", "g0", "m6"]


def decimal_text(rng: random.Random) -> str:
    return rng.choice(["0", "1", "1.0", "2", "3", "10", "-1", "0.5", "100", "123.4"])


def text_query(rng: random.Random, text: str) -> dict:
    # A third of the literals come from the program, so that most queries find
    # something.
    lines = [line for line in text.splitlines() if line.strip() and line.isascii()]
    roll = rng.random()
    if lines and roll < 0.35:
        line = rng.choice(lines)
        start = rng.randrange(len(line))
        literal = line[start : start + rng.randint(1, 4)]
    elif roll < 0.7:
        literal = rng.choice(LITERALS)
    else:
        literal = "".join(rng.choice(PIECES) for _ in range(rng.randint(1, 3)))
    return {
        "kind": "text",
        "literal": literal,
        "case_sensitive": rng.random() < 0.3,
        "in_comments": rng.random() < 0.3,
    }


def word_query(rng: random.Random) -> dict:
    query = {"kind": "word", "address": rng.choice("GXYZNMFTgxf"), "values": []}
    if rng.random() < 0.4:
        query["values"] = [decimal_text(rng) for _ in range(rng.randint(1, 2))]
    if rng.random() < 0.3:
        query["min"] = decimal_text(rng)
    if rng.random() < 0.3:
        query["max"] = decimal_text(rng)
    return query


def reference_query(query: dict):
    from decimal import Decimal

    from nctab.ops.find import Query

    if query["kind"] == "text":
        return Query(
            text=query["literal"],
            ignore_case=not query["case_sensitive"],
            in_comments=query["in_comments"],
        )
    if query["kind"] == "code":
        return Query(code=query["code"])
    optional = {k: Decimal(query[k]) for k in ("min", "max") if k in query}
    return Query(
        addr=query["address"],
        values=tuple(Decimal(v) for v in query["values"]),
        min_value=optional.get("min"),
        max_value=optional.get("max"),
    )


def query_record(dialect: str, text: str, rng: random.Random) -> dict:
    from types import SimpleNamespace

    from nctab.core.parse import parse_text
    from nctab.ops.find import find
    from nctab.tui.editor import NcEditor

    profile = load_profile(dialect)
    program = parse_text(text, profile)
    queries = [text_query(rng, text), text_query(rng, text), word_query(rng), word_query(rng)]
    queries.append({"kind": "code", "code": rng.choice(CODES)})
    for query in queries:
        query["matches"] = [
            [m.line, m.col, m.length, m.text, m.block_number]
            for m in find(program, profile, reference_query(query))
        ]
    # The editor's navigation, on a stand-in for the editor widget.
    landed = []
    editor = SimpleNamespace(
        program=program,
        profile=profile,
        goto_line=lambda line, *_, **__: landed.append(line),
    )
    tools = [[stop.line, stop.tool] for stop in NcEditor._tool_stops(editor)]
    modes = NcEditor._mode_stops(editor)
    numbers = sorted({line.block_number for line in program.lines if line.block_number is not None})
    blocks = []
    for number in numbers[:4] + [rng.randint(0, 99)]:
        landed.clear()
        found = NcEditor.goto_block(editor, number)
        blocks.append([number, landed[0] if found else None])
    return {
        "dialect": dialect,
        "text": text,
        "tool_address": profile.tool_word,
        "queries": queries,
        "tools": tools,
        "modes": modes,
        "blocks": blocks,
    }


def query_records() -> list:
    rng = random.Random(SEED)
    records = []
    for path in sorted((ROOT / "corpus").glob("*.nc")):
        records.append(query_record("fanuc-mill", path.read_bytes().decode("utf-8"), rng))
    for dialect in ("fanuc-mill", "siemens-iso", "fanuc-turn"):
        for _ in range(QUERY_PROGRAMS_PER_DIALECT):
            records.append(query_record(dialect, random_program(rng), rng))
    return records


STATES_OUTPUT = ROOT / "tests" / "differential" / "states.jsonl"
STATES_PROGRAMS_PER_DIALECT = 150

# Words that exercise every rule of the state specification. Numbers stay at
# most 18 digits and incremental sums small (M-5.1).
STATE_WORDS = (
    [f"G{c}" for c in (0, 1, 2, 3, 17, 18, 19, 20, 21, 28, 30, 40, 41, 42, 53)]
    + [f"G{c}" for c in (73, 80, 81, 83, 90, 91, 94, 95)]
    + ["G00", "G01.0", "G1.5", "G54", "G54.1", "G#1", "g2"]
    + [f"M{c}" for c in (2, 3, 4, 5, 6, 7, 8, 9, 19, 30)]
    + ["M3.0", "M#2"]
    + ["T1", "T12", "T0101", "T1.5", "T#3", "T-2", "D5", "D[#1]", "H3", "H3.0"]
    + ["F100", "F.5", "F#4", "S1200", "S[#5+1]", "N10", "N20"]
    + ["X1", "X-2.5", "X0.001", "X#6", "X[#7*2]", "Y3", "Y-0.25", "Z5.", "Z-1"]
    + ["A90", "B-45.5", "C0", "U1.5", "W-2", "x4", "y-1"]
    + ["I1", "J-1", "K0.5", "R2", "P1", "Q2"]
)
STATE_LINES = ["", "(comment)", "%", "O1000", ";note", "#1=2"]


def state_program(rng: random.Random) -> str:
    lines = []
    for _ in range(rng.randint(1, 14)):
        if rng.random() < 0.12:
            lines.append(rng.choice(STATE_LINES))
            continue
        words = [rng.choice(STATE_WORDS) for _ in range(rng.randint(1, 5))]
        if rng.random() < 0.1:
            words.append("(c)")
        lines.append(" ".join(words))
    return "\n".join(lines) + rng.choice(["", "\n"])


def number_text(value) -> "str | None":
    return None if value is None else format(value, "f")


def state_record(dialect: str, text: str) -> dict:
    from nctab.core.parse import parse_text
    from nctab.core.state import iter_states

    profile = load_profile(dialect)
    program = parse_text(text, profile)
    states = []
    for line_state in iter_states(program, profile):
        s = line_state.state
        positions = {
            axis: [number_text(s.start.get(axis)), number_text(s.position.get(axis))]
            for axis in profile.axes
            if s.start.get(axis) is not None or s.position.get(axis) is not None
        }
        states.append(
            [
                s.motion,
                s.plane,
                s.absolute,
                s.comp,
                s.units,
                s.feed_mode,
                s.tool,
                s.d,
                s.h,
                number_text(s.feed),
                number_text(s.speed),
                s.spindle,
                s.coolant,
                line_state.is_motion,
                positions,
            ]
        )
    return {"dialect": dialect, "text": text, "states": states}


def state_records() -> list:
    rng = random.Random(SEED)
    records = []
    for path in sorted((ROOT / "corpus").glob("*.nc")):
        records.append(state_record("fanuc-mill", path.read_bytes().decode("utf-8")))
    for dialect in ("fanuc-mill", "haas-mill", "siemens-iso", "fanuc-turn", "generic-iso"):
        for _ in range(STATES_PROGRAMS_PER_DIALECT):
            records.append(state_record(dialect, state_program(rng)))
    return records


PATHS_OUTPUT = ROOT / "tests" / "differential" / "paths.jsonl"
PATHS_PROGRAMS_PER_DIALECT = 200
PATH_KINDS = {0: "rapid", 1: "linear", 2: "arc", 3: "arc"}


def coordinate(rng: random.Random) -> str:
    """A coordinate with 0 to 4 decimals; ties for rounding come up often."""
    places = rng.choice([0, 1, 2, 3, 4, 4])
    whole = rng.randint(-60, 60)
    if places == 0:
        return str(whole)
    fraction = rng.randint(0, 10**places - 1)
    sign = "-" if whole < 0 or (whole == 0 and rng.random() < 0.3) else ""
    return f"{sign}{abs(whole)}.{fraction:0{places}d}"


def path_line(rng: random.Random) -> str:
    words = []
    roll = rng.random()
    if roll < 0.08:
        words.append(rng.choice(["G17", "G18", "G19"]))
    elif roll < 0.14:
        words.append(rng.choice(["G90", "G91"]))
    elif roll < 0.17:
        words.append(rng.choice(["G28", "G81", "G80", "G83"]))
    if rng.random() < 0.7:
        words.append(rng.choice(["G0", "G1", "G2", "G3", "G2", "G3", "G02", "G03"]))
    for axis in "XYZ":
        if rng.random() < 0.55:
            words.append(axis + (coordinate(rng) if rng.random() < 0.95 else "#1"))
    roll = rng.random()
    if roll < 0.3:
        radius = coordinate(rng)
        words.append("R" + (radius if rng.random() < 0.95 else "#2"))
    elif roll < 0.85:
        for centre in "IJK":
            if rng.random() < 0.6:
                words.append(centre + (coordinate(rng) if rng.random() < 0.97 else "[#3]"))
    if rng.random() < 0.05:
        words.append("F200")
    rng.shuffle(words)
    return " ".join(words)


def path_program(rng: random.Random) -> str:
    lines = ["G0 X0 Y0 Z0"] if rng.random() < 0.8 else []
    for _ in range(rng.randint(1, 12)):
        lines.append(path_line(rng) if rng.random() < 0.93 else rng.choice(["", "(c)", "%"]))
    return "\n".join(lines) + "\n"


def path_record(dialect: str, text: str, digits: int) -> dict:
    from nctab.core.parse import parse_text
    from nctab.core.state import iter_states
    from nctab.ops.path import PathMeter

    profile = load_profile(dialect)
    program = parse_text(text, profile)
    meter = PathMeter(profile, digits=digits)
    out = meter.out
    lines = []
    for index, line_state in enumerate(iter_states(program, profile)):
        if not (line_state.is_motion and line_state.state.motion is not None):
            continue
        before = (out.rapid, out.feed, out.arc, out.skipped)
        meter.add(line_state)
        if out.skipped != before[3]:
            lines.append([index, None, None])
            continue
        kind = PATH_KINDS[line_state.state.motion]
        bucket = {"rapid": 0, "linear": 1, "arc": 2}[kind]
        length = (out.rapid, out.feed, out.arc)[bucket] - before[bucket]
        lines.append([index, kind, number_text(length)])
    totals = [number_text(out.rapid), number_text(out.feed), number_text(out.arc)]
    return {
        "dialect": dialect,
        "text": text,
        "digits": digits,
        "lines": lines,
        "totals": totals + [out.segments, out.skipped],
    }


def path_records() -> list:
    rng = random.Random(SEED)
    records = []
    for path in sorted((ROOT / "corpus").glob("*.nc")):
        records.append(path_record("fanuc-mill", path.read_bytes().decode("utf-8"), 3))
    for dialect in ("fanuc-mill", "haas-mill", "siemens-iso", "fanuc-turn", "generic-iso"):
        for _ in range(PATHS_PROGRAMS_PER_DIALECT):
            digits = rng.choice([0, 1, 2, 3, 3, 3, 4, 6])
            records.append(path_record(dialect, path_program(rng), digits))
    return records


LINTS_OUTPUT = ROOT / "tests" / "differential" / "lints.jsonl"
LINT_PROGRAMS_PER_DIALECT = 120

# Lines that the whole-program and modal rules of lint look at.
LINT_LINES = ["%", "M30", "M02", "/M30", "T1", "T2 M6", "M06", "S1000", "M3 S800", "M5", "F150"]


def lint_program(rng: random.Random) -> str:
    """Modal words, arcs and lexical pieces, with or without delimiters and an
    end. Inputs stay inside the documented deviations of lint (section 6 of
    its specification): numbers of at most 18 digits, no `R` with an
    expression, ASCII only."""
    lines = []
    for _ in range(rng.randint(1, 14)):
        roll = rng.random()
        if roll < 0.3:
            words = [rng.choice(STATE_WORDS) for _ in range(rng.randint(1, 5))]
            lines.append(" ".join(words))
        elif roll < 0.6:
            lines.append(path_line(rng).replace("R#2", "R2"))
        elif roll < 0.8:
            lines.append(rng.choice(LINT_LINES))
        else:
            lines.append("".join(rng.choice(PIECES) for _ in range(rng.randint(0, 10))))
    if rng.random() < 0.5:
        lines = ["%"] + lines + ["M30", "%"]
    ending = rng.choice(["\n", "\r\n"])
    return ending.join(lines) + rng.choice(["", ending])


def lint_record(dialect: str, text: str) -> dict:
    from nctab.check.model import CheckReport
    from nctab.check.rules import check_program
    from nctab.core.parse import parse_text

    profile = load_profile(dialect)
    found = check_program(parse_text(text, profile), profile)
    # N-2.3: line, rank of severity, code; a stable sort keeps the rule order.
    report = CheckReport.build(found, profile=dialect, lines=0)
    return {
        "dialect": dialect,
        "text": text,
        "diagnostics": [d.model_dump(mode="json") for d in report.diagnostics],
    }


def lint_records() -> list:
    rng = random.Random(SEED)
    records = []
    for path in sorted((ROOT / "corpus").glob("*.nc")):
        records.append(lint_record("fanuc-mill", path.read_bytes().decode("utf-8")))
    for dialect in ("fanuc-mill", "haas-mill", "siemens-iso", "fanuc-turn", "generic-iso"):
        for _ in range(LINT_PROGRAMS_PER_DIALECT):
            records.append(lint_record(dialect, lint_program(rng)))
    return records


def jsonl(records: list) -> bytes:
    return "".join(
        json.dumps(r, ensure_ascii=True, separators=(",", ":")) + "\n" for r in records
    ).encode("ascii")


def main() -> None:
    DECODING_OUTPUT.write_bytes(jsonl(decoding_records(random.Random(SEED))))
    QUERIES_OUTPUT.write_bytes(jsonl(query_records()))
    STATES_OUTPUT.write_bytes(jsonl(state_records()))
    PATHS_OUTPUT.write_bytes(jsonl(path_records()))
    LINTS_OUTPUT.write_bytes(jsonl(lint_records()))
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
