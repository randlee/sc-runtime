import json, sys

for p in sys.argv[1:]:
    d = json.load(open(p))
    if not d.get("success"):
        print(p, "FAILED", d.get("error"))
        continue
    es = d["data"]["entries"]
    print("==", p, len(es), "pairs; skipped", len(d["data"].get("skipped", [])))
    for e in es:
        r = e["relation"]
        rs = r.get("A restricts B", 0) + r.get("B restricts A", 0) + r.get("both", 0)
        if rs >= 0.6 or e["overlap_p"] >= 0.9:
            st = (e.get("statement") or "")[:150]
            print(
                f"  {e['partner']}.s{e.get('statement_index')} ov={e['overlap_p']:.2f} rs={rs:.2f} :: {st}"
            )
