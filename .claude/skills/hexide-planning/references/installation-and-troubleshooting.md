# Installation and troubleshooting

CLIs this skill needs: `bd` (1.3.0 or newer), `git`, `gh`, `sc-compose`.

## Check First

```bash
for c in bd git gh sc-compose; do command -v "$c" && "$c" --version; done
```

Skip installation for any CLI this finds.

## Find Existing Install

Claude Code's shell may not share PATH with the interactive shell. Look in the common locations before installing:

```bash
for c in bd gh sc-compose; do
  for p in "$HOME/.local/bin/$c" "$HOME/.cargo/bin/$c" "/opt/homebrew/bin/$c" "/usr/local/bin/$c"; do
    [ -x "$p" ] && echo "Found $c at: $p" && break
  done
done
```

If found off PATH, use the full path or `export PATH="<dir>:$PATH"` for the session.

## Install

Follow each tool's own instructions; this file does not restate them.

| CLI | Source |
|---|---|
| `bd` | https://github.com/gastownhall/beads |
| `gh` | https://cli.github.com |
| `git` | the platform's package manager |
| `sc-compose` | https://github.com/randlee/sc-compose |

## Minimum Version

`bd` 1.3.0. No minimum is known for the others; none is claimed.

## PATH Troubleshooting

A CLI that works in a terminal and is missing here is a PATH difference: shell init files are not read. Export the directory for the session, as above.

## Validation

```bash
bd version && git --version && gh --version && sc-compose --version
```

## Known Issues

None recorded yet for this skill.
