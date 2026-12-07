# Phase H: manual start

Phase lead: apyr. Rand, 6 Dec 2026 17:55: "run-lead is not available, apyr will start" and "Hook up cron hook manually if probably easiest."

These steps register what `.atm-bd/phase-h.toml` declares (`task.start`, `task.close` and the `hexide-dispatch` cron) with atm 1.7.2, without `atm-bd start`. The subcommands and flags were checked with `atm hook --help` and `atm cron --help` (atm 1.7.2). Nothing was registered while writing this file.

Run every command from the phase checkout that contains `.atm-bd/phase-h.toml` and resolves the `run` Beads database. The hook and cron launchers read `<cwd>/.atm-bd/python` and `<cwd>/.atm-bd/phase-h.toml`, so `--cwd` must be that checkout.

## 1. Interpreter that imports hexide_bd

The launchers at hexide-bd `44beae4` (`plugins/hexide-bd/{task_start_hook,task_close_hook,phase_cron}.py`) run the implementation with the absolute interpreter recorded in `.atm-bd/python`. That interpreter needs `hexide_bd` (hexide-bd `44beae4` or develop) and `atm_bd_types` (atm-bd `07cd8d9`, `crates/atm-bd-types`). `ATM_BD_WHEEL` and `HEXIDE_BD_WHEEL` are wheels built from those sources.

```sh
env_dir="$HOME/.local/share/atm-bd-phase-h"
uv venv --python 3.11 "$env_dir"
uv pip install --python "$env_dir/bin/python" "$ATM_BD_WHEEL" "$HEXIDE_BD_WHEEL"
"$env_dir/bin/python" -c 'import atm_bd_types, hexide_bd.task_start_hook, hexide_bd.task_close_hook, hexide_bd.phase_cron'
printf '%s\n' "$env_dir/bin/python" > .atm-bd/python
HBD=$("$env_dir/bin/python" -c 'import hexide_bd, os; print(os.path.dirname(hexide_bd.__file__))')
```

`.atm-bd/python` is machine-specific; do not commit it.

## 2. Register

```sh
atm hook register task.start --module "$HBD/task_start_hook.py" --phase h --cwd "$PWD"
atm hook register task.close --module "$HBD/task_close_hook.py" --phase h --cwd "$PWD"
atm cron start hexide-dispatch --cron '*/30 * * * * *' --module "$HBD/phase_cron.py" --phase h --cwd "$PWD" --until-hook
atm hook list --phase h --json
atm cron list --phase h --json
```

`--until-hook` uses `phase_cron.py`'s `cron.stop` reply as the stop condition. Check that both hooks are active with the phase checkout as cwd, and wait for one dispatch tick before any manual retry.

## 3. Stop

```sh
atm cron end --phase h hexide-dispatch
atm hook disable --phase h
```
