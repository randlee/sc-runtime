export interface AiProfile {
  id: string;
  backend: string;
  capabilities: {
    stop: boolean;
    approvals: boolean;
  };
}

export type RunState =
  | "accepted"
  | "running"
  | "completed"
  | "interrupted"
  | "failed"
  | "unknown";

export interface AiRun {
  id: number;
  state: RunState;
}

export type ApprovalState =
  | "pending"
  | "approved"
  | "declined"
  | "expired"
  | "unknown";

export interface AiApproval {
  id: number;
  run_id: number;
  kind: "command" | "file_change" | "tool";
  summary: string;
  state: ApprovalState;
}

export interface AiSessionSnapshot {
  session_id: number;
  profile: string;
  backend: string;
  workspace: string | null;
  title: string | null;
  runs: AiRun[];
  pending_approvals: AiApproval[];
  last_seq: number;
  decision_token: string;
}

export interface AiEvent {
  version: number;
  session_id: number;
  seq: number;
  run_id: number | null;
  at_ms: number;
  kind:
    | "user_message"
    | "run_started"
    | "text_delta"
    | "tool_started"
    | "tool_finished"
    | "approval_requested"
    | "approval_resolved"
    | "run_finished"
    | "outcome_unknown";
  data?: Record<string, unknown>;
}

export interface AiEventsPage {
  events: Array<Omit<AiEvent, "version">>;
  version: number;
  next_cursor: number;
  has_more: boolean;
}

export type AiDecision = "approve" | "decline";
