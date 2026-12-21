`spec-examples.json` copies the resource and read-content examples and the tool
metadata from MCP Apps specification 2026-01-26, sections UI Resource Format
and Resource Discovery: https://github.com/modelcontextprotocol/ext-apps/blob/main/specification/2026-01-26/apps.mdx

`expected.json` removes the optional resource description, content `_meta`,
and tool visibility because these helper signatures do not accept them. Its
capabilities are copied from `docs/plans/phase-j/spikes/j-0b.md`.
