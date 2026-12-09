# Hook campaign evidence

These JSON campaigns and their original HTML reports were acquired on
`atmbench@rand-m5`. The 2026-12-07 run used
`just --justfile scripts/benchmark/justfile benchmark hook`; the 2026-12-08
run used the same command.
The campaigns are `20261207T163836Z-rand-m5` (2026-12-07, measured commit
`48f8ed02a4fc0c22bad8226768f141f639094c3b`) and
`20261208T073656Z-rand-m5` (2026-12-08, measured commit
`69320c25bc91a3e090450ec67cb6ab4b32ed42f5`). Each historical campaign
JSON holds 50 cold and 50 warm measurements per hook kind. The current
report JSON retains their aggregate values, which the release gate compares
with the six hook median ceilings.
