Scaffold a new tool for the agent.

Tools live under `src/<agent>/tools/` and are auto-discovered by
`discover_tools()` in `tools/__init__.py`. Any public function with a docstring,
defined in that module, becomes a tool. Its signature is the tool's schema:
every parameter needs a type hint, and the model's arguments are validated
against it before the call.

Steps:

1. Create a new file: `src/<agent>/tools/<tool_name>.py`.

2. Implement the tool as a plain function returning a `ToolResult`:
   ```python
   from typing import Annotated

   from pydantic import Field

   from . import ToolResult


   def my_tool(
       table: Annotated[str, Field(description="Fully qualified table name")],
       limit: int = 10,
   ) -> ToolResult:
       """One-line description — this becomes the tool's spec for the model."""
       try:
           rows = do_work(table, limit)
           return ToolResult(success=True, data=rows)
       except Exception as e:
           return ToolResult(success=False, data=None, error=str(e))
   ```

   Exceptions that escape a tool are also caught and returned to the model as
   errors, but an explicit `ToolResult` error message is more useful to it.

3. Write at least one test in `tests/test_<tool_name>.py` covering the happy
   path and one failure mode.

4. Add an eval case in `evals/cases/` that exercises the new tool end-to-end
   through the agent (not just the function in isolation).

5. Run `/test` and `/eval` to verify nothing regressed.

Do not register the tool manually — discovery is automatic. Do not add tools
that require side-effects in their docstring (e.g. "always call this first")
— that belongs in `prompts/system.md`.
