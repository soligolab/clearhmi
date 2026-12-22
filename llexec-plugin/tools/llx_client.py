#!/usr/bin/env python3
"""Test client of LLXPlugin_SwsBridge (phase 1): HELLO, GET_SYM, then READ of
some variables for N seconds, with the events. Run it on the device as `user`.
Usage: llx_client.py [seconds] [variable ...]   (default: 5 s, CNT)"""
import array, os, socket, struct, sys, time
import xml.etree.ElementTree as ET

SOCK = b"\0sws-llx-0"
SIZES = {"BOOL": 1, "SINT": 1, "USINT": 1, "BYTE": 1, "INT": 2, "UINT": 2, "WORD": 2, "DINT": 4, "UDINT": 4,
         "DWORD": 4, "REAL": 4, "TIME": 4, "LINT": 8, "ULINT": 8, "LWORD": 8, "LREAL": 8}
FMT = {"BOOL": "B", "SINT": "b", "USINT": "B", "BYTE": "B", "INT": "h", "UINT": "H", "WORD": "H", "DINT": "i",
       "UDINT": "I", "DWORD": "I", "REAL": "f", "TIME": "I", "LINT": "q", "ULINT": "Q", "LWORD": "Q", "LREAL": "d"}
STATE = {0: "unknown", 1: "running", 2: "stopped", 3: "stopping"}

def main():
    secs = float(sys.argv[1]) if len(sys.argv) > 1 else 5
    names = [n.upper() for n in sys.argv[2:]] or ["CNT"]
    s = socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET)
    s.connect(SOCK)
    seq = 0
    def req(t, body=b""):
        nonlocal seq; seq += 1
        s.send(struct.pack("<HHI", t, 0, seq) + body)
        return seq
    req(1, struct.pack("<I", 1))
    while True:
        m = s.recv(65536); t, _, q = struct.unpack_from("<HHI", m)
        if t == 2: break
    proto, gen, st, pid = struct.unpack_from("<IIB3xI", m, 8)
    print(f"WELCOME protocol {proto}, generation {gen}, plc {STATE.get(st)}, pid {pid}")
    req(3)
    fds = array.array("i")
    while True:
        m, anc, _, _ = s.recvmsg(64, socket.CMSG_LEN(4))
        if struct.unpack_from("<H", m)[0] == 4: break
    err, size = struct.unpack_from("<iQ", m, 8)
    for lvl, typ, data in anc:
        if lvl == socket.SOL_SOCKET and typ == socket.SCM_RIGHTS: fds.frombytes(data[:4])
    with os.fdopen(fds[0], "rb") as f: root = ET.fromstring(f.read())
    print(f"SYM errno {err}, {size} bytes, CodeId {root.get('CodeId')}")
    vars_ = {}
    for v in root.iter("Var"):
        if v.get("Addr") and v.get("Type") in SIZES: vars_.setdefault(v.get("Name"), v)
    for p in root.iter("Prog"):
        for v in p.iter("Var"):
            if v.get("Addr") and v.get("Type") in SIZES: vars_[f"{p.get('Name')}.{v.get('Name')}"] = v
    sel = [(n, int(vars_[n].get("Addr"), 16), vars_[n].get("Type")) for n in names if n in vars_]
    missing = [n for n in names if n not in vars_]
    if missing: print("not in the symbols:", missing)
    body = struct.pack("<I", len(sel)) + b"".join(struct.pack("<QI", a, SIZES[ty]) for _, a, ty in sel)
    end = time.time() + secs; n = 0; worst = 0.0
    while time.time() < end:
        t0 = time.perf_counter(); q = req(5, body)
        while True:
            m = s.recv(65536); t = struct.unpack_from("<H", m)[0]
            if t == 7:
                g, st, ev = struct.unpack_from("<IB3xI", m, 8)
                if ev: print(f"EVENT {ev}, generation {g}, plc {STATE.get(st)}")
                continue
            if t == 6 and struct.unpack_from("<I", m, 4)[0] == q: break
        worst = max(worst, time.perf_counter() - t0)
        status, g, st, bad = struct.unpack_from("<iIB3xI", m, 8)
        off = 24; vals = []
        for name, _, ty in sel:
            vals.append(f"{name}={struct.unpack_from('<' + FMT[ty], m, off)[0]}"); off += SIZES[ty]
        n += 1
        if n % 10 == 1: print(f"DATA status {status} gen {g} plc {STATE.get(st)}: {' '.join(vals) if status == 0 else f'bad range {bad}'}")
        time.sleep(0.1)
    print(f"{n} reads, slowest {worst * 1000:.2f} ms")

main()
