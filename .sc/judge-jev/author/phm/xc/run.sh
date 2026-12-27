#!/bin/zsh
cd /Users/randlee/github/sc-runtime-worktrees/plan/phase-m
export SC_PROJECT=sc-runtime
id=$1; k=${id%%-*}; k=${k:l}
uv run -q --script .claude/skills/judge-jev/scripts/jev_judge.py crosscheck --$k $id --against-all --split --index .sc/judge-jev/author/phm/index1.json > .sc/judge-jev/author/phm/xc/$id.json 2> .sc/judge-jev/author/phm/xc/$id.err
echo "$id rc=$?"
