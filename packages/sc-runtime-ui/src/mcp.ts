import { failure, isEnvelope, type AppClient } from "./client.js";
export const toolName = (op: string) => op.replaceAll(".", "_");
export type ToolCaller = (
  name: string,
  args: unknown,
) => Promise<{ structuredContent?: unknown }>;
export function mcpClient(callServerTool: ToolCaller): AppClient {
  return {
    async call(op, input) {
      try {
        const r = await callServerTool(toolName(op), input);
        if (isEnvelope(r.structuredContent))
          return r.structuredContent as never;
        return failure(
          "internal",
          "CLIENT.TOOL_ERROR",
          "Tool returned no envelope",
        );
      } catch (e) {
        const x = e as { code?: unknown; message?: unknown };
        return x && x.code === -32602
          ? failure("invalid_input", "INPUT.INVALID", String(x.message ?? e))
          : failure(
              "internal",
              "CLIENT.TOOL_ERROR",
              e instanceof Error ? e.message : String(e),
            );
      }
    },
  };
}
