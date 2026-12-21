## MCP App View

The View reuses the widget form through `mcpClient` and calls existing tools;
it has no list operation. A list operation added to a View must accept `limit`
and `cursor` and return `next_cursor`. Run `just build-view` before compiling
the daemon after changing the embedded View.
