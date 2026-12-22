#!/usr/bin/env python3
"""The write bench of LLXPlugin_SwsBridge (phase 2, 01-12-2026). Run it on the
device as `user`, while who manages the PLC makes downloads in LogicLab.

It writes the DINT variable `W` (default main.benchW) every 20 ms with a value
that grows, and reads the DINT «witnesses» (default main.benchA, main.benchB,
main.benchC: the program declares them and never writes them, so they must
stay 0). At every new generation it reads PLC.sym.xml again, as SWS does.

It fails when a witness is not 0: a write landed in the wrong place.
Ctrl+C ends it with the summary.

Usage: llx_bench.py [W] [witness ...]
"""
import array, os, socket, struct, sys, time
import xml.etree.ElementTree as ET

SOCK = b"\0sws-llx-0"
STATE = {0: "unknown", 1: "running", 2: "stopped", 3: "stopping"}
ERR = {0: "ok", 1: "EPERM", 13: "EACCES", 116: "ESTALE", 2: "ENOENT", 22: "EINVAL", 14: "EFAULT"}


class Plugin:
    def __init__(self):
        self.s = socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET)
        self.s.connect(SOCK)
        self.seq = 0
        self.gen = 0
        self.state = 0

    def ask(self, t, body=b""):
        self.seq += 1
        self.s.send(struct.pack("<HHI", t, 0, self.seq) + body)
        while True:
            m, anc, _, _ = self.s.recvmsg(65536, socket.CMSG_LEN(4))
            ty, _, q = struct.unpack_from("<HHI", m)
            if ty == 7:  # EVENT
                self.gen, self.state = struct.unpack_from("<IB", m, 8)
                continue
            if q == self.seq:
                return m, anc

    def hello(self):
        m, _ = self.ask(1, struct.pack("<I", 1))
        _, self.gen, self.state, _ = struct.unpack_from("<IIB3xI", m, 8)

    def symbols(self):
        m, anc = self.ask(3)
        fds = array.array("i")
        for lvl, typ, data in anc:
            if lvl == socket.SOL_SOCKET and typ == socket.SCM_RIGHTS:
                fds.frombytes(data[:4])
        with os.fdopen(fds[0], "rb") as f:
            return ET.fromstring(f.read())

    def read(self, ranges):
        body = struct.pack("<I", len(ranges)) + b"".join(struct.pack("<QI", a, n) for a, n in ranges)
        m, _ = self.ask(5, body)
        status, self.gen, self.state, bad = struct.unpack_from("<iIB3xI", m, 8)
        return status, m[24:]

    def write(self, gen, addr, data):
        body = struct.pack("<II", gen, 1) + struct.pack("<QI", addr, len(data)) + data
        m, _ = self.ask(8, body)
        status, self.gen, self.state, bad = struct.unpack_from("<iIB3xI", m, 8)
        return status, self.gen


def addr_of(root, name):
    """MAIN.X or X → address (only plain DINT variables)."""
    prog, _, var = name.upper().rpartition(".")
    for p in root.iter("Prog") if prog else [root.find("GlobalVars")]:
        if prog and p.get("Name", "").upper() != prog:
            continue
        for v in p.findall("Var"):
            if v.get("Name", "").upper() == var:
                return int(v.get("Addr"), 16)
    return None


def main():
    w = sys.argv[1] if len(sys.argv) > 1 else "main.benchW"
    witnesses = sys.argv[2:] or ["main.benchA", "main.benchB", "main.benchC"]
    pl = Plugin()
    pl.hello()
    sym_gen, root = None, None
    n = written = refused = stale_ok = bad_witness = 0
    generations = set()
    t0 = time.time()
    try:
        while True:
            if sym_gen != pl.gen:
                root = pl.symbols()
                sym_gen = pl.gen
                generations.add(sym_gen)
                addr_w = addr_of(root, w)
                addr_t = [addr_of(root, x) for x in witnesses]
                print(f"{time.strftime('%T')} generation {sym_gen}, CodeId {root.get('CodeId')}, "
                      f"plc {STATE.get(pl.state)}, {w} @ {addr_w and hex(addr_w)}, "
                      f"witnesses {[a and hex(a) for a in addr_t]}", flush=True)
            if addr_w is None or None in addr_t:
                time.sleep(0.5)
                pl.hello()
                continue
            n += 1
            status, g = pl.write(sym_gen, addr_w, struct.pack("<i", n % 2_000_000_000))
            if status == 0:
                written += 1
                if g != sym_gen:
                    # Written with the right generation, which changed right
                    # after (the notification waits for the write to end).
                    stale_ok += 1
            else:
                refused += 1
            st, data = pl.read([(a, 4) for a in addr_t])
            # Old addresses after a download point to other variables: the
            # witnesses count only with the generation they were resolved with.
            # Only with the PLC running: during a download with a new layout the
            # memory keeps the bytes of the old one until the PLC starts again
            # (measured on 03-12-2026, after «Rebuild all»), and the plugin
            # refuses every write while the PLC is not running.
            if st == 0 and pl.gen == sym_gen and pl.state == 1:
                vals = struct.unpack(f"<{len(addr_t)}i", data)
                if any(vals):
                    bad_witness += 1
                    print(f"FAIL: witnesses {dict(zip(witnesses, vals))} (generation {pl.gen})", flush=True)
            time.sleep(0.02)
    except KeyboardInterrupt:
        pass
    finally:
        print(f"\n{time.time() - t0:.0f} s, {len(generations)} generations, writes {written} accepted, "
              f"{refused} refused, written just before a change {stale_ok}, witness faults {bad_witness}")
        print("PASS" if not bad_witness else "FAIL")


if __name__ == "__main__":
    main()
