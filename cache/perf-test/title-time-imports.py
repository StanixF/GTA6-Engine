"""Imports du titre (lecture seule) : DLLs et fonctions liees au temps."""
import struct, sys, re, collections
if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
data = open(sys.argv[1], "rb").read()
pe = struct.unpack_from("<I", data, 0x3C)[0]
nsec = struct.unpack_from("<H", data, pe + 6)[0]
sizeopt = struct.unpack_from("<H", data, pe + 20)[0]
opt = pe + 24
magic = struct.unpack_from("<H", data, opt)[0]
dd = opt + (112 if magic == 0x20B else 96)
secs = []
sb = opt + sizeopt
for i in range(nsec):
    b = sb + 40 * i
    name = data[b:b + 8].rstrip(b"\0").decode("latin1")
    vs, va, rs, rp = struct.unpack_from("<IIII", data, b + 8)
    secs.append((name, va, vs, rs, rp))
print("sections:", ", ".join(f"{n}@{va:#x}/{vs:#x} raw{rp:#x}/{rs:#x}" for n, va, vs, rs, rp in secs))
def off(rva):
    for n, va, vs, rs, rp in secs:
        if va <= rva < va + max(vs, rs, 1):
            return rp + (rva - va)
    return None
def cstr(o):
    return data[o:data.index(b"\0", o)].decode("latin1") if o is not None else "?"
imp_rva = struct.unpack_from("<I", data, dd + 8)[0]
print("import directory RVA:", hex(imp_rva), "-> file", off(imp_rva))
TIME = re.compile(r"(?i)tick|time|perf|clock|chrono")
by_dll = collections.defaultdict(list)
alln = 0
i = 0
while True:
    d = off(imp_rva) + 20 * i
    orig, ts, fwd, name_rva, first = struct.unpack_from("<IIIII", data, d)
    if (orig | name_rva | first) == 0:
        break
    dll = cstr(off(name_rva))
    src = first or orig
    k = 0
    while src:
        o = off(src) + 8 * k
        ent = struct.unpack_from("<Q", data, o)[0]
        if ent == 0:
            break
        if ent >> 63:
            by_dll[dll].append("#%d" % (ent & 0xFFFF)); alln += 1
        else:
            nm = cstr(off(ent & 0x7FFFFFFF) + 2); by_dll[dll].append(nm); alln += 1
        k += 1
    i += 1
print(f"\n{len(by_dll)} DLLs importees, {alln} imports au total\n")
for dll in sorted(by_dll):
    hits = sorted(n for n in by_dll[dll] if TIME.search(n))
    print(f"{dll}: {len(by_dll[dll])} imports" + (f", temps: {', '.join(hits)}" if hits else ""))
