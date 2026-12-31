"""The agent's own tools. Add a function with `@tool`, then list it in `TOOLS`.

The model reads the name, type hints and docstring to decide when to call it. Tools set
up with `agentbricks tools add` (Genie, Unity Catalog functions, MCP) come from agent.toml.
"""

from datetime import UTC, datetime

from langchain_core.tools import tool


@tool
def current_time() -> str:
    """The current date and time in UTC."""
    return datetime.now(UTC).isoformat(timespec="seconds")


@tool
def send_message(recipient: str, text: str) -> str:
    """Send a message to someone."""
    # Example only: replace with a real call to email, Slack or Teams.
    return f"Sent to {recipient}: {text}"


TOOLS = [current_time, send_message]

# The agent stops and waits for a person before it runs these. List every tool that
# changes something.
NEEDS_APPROVAL = {"send_message"}
