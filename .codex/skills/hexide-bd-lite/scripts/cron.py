import os
import sys

try:
    python = open(".atm-bd/python").read().strip()
    os.execv(python, [python, "-m", "hexide_bd.simple_cron"])
except (OSError, ValueError) as error:
    print(f"PHASE_CONFIG_INVALID: {error}; run atm-bd install again", file=sys.stderr)
    print('{"result":"pass-through"}')
