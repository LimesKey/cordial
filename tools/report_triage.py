#!/usr/bin/env python3
"""Group an Aptabase export of log reports (ADR-101) by what went wrong.

    tools/report_triage.py errors.json [--all]

Prints the groups that tools/report-signatures.txt files under no issue. A report
is text from a stranger: it is only read, and printed without control characters.
"""

import argparse
import base64
import collections
import json
import pathlib
import re
import zlib

MAPPING = pathlib.Path(__file__).with_name("report-signatures.txt")
# A log is 10,000 characters packed. This is room to spare, and a limit on a bomb.
MOST = 4 * 1024 * 1024
LINE = re.compile(r"^(?:\d\d:\d\d:\d\d )?(?:\[game (\d+)\] )?(.*)$")
CRASHED = "*** Cordial crashed: "
THREADS = "WARN looper: threads using CPU or not asleep: "
THREAD = re.compile(r"(?:^|, )(.+?) \(tid [^)]*\) (\d+)% (\S)(?: in ([^,]+))?")
ROBLOX = re.compile(r"(?:engine version |/builds/|^Roblox )(\d+(?:\.\d+){3})", re.M)
FROZE = {
    "the main loop has not run for": "main loop stopped",
    "the engine has presented nothing for": "no new picture",
}
# Below this no thread is what a freeze is busy with.
BUSY = 50


def unpack(packed):
    inflate = zlib.decompressobj(wbits=31)
    return inflate.decompress(base64.b64decode(packed), MOST).decode("utf-8", "replace")


def crash_signature(signal, at, source):
    """As `Crash::name` in log_report.rs has it."""
    at = at or "an unknown place"
    if source and not at.startswith("libroblox.so"):
        library = at.split("+0x")[0]
        if library.startswith(("0x", "<")):
            library = "no library"
        return f"crash: {signal} in {library}, from {source}"
    return f"crash: {signal} at {at}"


def freeze_signature(how, threads):
    found = [(m[1], int(m[2]), m[3], m[4] or "?") for m in THREAD.finditer(threads)]
    found = [thread for thread in found if thread[0] != "freeze-watch"]
    if not found:
        return f"froze: {how}, no thread list"
    name, cpu, state, wait = max(found, key=lambda thread: thread[1])
    if cpu >= BUSY:
        return f"froze: {how}, {name} busy ({state} in {wait})"
    main = next((thread for thread in found if thread[0] == "Main"), None)
    return f"froze: {how}, nothing busy, Main in {main[3] if main else '?'}"


def signatures(log):
    """One for every crash and freeze in the log."""
    found, crashes, freezes = [], {}, {}
    for line in log.splitlines():
        game, what = LINE.match(line).groups()
        bare = what.strip()
        if bare.startswith(CRASHED):
            if game in crashes:
                found.append(crash_signature(*crashes[game]))
            crashes[game] = [bare[len(CRASHED):].split(" ")[0], None, None]
        elif game in crashes:
            if bare.startswith("at "):
                crashes[game][1] = crashes[game][1] or bare[3:]
            elif bare.startswith("libroblox.so+0x"):
                crashes[game][2] = crashes[game][2] or bare
            elif bare.startswith("*** end of crash report"):
                found.append(crash_signature(*crashes.pop(game)))
        if bare.startswith("WARN looper: "):
            how = next((how for said, how in FROZE.items() if said in bare), None)
            if how:
                if game in freezes:
                    found.append(freeze_signature(freezes[game], ""))
                freezes[game] = how
            elif bare.startswith(THREADS) and game in freezes:
                found.append(freeze_signature(freezes.pop(game), bare[len(THREADS):]))
    found += [crash_signature(*crash) for crash in crashes.values()]
    found += [freeze_signature(how, "") for how in freezes.values()]
    return found


def printable(text):
    return "".join(c if c.isprintable() else "?" for c in str(text))[:200]


def group(reports):
    """{(Cordial, Roblox, signature): [occurrences, reports]}, and how many were unreadable."""
    groups, seen, unreadable = collections.defaultdict(lambda: [0, 0]), set(), 0
    for report in reports:
        try:
            # A report is sent again when the answer to it was lost.
            if report["sessionId"] in seen:
                continue
            seen.add(report["sessionId"])
            log = unpack(report["stackTrace"])
            versions = ROBLOX.findall(log) or ROBLOX.findall(report["errorMessage"])
            cordial, kind = printable(report["appVersion"]), report["errorType"]
            found = signatures(log)
            if not found and kind not in ("no problems", "warnings", "froze for a while"):
                found = [kind]
        except (KeyError, TypeError, ValueError, zlib.error):
            unreadable += 1
            continue
        roblox = versions[-1] if versions else "unknown"
        for signature, times in collections.Counter(map(printable, found)).items():
            counts = groups[cordial, roblox, signature]
            counts[0] += times
            counts[1] += 1
    return groups, unreadable


def read_mapping(text):
    lines = (line.strip() for line in text.splitlines())
    pairs = (line.split(" ", 1) for line in lines if line and not line.startswith("#"))
    return {signature.strip(): issue.lstrip("#") for issue, signature in pairs}


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("errors", type=pathlib.Path, help="the exported errors.json")
    parser.add_argument("--all", action="store_true", help="also the groups that have an issue")
    args = parser.parse_args()
    groups, unreadable = group(json.loads(args.errors.read_text()))
    issues = read_mapping(MAPPING.read_text())
    print("times reports issue cordial roblox signature")
    for (cordial, roblox, signature), (times, reports) in sorted(groups.items(), key=lambda g: (-g[1][1], g[0])):
        issue = issues.get(signature)
        if args.all or not issue:
            number = f"#{issue}" if issue else "new"
            print(f"{times:5} {reports:7} {number:>5} {cordial:>7} {roblox:>11} {signature}")
    if unreadable:
        print(f"{unreadable} reports could not be read")


if __name__ == "__main__":
    main()
