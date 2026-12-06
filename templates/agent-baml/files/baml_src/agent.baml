// Typed functions behind src/<package>/llm.py.
//
// BAML owns the types, output parsing, client, and retries. The prose
// instructions come from prompts/*.md and arrive as `instructions`, so prompts
// are edited in one place. Test any function in the BAML playground, then run
// `uv run baml-cli generate`.

// Plain-text completion (the planner).
function Complete(instructions: string, prompt: string) -> string {
  client Main
  prompt #"
    {{ _.role("system") }}
    {{ instructions }}

    {{ _.role("user") }}
    {{ prompt }}
  "#
}

// ── Tool-use loop ─────────────────────────────────────────────────────────
// One step at a time: call a tool, or answer. llm.py runs the tool and calls
// again with the result in `history`, up to AGENT_MAX_STEPS.

class ToolCall {
  tool string @description("Name of the tool to call, exactly as listed")
  arguments map<string, string | int | float | bool | string[] | null> @description("Arguments matching the tool's schema")
}

class FinalAnswer {
  answer string @description("The complete response to the request")
}

function NextStep(instructions: string, request: string, tools: string, history: string) -> ToolCall | FinalAnswer {
  client Main
  prompt #"
    {{ _.role("system") }}
    {{ instructions }}

    TOOLS (name, description, and JSON schema of its arguments):
    {{ tools }}

    Call one tool at a time when you need information or an action. Give the
    final answer once you have what you need — never claim a tool result you
    didn't receive.

    {{ ctx.output_format }}

    {{ _.role("user") }}
    {{ request }}

    TOOL CALLS SO FAR:
    {{ history }}
  "#
}

// ── Review ────────────────────────────────────────────────────────────────

class Review {
  verdict "accept" | "revise" | "reject"
  issues string[] @description("Specific problems found; empty when there are none")
  rewrite string @description("Minimal corrected draft when verdict is revise; otherwise empty")
}

function ReviewDraft(instructions: string, request: string, plan: string, tool_trace: string, draft: string) -> Review {
  client Main
  prompt #"
    {{ _.role("system") }}
    {{ instructions }}

    {{ ctx.output_format }}

    {{ _.role("user") }}
    REQUEST:
    {{ request }}

    PLAN:
    {{ plan }}

    TOOL TRACE:
    {{ tool_trace }}

    DRAFT:
    {{ draft }}
  "#
}

// ── Decisions (Jev-like backend; used when decision_backend != none) ──────
// Probability per option, per question: {"question": {"option": p, ...}}.

function Decide(instructions: string, prompt: string) -> map<string, map<string, float>> {
  client Main
  prompt #"
    {{ _.role("system") }}
    {{ instructions }}

    {{ ctx.output_format }}

    {{ _.role("user") }}
    {{ prompt }}
  "#
}
