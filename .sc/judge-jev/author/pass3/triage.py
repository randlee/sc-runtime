import json, sys

# Leads only: list pairs with restates>=0.5 or conflict-shaped relation mass >=0.5.
for f in sys.argv[1:]:
    d = json.load(open(f))
    if not d.get("success"):
        print(f, "FAILED", d.get("error"))
        continue
    ents = d["data"]["entries"]
    leads = []
    for e in ents:
        r = e.get("relation") or {}
        unrel = r.get("unrelated", 0) + r.get("compatible", 0)
        if (e.get("overlap_p") or 0) >= 0.5 or unrel < 0.5:
            leads.append(e)
    print(
        f"== {ents[0]['item'] if ents else f}: pairs={d['data']['pairs']} entries={len(ents)} leads={len(leads)}"
    )
    for e in sorted(leads, key=lambda e: -(e.get("overlap_p") or 0)):
        r = e["relation"]
        top = max(r, key=r.get)
        print(
            f"  {e['partner']}.s{e['statement_index']} restates={e['overlap_p']:.2f} rel={top}:{r[top]:.2f} | {(e.get('statement') or '')[:140]}"
        )
