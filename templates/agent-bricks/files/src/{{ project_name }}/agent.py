"""The agent: its model, instructions and tools. It knows nothing about HTTP."""

import asyncio
import os
import sys
import uuid
from pathlib import Path

from databricks_agentkit import workspace_client, workspace_headers
from databricks_agentkit.langgraph import (
    checkpointer,
    genie_tools,
    mcp_tools,
    memory_tools,
    thread_config,
)
from databricks_agentkit.langgraph.messages import gateway_messages
from databricks_agentkit.runtime.tool_manifest import resolve_model_service
from databricks_langchain import ChatDatabricks
from dotenv import load_dotenv
from langchain.agents import create_agent
from langchain.agents.middleware import HumanInTheLoopMiddleware, wrap_model_call

from .tools import NEEDS_APPROVAL, TOOLS

INSTRUCTIONS = (Path(__file__).parent / "system.md").read_text()
DEFAULT_MODEL = "system.ai.claude-sonnet-5-5"


def chat_model():
    """The model, called through the workspace's AI Gateway."""
    name = resolve_model_service() or os.getenv("AGENT_MODEL") or DEFAULT_MODEL
    return ChatDatabricks(endpoint=name, workspace_client=workspace_client(), use_ai_gateway=True)


@wrap_model_call
async def prepare_request(request, handler):
    """Keep the model's reasoning between turns, and send the call to the right workspace."""
    settings = dict(request.model_settings)
    if headers := workspace_headers():
        settings["extra_headers"] = headers
    messages = gateway_messages(request.messages)
    return await handler(request.override(messages=messages, model_settings=settings))


async def build_agent(user: str, workspace_client_for=None):
    """Build the agent for one request.

    `user` decides whose memories it can see. `workspace_client_for` gives tools the
    permissions of the person asking, so never reuse an agent for someone else.
    """
    return create_agent(
        model=chat_model(),
        system_prompt=INSTRUCTIONS,
        tools=[
            *TOOLS,
            *memory_tools(user),
            *genie_tools(workspace_client_for=workspace_client_for),
            *await mcp_tools(workspace_client_for=workspace_client_for),
        ],
        middleware=[
            prepare_request,
            HumanInTheLoopMiddleware(interrupt_on=dict.fromkeys(NEEDS_APPROVAL, True)),
        ],
        checkpointer=checkpointer(),
    )


async def ask(question: str) -> str:
    """Ask one question in a new conversation."""
    session = str(uuid.uuid4())
    agent = await build_agent(user=session)
    result = await agent.ainvoke(
        {"messages": [{"role": "user", "content": question}]}, thread_config(session)
    )
    if waiting := result.get("__interrupt__"):
        actions = waiting[0].value["action_requests"]
        return "Waiting for approval: " + ", ".join(f"{a['name']}({a['args']})" for a in actions)
    return result["messages"][-1].text


def main() -> None:
    load_dotenv()
    if len(sys.argv) != 2:
        sys.exit('Usage: uv run ask "your question"')
    print(asyncio.run(ask(sys.argv[1])))
