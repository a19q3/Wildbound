"""Compare two full Git trees, treating only verified LFS hydration as equivalent."""

import argparse
import hashlib
import json
import re
import subprocess
from pathlib import Path

PIN = "ce3c52083a26a566dd252e30536ed70b21930aee"
GITLAB = "d193e7ddfbada636fdba36e3c854a58d77318f66"


def git(*args):
    return subprocess.check_output(["git", *args])


def tree(ref):
    entries = {}
    for record in git("ls-tree", "-r", "-z", ref).split(b"\0"):
        if record:
            fields, path = record.split(b"\t", 1)
            entries[path.decode()] = fields.decode().split()
    return entries


def blob(batch, oid):
    batch.stdin.write(oid.encode() + b"\n")
    batch.stdin.flush()
    got, kind, size = batch.stdout.readline().split()
    if got.decode() != oid or kind != b"blob":
        raise ValueError(oid)
    data = batch.stdout.read(int(size))
    if batch.stdout.read(1) != b"\n":
        raise ValueError("Invalid git object")
    return data


def compare(reference=None):
    if git("rev-parse", "--is-shallow-repository").strip() != b"false":
        raise SystemExit("Fetch full history first")
    git("merge-base", "--is-ancestor", PIN, "HEAD")
    if (
        git("show", "-s", "--format=%at %ct %B", PIN).rstrip()
        != git("show", "-s", "--format=%at %ct %B", GITLAB).rstrip()
    ):
        raise SystemExit("Merge metadata differs")
    a, b = tree(GITLAB), tree(PIN)
    bad = list(a.keys() ^ b.keys())
    hashes = {}
    same = 0
    with subprocess.Popen(
        ["git", "cat-file", "--batch"], stdin=subprocess.PIPE, stdout=subprocess.PIPE
    ) as batch:
        for path in sorted(a.keys() & b.keys()):
            if a[path] == b[path]:
                same += 1
                continue
            pointer = blob(batch, a[path][2])
            if path == ".gitattributes":
                # The GitHub mirror checks in hydrated bytes and disables filters.
                expected = (
                    pointer.replace(b"\n\n/CHANGELOG", b"\n/CHANGELOG")
                    + b"* !text !filter !merge !diff\n"
                )
                if expected != blob(batch, b[path][2]):
                    bad.append(path)
                continue
            match = re.fullmatch(
                rb"version https://git-lfs.github.com/spec/v1\noid sha256:([a-f0-9]{64})\nsize (\d+)\n",
                pointer,
            )
            if not match or a[path][:2] != b[path][:2]:
                bad.append(path)
                continue
            data = blob(batch, b[path][2])
            if (
                len(data) != int(match[2])
                or hashlib.sha256(data).hexdigest() != match[1].decode()
                or (reference is not None and (
                    not (reference / path).is_file() or (reference / path).read_bytes() != data
                ))
            ):
                bad.append(path)
                continue
            hashes[path] = match[1].decode()
        batch.stdin.close()
    return dict(
        canonical=GITLAB,
        mirror=PIN,
        identical=same,
        hydrated=len(hashes),
        mismatch=bad,
        lfs=hashes,
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reference", type=Path, help="also check a materialized upstream archive")
    args = parser.parse_args()
    result = compare(args.reference)
    print(json.dumps(result, indent=2))
    if result["mismatch"] or result["hydrated"] != 6382 or result["identical"] != 5467:
        raise SystemExit("Upstream parity failed")
