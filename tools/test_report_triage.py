import base64
import gzip
import unittest

import report_triage

LOG = """12:00:00 [game 1]  INFO startup: engine version 1.2.3.4 (read from the binary)
12:00:01 [game 1] *** Cordial crashed: SIGSEGV (signal 11, code 1), address 0x8 ***
12:00:01 [game 1]     at libroblox.so+0x10
12:00:01 [game 1] *** end of crash report ***
12:00:02 [game 2] *** Cordial crashed: SIGABRT (signal 6, code -6), sent by process 7 ***
12:00:02 [game 2]     at libc.so.6+0x20
12:00:02 [game 2]       libroblox.so+0x30
12:00:03 [game 3]  WARN looper: the engine has presented nothing for 5s after 9 frames
12:00:03 [game 3]  WARN looper: threads using CPU or not asleep: Main (tid 1) 3% S in poll, RBX Worker A (tid 2) 99% R
12:00:09 [game 3]  WARN looper: the main loop has not run for 5s
12:00:09 [game 3]  WARN looper: threads using CPU or not asleep: Main (tid 1) 3% S in futex_do_wait, freeze-watch (tid 3) 60% R"""


def report(session, log=LOG, kind="crash: x"):
    packed = base64.b64encode(gzip.compress(log.encode())).decode()
    return {"sessionId": session, "appVersion": "0.0.1", "errorType": kind, "errorMessage": "", "stackTrace": packed}


class Triage(unittest.TestCase):
    def test_every_crash_and_freeze_is_counted_once_a_session(self):
        groups, unreadable = report_triage.group([report("a"), report("a"), report("b"), {"sessionId": "c"}])
        self.assertEqual(unreadable, 1)
        self.assertEqual(
            {signature: counts for (_, roblox, signature), counts in groups.items() if roblox == "1.2.3.4"},
            {
                "crash: SIGSEGV at libroblox.so+0x10": [2, 2],
                "crash: SIGABRT in libc.so.6, from libroblox.so+0x30": [2, 2],
                "froze: no new picture, RBX Worker A busy (R in ?)": [2, 2],
                "froze: main loop stopped, nothing busy, Main in futex_do_wait": [2, 2],
            },
        )

    def test_a_failure_without_a_block_goes_by_its_kind(self):
        groups, _ = report_triage.group([report("a", "x", "panic at a.rs:1"), report("b", "x", "warnings")])
        self.assertEqual([key[2] for key in groups], ["panic at a.rs:1"])

    def test_the_mapping_is_a_number_and_a_signature(self):
        mapping = report_triage.read_mapping("# a note\n\n#12 crash: SIGSEGV at libroblox.so+0x10\n13 froze: x, y\n")
        self.assertEqual(mapping.get("froze: x, y"), "13")


if __name__ == "__main__":
    unittest.main()
