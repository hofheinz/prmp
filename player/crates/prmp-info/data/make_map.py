#!/usr/bin/env python3
"""Makes map.bin, the base map of the information pages (see README.md).

    make_map.py NATURAL_EARTH_DIR CITIES.json MOTORWAYS.pickle map.bin

NATURAL_EARTH_DIR holds the 1:10m GeoJSON files of Natural Earth;
CITIES.json is cities15000.json of the geonamescache package (GeoNames);
MOTORWAYS.pickle is a list of (WKB line, routes, subclass) read from the
segments of class "motorway" of Overture Maps (OpenStreetMap data).

The map is stored in the projection of the German weather service's radar
grid, in steps of 1/20 km from the grid's upper left corner, so that the
radar pictures need no conversion.
"""
import collections, json, math, os, pickle, re, struct, sys, unicodedata

W, E, N, S = -260.0, 1360.0, -260.0, 1460.0  # km, beyond the radar's 1100×1200
UNIT = 20  # steps per km

# --- the projection (polar stereographic on the WGS 84 ellipsoid) ---
A, B = 6378137.0, 6356752.3142451802
EC = math.sqrt(1 - (B / A) ** 2)
LAT_TS, LON_0, X_0, Y_0 = math.radians(60), math.radians(10), 543196.83521776402, 3622588.8619310018


def _t(lat):
    s = EC * math.sin(lat)
    return math.tan(math.pi / 4 - lat / 2) / ((1 - s) / (1 + s)) ** (EC / 2)


_K = A * (math.cos(LAT_TS) / math.sqrt(1 - (EC * math.sin(LAT_TS)) ** 2)) / _t(LAT_TS)


def grid(lon, lat):
    """Kilometres from the upper left corner of the grid, right and down."""
    rho = _K * _t(math.radians(lat))
    d = math.radians(lon) - LON_0
    return (X_0 + rho * math.sin(d)) / 1000 + 0.5, -(Y_0 - rho * math.cos(d)) / 1000 + 0.5


# --- lines ---
def simplify(p, tol):
    if len(p) < 3:
        return p
    keep = [False] * len(p)
    keep[0] = keep[-1] = True
    stack = [(0, len(p) - 1)]
    while stack:
        a, b = stack.pop()
        (ax, ay), (bx, by) = p[a], p[b]
        dx, dy = bx - ax, by - ay
        n = dx * dx + dy * dy
        best, at = tol, None
        for i in range(a + 1, b):
            px, py = p[i][0] - ax, p[i][1] - ay
            t = max(0.0, min(1.0, (px * dx + py * dy) / n)) if n else 0.0
            d = math.hypot(px - t * dx, py - t * dy)
            if d > best:
                best, at = d, i
        if at is not None:
            keep[at] = True
            stack += [(a, at), (at, b)]
    return [q for q, k in zip(p, keep) if k]


def inside(q):
    return W <= q[0] <= E and N <= q[1] <= S


def clipped(p):
    """The parts of a line inside the map, with one point beyond each end."""
    out, cur = [], []
    for i, q in enumerate(p):
        if inside(q):
            if not cur and i:
                cur.append(p[i - 1])
            cur.append(q)
        elif cur:
            out.append(cur + [q])
            cur = []
    if cur:
        out.append(cur)
    return [c for c in out if len(c) > 1]


def clip_ring(p):
    """A polygon's ring cut to the map (Sutherland–Hodgman)."""
    for axis, bound, sign in ((0, W, 1), (0, E, -1), (1, N, 1), (1, S, -1)):
        out = []
        for a, b in zip(p, p[1:] + p[:1]):
            ia, ib = (a[axis] - bound) * sign >= 0, (b[axis] - bound) * sign >= 0
            if ia:
                out.append(a)
            if ia != ib:
                t = (bound - a[axis]) / (b[axis] - a[axis])
                out.append((a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])))
        p = out
        if not p:
            return []
    return p


def geo(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)["features"]


def near(coords):
    return any(-4 < x < 26 and 43 < y < 59 for x, y in coords)


def ne_lines(path, tol, want=lambda p: True):
    out = []
    for f in geo(path):
        g = f["geometry"]
        if not g or not want(f["properties"]):
            continue
        for c in g["coordinates"] if g["type"].startswith("Multi") else [g["coordinates"]]:
            c = [q[:2] for q in c]
            if near(c):
                out += [simplify(l, tol) for l in clipped([grid(*q) for q in c])]
    return [l for l in out if sum(math.dist(a, b) for a, b in zip(l, l[1:])) > 1]


def ne_areas(path, tol, least):
    out = []
    for f in geo(path):
        g = f["geometry"]
        if not g:
            continue
        for poly in g["coordinates"] if g["type"] == "MultiPolygon" else [g["coordinates"]]:
            for ring in poly:
                r = [q[:2] for q in ring]
                if not near(r):
                    continue
                # Points far away (the ring of a whole continent) stay
                # finite in this projection; clipping removes them.
                r = clip_ring([grid(x, max(y, -60.0)) for x, y in r])
                if len(r) < 3:
                    continue
                area = abs(sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(r, r[1:] + r[:1]))) / 2
                if area >= least:
                    r = simplify(r + r[:1], tol)
                    if len(r) > 3:
                        out.append(r)
    return out


# --- motorways ---
def wkb_line(b):
    order = "<" if b[0] == 1 else ">"
    kind, n = struct.unpack(order + "II", b[1:9])
    assert kind == 2, kind
    v = struct.unpack(order + f"{2 * n}d", b[9 : 9 + 16 * n])
    return [grid(v[2 * i], v[2 * i + 1]) for i in range(n)]


def every(p, step):
    """Points every `step` km along the line, with its ends."""
    out, left = [p[0]], step
    for a, b in zip(p, p[1:]):
        d = math.dist(a, b)
        at = left
        while at < d:
            out.append((a[0] + (b[0] - a[0]) * at / d, a[1] + (b[1] - a[1]) * at / d))
            at += step
        left = at - d
    if math.dist(out[-1], p[-1]) > 0.02:
        out.append(p[-1])
    return out


def one_line(parts, thin=True):
    """One line for a road given as its two carriageways, in pieces (`thin`),
    or only the pieces that follow each other joined."""
    # Pieces that follow each other, joined.
    starts = collections.defaultdict(list)
    for i, p in enumerate(parts):
        starts[(round(p[0][0], 2), round(p[0][1], 2))].append(i)
    ends = {(round(p[-1][0], 2), round(p[-1][1], 2)) for p in parts}
    used, chains = set(), []
    order = [i for i, p in enumerate(parts) if (round(p[0][0], 2), round(p[0][1], 2)) not in ends]
    for i in order + list(range(len(parts))):
        if i in used:
            continue
        chain = []
        while i is not None and i not in used:
            used.add(i)
            chain += parts[i] if not chain else parts[i][1:]
            i = next((j for j in starts[(round(chain[-1][0], 2), round(chain[-1][1], 2))] if j not in used), None)
        chains.append(chain)
    if not thin:
        return chains
    length = lambda p: sum(math.dist(a, b) for a, b in zip(p, p[1:]))
    chains.sort(key=length, reverse=True)
    # What runs beside a line already taken (the other carriageway) goes.
    taken = collections.defaultdict(list)
    cell = lambda q: (int(q[0] // 0.2), int(q[1] // 0.2))

    def beside(q, chain, at):
        x, y = cell(q)
        return any(
            math.dist(q, r) < 0.16 and (c != chain or at - a > 1.5)
            for i in (x - 1, x, x + 1)
            for j in (y - 1, y, y + 1)
            for r, c, a in taken.get((i, j), ())
        )

    kept = []
    for n, c in enumerate(chains):
        runs, cur = [], []
        # A chain may turn at the end of the road and come back.
        for i, q in enumerate(every(c, 0.05)):
            if beside(q, n, i * 0.05):
                if cur:
                    runs.append(cur + [q])
                    cur = []
            else:
                cur.append(q)
                taken[cell(q)].append((q, n, i * 0.05))
        if cur:
            runs.append(cur)
        kept += [r for r in runs if length(r) > 0.6]
    # Ends that nearly meet, joined.
    joined = True
    while joined:
        joined = False
        for i in range(len(kept)):
            best = (0.6, None, None)
            for j in range(len(kept)):
                if i == j:
                    continue
                for k, q in enumerate((kept[j][0], kept[j][-1])):
                    d = math.dist(kept[i][-1], q)
                    if d < best[0]:
                        best = (d, j, k)
            if best[1] is not None:
                other = kept[best[1]]
                kept[i] = kept[i] + (other if best[2] == 0 else other[::-1])
                kept.pop(best[1])
                joined = True
                break
            r = kept[i][::-1]
            if any(i != j and min(math.dist(r[-1], p[0]), math.dist(r[-1], p[-1])) < 0.6 for j, p in enumerate(kept)):
                kept[i] = r
                joined = True
                break
    return [simplify(k, 0.05) for k in kept if length(k) > 1]


NATIONAL = {
    "BAB": "D", "DE:national": "D", "Bundesautobahnen": "D", "NL:A": "NL", "AT:A-road": "A", "AT:S-road": "A",
    "FR:A-road": "F", "CH:motorway": "CH", "ch:motorway": "CH", "CZ:national": "CZ", "cz:national": "CZ",
    "BE:A-road": "B", "pl:national": "PL", "PL:motorway": "PL", "PL:expressway": "PL", "LU:A-road": "L", "DK:national": "DK",
}


# Numbers no route in the extract carries: found by the coarse roads of
# Natural Earth nearby, or by where the road is.
# By the number of the European road they are part of (within a box).
EUROPEAN = {
    "E50": ("A6", 48.9, 6.9, 49.8, 12.7),
    "E31": ("A57", 50.9, 6.0, 51.8, 7.0),
    "E451": ("A67", 49.55, 8.3, 50.02, 8.68),
    "E54": ("A96", 47.5, 9.6, 48.2, 11.37),
    "E45": ("A7", 49.7, 9.2, 54.9, 10.6),
    "E43": ("A7", 47.99, 9.9, 49.8, 10.4),
}
# Stretches whose number the source lacks or that lie in a box above, as
# places along them (latitude, longitude).
STRETCHES = [
    ("A5", (50.06, 8.59), (50.00, 8.60), (49.91, 8.61), (49.85, 8.62), (49.77, 8.60), (49.70, 8.60), (49.62, 8.62)),
    ("A28", (53.15, 8.19), (53.12, 8.26), (53.06, 8.35), (53.06, 8.53), (53.03, 8.67), (53.01, 8.70)),
    ("A46", (51.02, 6.12), (51.07, 6.21), (51.07, 6.32), (51.10, 6.37), (51.09, 6.46), (51.11, 6.57), (51.18, 6.67)),
    ("A46", (51.16, 6.76), (51.19, 6.78), (51.21, 7.04), (51.26, 7.12), (51.31, 7.27)),
    ("A59", (51.55, 6.73), (51.45, 6.78), (51.35, 6.76)),
    ("A59", (51.19, 6.87), (51.05, 6.94), (51.04, 6.97)),
    ("A59", (50.81, 7.13), (50.72, 7.17)),
    ("A60", (49.94, 7.94), (49.98, 8.00), (50.00, 8.11), (50.00, 8.18), (49.96, 8.24), (49.98, 8.34), (49.98, 8.46)),
    ("A66", (50.05, 8.17), (50.06, 8.45), (50.10, 8.49), (50.13, 8.57), (50.13, 8.66)),
    ("A67", (50.02, 8.50), (49.98, 8.46), (49.91, 8.52), (49.86, 8.59), (49.81, 8.58), (49.70, 8.55), (49.60, 8.56)),
    ("A95", (48.11, 11.49), (48.03, 11.43), (47.78, 11.35), (47.60, 11.18)),
    ("A96", (48.11, 11.35), (48.13, 11.41), (48.12, 11.51)),
]
UNNAMED = {"A5", "A6", "A7", "A28", "A48", "A52", "A57", "A65", "A66", "A67", "A96"}
BOXES = [  # south, west, north, east
    ("A99", 48.03, 11.37, 48.26, 11.79),
    ("A98", 47.54, 7.62, 47.66, 8.30),
    ("A98", 47.80, 8.86, 47.88, 9.02),
]


def mostly_in(line, s, w, n, e):
    x0, y0 = grid(w, n)
    x1, y1 = grid(e, s)
    return sum(x0 < x < x1 and y0 < y < y1 for x, y in line) * 2 > len(line)


def number_of(line, coarse):
    """The number of a road without one, from the coarse roads."""
    if not mostly_in(line, 47.56, 5.9, 55.1, 15.1):
        return None  # The neighbours count their own.
    votes, pts = collections.Counter(), every(line, 0.5)
    for a, b in zip(pts, pts[1:]):
        d = math.dist(a, b)
        if d < 0.1:
            continue
        ux, uy = (b[0] - a[0]) / d, (b[1] - a[1]) / d
        best = (4.5, None)
        for ref, c, e in coarse.get((int(a[0] // 10), int(a[1] // 10)), ()):
            n = math.dist(c, e)
            if n < 0.01 or abs((e[0] - c[0]) * ux + (e[1] - c[1]) * uy) / n < 0.75:
                continue
            t = max(0, min(1, ((a[0] - c[0]) * (e[0] - c[0]) + (a[1] - c[1]) * (e[1] - c[1])) / n / n))
            g = math.dist(a, (c[0] + t * (e[0] - c[0]), c[1] + t * (e[1] - c[1])))
            if g < best[0]:
                best = (g, ref)
        votes[best[1]] += 1
    if votes:
        ref, n = votes.most_common(1)[0]
        if ref in UNNAMED and n * 2 > sum(votes.values()):
            return ref
    return None


def stretch_of(line):
    """The number of a piece that follows one of STRETCHES within 2 km."""
    pts = every(line, 0.3)
    ways = [(name, [grid(lon, lat) for lat, lon in places]) for name, *places in STRETCHES]
    best = (2.0, None)
    for name, way in ways:
        far, along = [], 0
        for a, b in zip(pts, pts[1:]):
            d = max(math.dist(a, b), 1e-6)
            g, cos = 1e9, 0
            for c, e in zip(way, way[1:]):
                n = math.dist(c, e)
                t = max(0, min(1, ((a[0] - c[0]) * (e[0] - c[0]) + (a[1] - c[1]) * (e[1] - c[1])) / n / n))
                h = math.dist(a, (c[0] + t * (e[0] - c[0]), c[1] + t * (e[1] - c[1])))
                if h < g:
                    g, cos = h, abs((e[0] - c[0]) * (b[0] - a[0]) + (e[1] - c[1]) * (b[1] - a[1])) / n / d
            far.append(g)
            along += cos > 0.6
        if far and max(far) < 3 and along * 3 > len(far) * 2 and sum(far) / len(far) < best[0]:
            best = (sum(far) / len(far), name)
    return best[1]


def coarse_roads(path):
    out = collections.defaultdict(list)
    for f in geo(path):
        g, p = f["geometry"], f["properties"]
        ref = next((m[0] for k in ("local", "label2", "routeraw", "label") for m in [re.search(r"\bA\d+\b", p[k] or "")] if m), None)
        for c in g["coordinates"] if g["type"].startswith("Multi") else [g["coordinates"]]:
            if not any(5 < x < 16 and 47 < y < 56 for x, y in c):
                continue
            l = [grid(*q) for q in c]
            for a, b in zip(l, l[1:]):
                x0, x1 = sorted((a[0], b[0]))
                y0, y1 = sorted((a[1], b[1]))
                for i in range(int((x0 - 5) // 10), int((x1 + 5) // 10) + 1):
                    for j in range(int((y0 - 5) // 10), int((y1 + 5) // 10) + 1):
                        out[(i, j)].append((ref, a, b))
    return out


def motorways(path, coarse):
    with open(path, "rb") as f:
        rows = pickle.load(f)
    coarse = coarse_roads(coarse)
    unnamed = []
    roads = collections.defaultdict(list)
    for geom, routes, sub in rows:
        if sub == "link":
            continue
        line = wkb_line(geom)
        refs = {
            (NATIONAL[r["network"]], r["ref"].replace(" ", ""))
            for r in routes or []
            if r.get("network") in NATIONAL and r.get("ref")
        }
        # Some only have a name, such as "BAB A 49 Gießen - Kassel".
        for r in routes or []:
            m = re.search(r"(?:\b(?:BAB|Bundesautobahn|Autobahn)\s+A?\s?|^A )(\d{1,3})\b", r.get("name") or "")
            if m:
                refs.add(("D", "A" + m[1]))
        refs = {(c, r) for c, r in refs if re.fullmatch(r"[A-Z]?\d{1,3}[a-z]?", r) and not r.startswith("E")}
        german = sorted(r for c, r in refs if c == "D" and r.startswith("A"))
        if german:
            for r in german[:2]:
                roads[("D", r)].append(line)
        elif refs:
            roads[sorted(refs)[0]].append(line)
        elif ref := stretch_of(line):
            roads[("D", ref)].append(line)
        else:
            european = {r["ref"].replace(" ", "") for r in routes or [] if r.get("ref")}
            found = [n for e, (n, *box) in EUROPEAN.items() if e in european and mostly_in(line, *box)]
            found = [n for n, *box in BOXES if mostly_in(line, *box)] or found
            if found:
                roads[("D", found[0])].append(line)
            else:
                unnamed.append(line)
    # Joined first: a long piece says more about its road than a short one.
    for line in one_line(unnamed, False):
        ref = number_of(line, coarse)
        roads[("D", ref) if ref else ("", "")].append(line)
    out = []
    for key, parts in sorted(roads.items()):
        for l in one_line(parts):
            for c in clipped(l):
                # German motorways by their number; the others are only
                # drawn.
                out.append((key[1] if key[0] == "D" and key[1].startswith("A") else "", c))
    return out


# --- towns ---
GERMAN = {
    "Munich": "München", "Cologne": "Köln", "Nuremberg": "Nürnberg", "Hanover": "Hannover", "Frankfurt am Main": "Frankfurt",
    "Prague": "Prag", "Vienna": "Wien", "Zürich": "Zürich", "Strasbourg": "Straßburg", "Brussels": "Brüssel",
    "Liège": "Lüttich", "Luxembourg": "Luxemburg", "Copenhagen": "Kopenhagen", "Genève": "Genf", "Milano": "Mailand",
    "Milan": "Mailand", "Brno": "Brünn", "Wrocław": "Breslau", "Poznań": "Posen", "Szczecin": "Stettin",
    "The Hague": "Den Haag", "Antwerpen": "Antwerpen", "Antwerp": "Antwerpen", "Gent": "Gent", "Ghent": "Gent",
    "Brugge": "Brügge", "Bruges": "Brügge", "Verona": "Verona", "Turin": "Turin", "Torino": "Turin", "Bolzano": "Bozen",
    "Trento": "Trient", "Pilsen": "Pilsen", "Karlovy Vary": "Karlsbad", "Venice": "Venedig", "Colmar": "Colmar",
    "Mulhouse": "Mülhausen", "Nancy": "Nancy", "Lille": "Lille", "Geneva": "Genf", "Bruxelles": "Brüssel",
}
ENGLISH = {"Genève": "Geneva", "Brno": "Brno", "Köln": "Cologne", "Frankfurt am Main": "Frankfurt"}


def towns(path):
    with open(path, encoding="utf-8") as f:
        rows = json.load(f).values()
    out = []
    for r in rows:
        if not (44 < r["latitude"] < 57.5 and -1 < r["longitude"] < 21.5):
            continue
        at = grid(r["longitude"], r["latitude"])
        de = r["countrycode"] == "DE"
        if not inside(at) or r["population"] < (15000 if de else 60000):
            continue
        name = r["name"]
        out.append((r["population"], ENGLISH.get(name, name), GERMAN.get(name, name), at, de))
    out.sort(key=lambda t: -t[0])
    return out


# --- writing ---
def varint(v, out):
    while v > 127:
        out.append(v & 127 | 128)
        v >>= 7
    out.append(v)


def zigzag(v, out):
    varint(v * 2 if v >= 0 else -v * 2 - 1, out)


def put_lines(lines, out, name=None):
    varint(len(lines), out)
    for i, l in enumerate(lines):
        if name:
            put_text(name[i], out)
        pts = [(round(x * UNIT), round(y * UNIT)) for x, y in l]
        pts = [p for i, p in enumerate(pts) if i == 0 or p != pts[i - 1]]
        varint(len(pts), out)
        px = py = 0
        for x, y in pts:
            zigzag(x - px, out)
            zigzag(y - py, out)
            px, py = x, y


def put_text(t, out):
    b = unicodedata.normalize("NFC", t).encode()
    varint(len(b), out)
    out += b


def main():
    ne, cities, roads, target = sys.argv[1:]
    ne = lambda n, d=ne: os.path.join(d, n + ".json")
    out = bytearray()
    report = {}

    def section(name, lines, names=None):
        at = len(out)
        put_lines(lines, out, names)
        report[name] = (len(lines), sum(len(l) for l in lines), len(out) - at)

    section("land", ne_areas(ne("ne_10m_land"), 0.35, 6))
    lakes = ne_areas(ne("ne_10m_lakes"), 0.15, 3) + ne_areas(ne("ne_10m_lakes_europe"), 0.15, 3)
    section("lakes", lakes)
    section("rivers", ne_lines(ne("ne_10m_rivers_lake_centerlines"), 0.3, lambda p: p["scalerank"] <= 6)
            + ne_lines(ne("ne_10m_rivers_europe"), 0.3, lambda p: p["scalerank"] <= 10))
    section("borders", ne_lines(ne("ne_10m_admin_0_boundary_lines_land"), 0.25))
    section("states", ne_lines(ne("ne_10m_admin_1_states_provinces_lines"), 0.25, lambda p: p["ADM0_NAME"] == "Germany"))
    m = motorways(roads, ne("ne_10m_roads"))
    section("motorways", [l for _, l in m], [r for r, _ in m])
    t = towns(cities)
    at = len(out)
    varint(len(t), out)
    for pop, en, de, (x, y), german in t:
        varint(pop // 1000 * 2 + german, out)
        zigzag(round(x * UNIT), out)
        zigzag(round(y * UNIT), out)
        put_text(en, out)
        put_text("" if en == de else de, out)
    report["towns"] = (len(t), len(t), len(out) - at)
    with open(target, "wb") as f:
        f.write(out)
    for k, v in report.items():
        print(f"{k:10} {v[0]:6} lines {v[1]:7} points {v[2]:8} bytes")
    print(len(out), "bytes")


if __name__ == "__main__":
    main()
