import json
import sys

value = json.load(sys.stdin)
print(json.dumps({"n": value["n"] + 1}, separators=(",", ":")))
