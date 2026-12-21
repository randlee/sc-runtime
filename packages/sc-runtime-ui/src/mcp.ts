import { errorMessage, failure, settle, type AppClient } from "./client.js";
export const toolName = (op: string) => op.replaceAll(".", "_");
export type ToolCaller = (
  name: string,
  args: unknown,
) => Promise<{ structuredContent?: unknown }>;

function toolFailure(cause: unknown) {
  const error = cause as (Error & { code?: number }) | undefined;
  return error?.code === -32602
    ? failure("invalid_input", "INPUT.INVALID", String(error.message ?? cause))
    : failure("internal", "CLIENT.TOOL_ERROR", errorMessage(cause));
}

export function mcpClient(callServerTool: ToolCaller): AppClient {
  return {
    call: (op, input) =>
      settle(
        async () =>
          (await callServerTool(toolName(op), input)).structuredContent,
        toolFailure,
        "Tool returned no envelope",
      ),
  };
}
