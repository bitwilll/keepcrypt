#!/usr/bin/env python3
"""KeepCrypt entropy lab: capture raw noise-source samples and assess them with NIST's tool (docs/design.md,
"Characterize each source once"; tasks/todo.md, M8 Stage B). KC_ENTROPY_LAB_DO_NOT_SHIP

Python 3.9 or later, standard library only, one file. A lab tool: it is in no image, APK or app, touches no
ceremony, and its files are measurements, not secrets. Never use captured bytes for a seed.

On the board (stock Raspberry Pi OS on the Pi, as root, the source's raw device, before any hashing):
  python3 -I entropy_lab.py capture --out DIR --board NAME --temperature C
      1,000,000 raw bytes of /dev/hwrng to DIR/sequential.bin, with DIR/sequential.json beside it.
  python3 -I entropy_lab.py restart-row --out DIR --board NAME --temperature C
      1,000 raw bytes, the first this boot gives, as one new file DIR/rows/NNNN.bin. Run it once a boot, as
      early as possible, and power-cycle or reboot between runs, 1,000 times. The boot id is kept beside each
      row, and a second row in the same boot is refused: it would not be a restart.

On any computer, afterwards:
  python3 -I entropy_lab.py restart-join DIR
      DIR/restart.bin, the 1000 x 1000 row dataset, from exactly 1,000 whole rows of 1,000 different boots.
  python3 -I entropy_lab.py assess DIR --nist BIN_DIR
      Runs BIN_DIR/ea_non_iid on sequential.bin, then BIN_DIR/ea_restart on restart.bin with the H it gave, and
      writes DIR/assessment.json: both outputs whole, H, and half of it, the most that may be credited.
      BIN_DIR must be NIST's SP800-90B_EntropyAssessment v1.1.8, built from commit NIST_COMMIT below.

Everything fails closed: a short read, an end of file, a changed file, a missing line or a failed test is an
error, and nothing is written over.

Exit codes: 0 done, 1 refused or failed, 2 usage.
"""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import time

MARKER = "KC_ENTROPY_LAB_DO_NOT_SHIP"
NIST_COMMIT = "68ed165fd7a3eeef26b87a546ba23f338e82a3f3"  # tag v1.1.8, 2024-07-12
HWRNG = "/dev/hwrng"
SEQUENTIAL = 1_000_000
ROWS = 1_000
ROW = 1_000
# Facts of the board that a capture records, where the kernel has them.
FACTS = {
    "boot_id": "/proc/sys/kernel/random/boot_id",
    "model": "/proc/device-tree/model",
    "driver": "/sys/class/misc/hw_random/rng_current",
    "kernel": "/proc/version",
    "temperature_millic": "/sys/class/thermal/thermal_zone0/temp",
}


class Refused(Exception):
    """The one way a command fails: a fixed reason, exit 1."""


def read_exactly(path, count):
    """count raw bytes of path, unbuffered, each read straight from the device; an end of file is refused."""
    out = bytearray()
    with open(path, "rb", buffering=0) as source:
        while len(out) < count:
            got = source.read(min(512, count - len(out)))
            if not got:
                raise Refused("%s ended after %d of %d bytes" % (path, len(out), count))
            out += got
    return bytes(out)


def write_new(path, data):
    """A new file, never an existing one, and on the disk before the next boot."""
    try:
        with open(path, "xb") as out:
            out.write(data)
            out.flush()
            os.fsync(out.fileno())
    except FileExistsError:
        raise Refused("%s already exists" % path) from None


def to_json(value):
    return (json.dumps(value, indent=2, sort_keys=True) + "\n").encode()


def load_json(path):
    with open(path, "rb") as source:
        return json.loads(source.read().decode())


def read_fact(path):
    with open(path, "rb") as source:
        return source.read(512).rstrip(b"\0\n ").decode("ascii", "replace")


def facts(paths):
    """The board's facts; one the kernel does not have is null, except the boot id, which every row needs."""
    out = {}
    for name, path in paths.items():
        if name != "boot_id" and not os.path.exists(path):
            out[name] = None
        else:
            out[name] = read_fact(path)
    return out


def describe(args, data, seconds, paths):
    return {
        "board": args.board,
        "bytes": len(data),
        "facts": facts(paths),
        "seconds": round(seconds, 3),
        "sha256": hashlib.sha256(data).hexdigest(),
        "source": args.device,
        "temperature_c": args.temperature,
        "time_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
    }


def timed_read(path, count):
    start = time.monotonic()
    data = read_exactly(path, count)
    return data, time.monotonic() - start


def capture(args, paths=FACTS):
    os.makedirs(args.out, exist_ok=True)
    for name in ("sequential.bin", "sequential.json"):
        if os.path.exists(os.path.join(args.out, name)):
            raise Refused("%s already exists" % os.path.join(args.out, name))
    data, seconds = timed_read(args.device, SEQUENTIAL)
    about = describe(args, data, seconds, paths)
    write_new(os.path.join(args.out, "sequential.bin"), data)
    write_new(os.path.join(args.out, "sequential.json"), to_json(about))
    print("sequential.bin: %d bytes, sha256 %s, %.0f bytes a second" % (len(data), about["sha256"], len(data) / max(seconds, 1e-9)))


def row_numbers(rows):
    return sorted(int(m.group(1)) for m in (re.fullmatch(r"(\d{4})\.bin", n) for n in os.listdir(rows)) if m)


def restart_row(args, paths=FACTS):
    # The samples first: everything else can wait, the row is the first bytes this boot gives us.
    data, seconds = timed_read(args.device, ROW)
    rows = os.path.join(args.out, "rows")
    os.makedirs(rows, exist_ok=True)
    have = row_numbers(rows)
    if have != list(range(len(have))):
        raise Refused("the rows in %s are not 0000 onward with none missing" % rows)
    if len(have) >= ROWS:
        raise Refused("all %d rows are captured" % ROWS)
    about = describe(args, data, seconds, paths)
    if have and load_json(os.path.join(rows, "%04d.json" % have[-1]))["facts"]["boot_id"] == about["facts"]["boot_id"]:
        raise Refused("this boot already gave a row: restart the board first")
    name = os.path.join(rows, "%04d" % len(have))
    # The description first: a row with no description is refused by restart-join, one with no bytes too.
    write_new(name + ".json", to_json(about))
    write_new(name + ".bin", data)
    print("row %d of %d" % (len(have) + 1, ROWS))


def checked(path):
    """The bytes of path.bin, which path.json describes: its length and SHA-256 must match."""
    about = load_json(path + ".json")
    with open(path + ".bin", "rb") as source:
        data = source.read()
    if len(data) != about["bytes"] or hashlib.sha256(data).hexdigest() != about["sha256"]:
        raise Refused("%s.bin is not the file %s.json describes" % (path, path))
    return data, about


def restart_join(args):
    rows = os.path.join(args.dir, "rows")
    if row_numbers(rows) != list(range(ROWS)):
        raise Refused("%s does not hold exactly rows 0000 to %04d" % (rows, ROWS - 1))
    data, boots, same = [], set(), set()
    for n in range(ROWS):
        row, about = checked(os.path.join(rows, "%04d" % n))
        if len(row) != ROW:
            raise Refused("row %04d is %d bytes, not %d" % (n, len(row), ROW))
        boots.add(about["facts"]["boot_id"])
        same.add((about["board"], about["source"]))
        data.append(row)
    if len(boots) != ROWS:
        raise Refused("only %d different boots in %d rows" % (len(boots), ROWS))
    if len(same) != 1:
        raise Refused("the rows are of more than one board or source")
    joined = b"".join(data)
    board, source = same.pop()
    about = {"board": board, "bytes": len(joined), "sha256": hashlib.sha256(joined).hexdigest(), "source": source}
    write_new(os.path.join(args.dir, "restart.bin"), joined)
    write_new(os.path.join(args.dir, "restart.json"), to_json(about))
    print("restart.bin: %d bytes, sha256 %s" % (len(joined), about["sha256"]))


def one(pattern, text, what):
    found = re.findall(pattern, text, re.M)
    if len(found) != 1:
        raise Refused("%s: expected one line, found %d" % (what, len(found)))
    return float(found[0])


def run_tool(nist, name, argv, cwd):
    # cwd is the data's directory: the tools take a relative path.
    program = os.path.join(os.path.abspath(nist), name)
    try:
        done = subprocess.run([program] + argv, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, check=False)
    except OSError as error:
        raise Refused("%s could not be run: %s" % (program, error.strerror)) from None
    text = done.stdout.decode("ascii", "replace")
    if done.returncode != 0:
        raise Refused("%s exited %d:\n%s" % (name, done.returncode, text))
    return text


def assess(args):
    sequential, about = checked(os.path.join(args.dir, "sequential"))
    if len(sequential) != SEQUENTIAL:
        raise Refused("sequential.bin is %d bytes, not %d" % (len(sequential), SEQUENTIAL))
    restart, about_restart = checked(os.path.join(args.dir, "restart"))
    if len(restart) != ROWS * ROW:
        raise Refused("restart.bin is %d bytes, not %d" % (len(restart), ROWS * ROW))
    if (about["board"], about["source"]) != (about_restart["board"], about_restart["source"]):
        raise Refused("sequential.bin and restart.bin are of different boards or sources")
    non_iid = run_tool(args.nist, "ea_non_iid", ["-i", "-a", "-v", "sequential.bin", "8"], args.dir)
    h_i = one(r"^min\(H_original, 8 X H_bitstring\): (\d+\.\d+)\s*$", non_iid, "ea_non_iid's H")
    if not 0 < h_i <= 8:
        raise Refused("ea_non_iid's H is %r, not above 0 and at most 8" % h_i)
    restarted = run_tool(args.nist, "ea_restart", ["-n", "-v", "restart.bin", "8", "%.6f" % h_i], args.dir)
    if "Validation Test Passed" not in restarted:
        raise Refused("ea_restart did not say that its validation passed:\n" + restarted)
    h = one(r"^min\(H_r, H_c, H_I\): (\d+\.\d+)\s*$", restarted, "ea_restart's H")
    if not 0 < h <= h_i:
        raise Refused("ea_restart's H is %r, not above 0 and at most H_I %r" % (h, h_i))
    result = {
        "board": about["board"],
        "ea_non_iid": non_iid,
        "ea_restart": restarted,
        "h_bits_per_byte": h,
        "half_h_bits_per_byte": h / 2,
        "nist_commit": NIST_COMMIT,
        "restart_sha256": about_restart["sha256"],
        "sequential_sha256": about["sha256"],
        "source": about["source"],
        "temperature_c": about["temperature_c"],
    }
    write_new(os.path.join(args.dir, "assessment.json"), to_json(result))
    print("H %.6f bits a byte; half of it, the most that may be credited: %.6f" % (h, h / 2))


# --- selftest ------------------------------------------------------------------------------------

STUB = """#!/bin/sh
cat <<'END'
%s
END
exit %d
"""
GOOD_NON_IID = "H_original: 7.800000\nH_bitstring: 0.950000\n\nmin(H_original, 8 X H_bitstring): 7.600000"
GOOD_RESTART = "H_r: 7.500000\nH_c: 7.400000\nH_I: 7.600000\n\nValidation Test Passed...\n\nmin(H_r, H_c, H_I): 7.400000"


def selftest():
    passed = failed = 0

    def case(name, ok):
        nonlocal passed, failed
        passed, failed = passed + bool(ok), failed + (not ok)
        print("%s %s" % ("PASS" if ok else "FAIL", name))

    def refused(call, words):
        try:
            call()
        except Refused as error:
            return words in str(error)
        return False

    class Args:
        def __init__(self, **fields):
            self.__dict__.update(fields)

    with tempfile.TemporaryDirectory() as tmp:
        at = lambda *parts: os.path.join(tmp, *parts)  # noqa: E731
        # A counter, not noise: these bytes stand for a device in the tests alone.
        device = at("device")
        write_new(device, bytes(n * n % 251 for n in range(SEQUENTIAL)))
        write_new(at("short"), bytes(SEQUENTIAL - 1))
        write_new(at("boot"), b"boot-0\n")
        paths = {"boot_id": at("boot"), "model": at("none")}
        cap = lambda out, dev=device: capture(Args(out=out, device=dev, board="b", temperature=20.0), paths)  # noqa: E731
        cap(at("cap"))
        data, about = checked(at("cap", "sequential"))
        case("capture writes the device's bytes and describes them", len(data) == SEQUENTIAL and about["facts"] == {"boot_id": "boot-0", "model": None})
        case("capture writes over nothing", refused(lambda: cap(at("cap")), "already exists"))
        case("a source that ends early is refused", refused(lambda: cap(at("cap2"), at("short")), "ended after 999999") and not os.listdir(at("cap2")))

        def boot(n):
            with open(at("boot"), "w") as out:
                out.write("boot-%d\n" % n)

        lab = at("lab")
        row = lambda out=lab, board="b": restart_row(Args(out=out, device=device, board=board, temperature=20.0), paths)  # noqa: E731
        row()
        case("a second row of the same boot is refused", refused(row, "restart the board first"))
        case("a set with rows missing is not joined", refused(lambda: restart_join(Args(dir=lab)), "does not hold exactly"))
        quiet, sys.stdout = sys.stdout, open(os.devnull, "w")
        try:
            for n in range(1, ROWS):
                boot(n)
                row()
        finally:
            sys.stdout.close()
            sys.stdout = quiet
        boot(ROWS)
        case("a row past the last is refused", refused(row, "all 1000 rows"))

        def edit(path, change):
            with open(path, "rb") as source:
                old = source.read()
            with open(path, "wb") as out:
                out.write(change(old))
            return old

        def put(path, old):
            with open(path, "wb") as out:
                out.write(old)

        join = lambda: restart_join(Args(dir=lab))  # noqa: E731
        r7 = at("lab", "rows", "0007.bin")
        old = edit(r7, lambda b: bytes([b[0] ^ 1]) + b[1:])
        case("a changed row is refused", refused(join, "is not the file"))
        put(r7, old)
        j7 = at("lab", "rows", "0007.json")
        old = edit(j7, lambda b: b.replace(b"boot-7", b"boot-8"))
        case("two rows of one boot are refused", refused(join, "only 999 different boots"))
        put(j7, old)
        old = edit(j7, lambda b: b.replace(b'"board": "b"', b'"board": "c"'))
        case("rows of two boards are refused", refused(join, "more than one board"))
        put(j7, old)
        os.rename(at("lab", "rows", "0500.bin"), at("away"))
        boot(ROWS + 1)
        case("a gap in the rows is refused", refused(row, "none missing"))
        os.rename(at("away"), at("lab", "rows", "0500.bin"))
        join()
        case("a whole set joins in row order", checked(at("lab", "restart"))[0] == read_exactly(device, ROW) * ROWS)
        case("restart-join writes over nothing", refused(join, "already exists"))

        boot(0)
        cap(lab)

        def stub(non_iid=(GOOD_NON_IID, 0), restart=(GOOD_RESTART, 0)):
            where = tempfile.mkdtemp(dir=tmp)
            for name, (text, code) in (("ea_non_iid", non_iid), ("ea_restart", restart)):
                write_new(os.path.join(where, name), (STUB % (text, code)).encode())
                os.chmod(os.path.join(where, name), 0o755)
            return where

        def run(where):
            assess(Args(dir=lab, nist=where))

        for name, where, words in (
            ("no tool", at("cap"), "could not be run"),
            ("ea_non_iid failing", stub(non_iid=(GOOD_NON_IID, 1)), "ea_non_iid exited 1"),
            ("ea_non_iid with no H", stub(non_iid=("H_original: 7.8", 0)), "found 0"),
            ("ea_non_iid with two Hs", stub(non_iid=(GOOD_NON_IID + "\n" + GOOD_NON_IID, 0)), "found 2"),
            ("ea_non_iid with H 0", stub(non_iid=(GOOD_NON_IID.replace("7.600000", "0.000000"), 0)), "not above 0"),
            ("ea_restart failing", stub(restart=(GOOD_RESTART, 255)), "ea_restart exited 255"),
            ("ea_restart not passed", stub(restart=(GOOD_RESTART.replace("Passed", "Failed"), 0)), "did not say"),
            ("ea_restart's H above H_I", stub(restart=(GOOD_RESTART.replace("7.400000", "7.700000"), 0)), "at most H_I"),
        ):
            case("assess refuses " + name, refused(lambda: run(where), words) and not os.path.exists(at("lab", "assessment.json")))  # noqa: B023
        run(stub())
        out = load_json(at("lab", "assessment.json"))
        case("assess records H and half of it", out["h_bits_per_byte"] == 7.4 and out["half_h_bits_per_byte"] == 3.7 and out["nist_commit"] == NIST_COMMIT)
        seq = at("lab", "sequential.bin")
        edit(seq, lambda b: bytes([b[0] ^ 1]) + b[1:])
        case("assess refuses a changed capture", refused(lambda: run(stub()), "is not the file"))
    print("entropy_lab.py --selftest: %d passed, %d failed" % (passed, failed))
    return 1 if failed else 0


def main(argv):
    if argv == ["--selftest"]:
        return selftest()
    parser = argparse.ArgumentParser(description="KeepCrypt entropy lab (" + MARKER + ")")
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("capture", "restart-row"):
        sub = commands.add_parser(name)
        sub.add_argument("--out", required=True)
        sub.add_argument("--board", required=True)
        sub.add_argument("--temperature", required=True, type=float, help="the room's, in degrees C")
        sub.add_argument("--device", default=HWRNG)
    commands.add_parser("restart-join").add_argument("dir")
    sub = commands.add_parser("assess")
    sub.add_argument("dir")
    sub.add_argument("--nist", required=True)
    args = parser.parse_args(argv)
    run = {"capture": capture, "restart-row": restart_row, "restart-join": restart_join, "assess": assess}[args.command]
    try:
        run(args)
    except Refused as error:
        print("entropy_lab.py: %s" % error, file=sys.stderr)
        return 1
    except OSError as error:
        print("entropy_lab.py: %s: %s" % (error.filename, error.strerror), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
