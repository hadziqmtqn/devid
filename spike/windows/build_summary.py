"""W1 question 14: what fails to compile for x86_64-pc-windows-msvc today.

    python spike/windows/build_summary.py <cargo check output>

Reads `cargo check --workspace --all-targets --keep-going --message-format=short` and counts the
errors by file and by code, and the build scripts that failed. A crate whose dependency failed is
not checked at all, so it also counts, file by file, the Unix-only names in the sources: `libc::`
and `std::os::unix`. Writes the table to the job summary and to C:\\w1\\out\\build.md.
"""

import collections
import os
import pathlib
import re
import sys

text = pathlib.Path(sys.argv[1]).read_text(encoding="utf-8", errors="replace")
errors = re.findall(r"^(crates[\\/][^:\n]+):\d+:\d+: error(?:\[(E\d+)\])?: (.*)$", text, re.M)
by_file = collections.Counter(f.replace("\\", "/") for f, _, _ in errors)
by_code = collections.Counter(code or "no code" for _, code, _ in errors)
scripts = sorted(set(re.findall(r"failed to run custom build command for `([^`]+)`", text)))
blocked = sorted(set(re.findall(r"error: could not compile `([^`]+)`", text)))

unix = {}
for path in sorted(pathlib.Path("crates").rglob("*.rs")):
    source = path.read_text(encoding="utf-8", errors="replace")
    count = len(re.findall(r"\blibc::|std::os::unix", source))
    if count:
        unix[path.as_posix()] = count

lines = ["## W1 build (question 14)", ""]
lines.append(f"{len(errors)} errors in {len(by_file)} files; crates that did not compile: {', '.join(blocked) or 'none'}.")
if scripts:
    lines.append(f"Build scripts that failed: {', '.join(scripts)}.")
lines += ["", "| File | Errors |", "|---|---|"]
lines += [f"| `{f}` | {n} |" for f, n in by_file.most_common()]
lines += ["", "| Error code | Count |", "|---|---|"]
lines += [f"| {c} | {n} |" for c, n in by_code.most_common()]
examples = {}
for f, code, message in errors:
    examples.setdefault(code or "no code", message[:140])
lines += ["", "| Error code | First message |", "|---|---|"]
lines += [f"| {c} | {m.replace('|', '/')} |" for c, m in examples.items()]
lines += ["", "| File | `libc::` and `std::os::unix` uses |", "|---|---|"]
lines += [f"| `{f}` | {n} |" for f, n in unix.items()]
for crate in scripts:
    at = text.find(f"failed to run custom build command for `{crate}`")
    context = [l for l in text[at:].splitlines()[1:40] if l.strip()][:25]
    lines += ["", f"Build script of `{crate}`:", "", "```", *context, "```"]
out = "\n".join(lines) + "\n"
print(out)
target = pathlib.Path(os.environ.get("W1_ROOT", r"C:\w1")) / "out"
target.mkdir(parents=True, exist_ok=True)
(target / "build.md").write_text(out, encoding="utf-8")
pathlib.Path("build-summary.md").write_text(out, encoding="utf-8")
summary = os.environ.get("GITHUB_STEP_SUMMARY")
if summary:
    with open(summary, "a", encoding="utf-8") as f:
        f.write(out + "\n")
