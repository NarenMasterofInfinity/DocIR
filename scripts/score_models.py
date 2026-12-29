"""Score the synthetic compare_models test. Usage: python3 scripts/score_models.py BENCH_DIR"""
import json
from pathlib import Path
from statistics import median
import sys

prices = {"gpt-6-luna": (.1, .01), "gpt-6.1-terra": (1, .05), "gpt-6.3-astra": (8, .4)}
links = {"forecast": "adjusts", "replace": "replaces", "scenario": "scenario_of"}
cases = ["sales", *links, "touching", "edges", "matrix"]


def check(name, review):
    items = review["regions"]

    def at(r, c, sheet=0):
        return next(i for i, t in enumerate(items) if t["sheet"] == sheet and any(
            a <= r <= b and x <= c <= y for a, x, b, y in t["boxes"]))

    def table(*boxes):
        ids = {at(r, c) for a, x, b, y in boxes for r in range(a, b+1) for c in range(x, y+1)}
        assert len(ids) == 1, "split table"
        i = ids.pop()
        assert items[i]["kind"] == "table", "wrong region type"
        return i

    if name in links:
        base, rev = table((2,1,4,2)), table((8,1,10,2))
        assert items[at(1,1,1)]["kind"] in ("paragraph","note"), "instruction"
        assert {"from":rev, "to":base, "relation":links[name]} in review["links"], "wrong or missing directed relation"
    elif name == "sales":
        main = table((3,1,5,4), (10,1,12,4))
        assert main != table((3,6,5,7)) and items[at(7,1)]["kind"] in ("paragraph","note"), "sales split or note"
    else:
        boxes = {"edges":[(1,1,2,2),(1,16383,2,16384),(1048575,16383,1048576,16384)],
                 "matrix":[(1,1,2,16384),(5,1,10005,8)],
                 "touching":[(1,1,8,3),(1,4,4,6),(5,4,8,6)]}[name]
        assert len({table(b) for b in boxes}) == len(boxes), "merged tables"


for model, (price, cache_price) in prices.items():
    cost = tokens = passed = calls = 0
    times = []
    for case in cases:
        file = Path(sys.argv[1]) / f"{model}-{case}.json"
        if not file.exists():
            continue
        result = json.loads(file.read_text())
        times.append(result["ms"])
        if "error" in result:
            print(model, case, result["error"])
            continue
        review = result["review"]
        assert review["model"] == model
        for u in review["usage"]:
            cached = u["input_tokens_details"].get("cached_tokens",0)
            writes = u["input_tokens_details"].get("cache_write_tokens",0)
            tokens += u["total_tokens"]
            cost += (u["input_tokens"] - cached + .25*writes + 5*u["output_tokens"])*price + cached*cache_price
            calls += 1
        try:
            check(case, review)
            passed += 1
        except (AssertionError, StopIteration) as e:
            print(model, case, "FAIL", e)
        print(case, [i["ranges"] for i in review["regions"]], review["links"])
    if times:
        print(model, passed, "passed of", len(times), "median ms", median(times), "tokens", tokens,
              "calls", calls, "estimated USD", round(cost/1e6,6))
