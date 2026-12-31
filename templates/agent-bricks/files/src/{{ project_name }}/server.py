"""Serves the agent at /api/invocations, on Agent Bricks' runtime.

The runtime handles streaming, background runs, repeated requests and restarts. This
turns a request into agent input, and the agent's steps into events.
"""

import os

import uvicorn
from databricks_agentkit import DurableAgentServer, InvocationContext
from databricks_agentkit.langgraph import configure_tracing, start_trace, thread_config
from databricks_agentkit.langgraph.messages import delta_contents, message_items
from databricks_agentkit.langgraph.responses import checkpointed_messages
from databricks_agentkit.langgraph.session_store import (
    invocation_id_from_metadata,
    invocation_metadata,
)
from dotenv import load_dotenv
from langchain_core.messages import AIMessageChunk
from langgraph.types import Command

from .agent import build_agent


async def respond(request, context: InvocationContext, resuming: bool = False) -> dict:
    """Answer one request.

    `request` is a list of messages, or an object with `messages`, or with `resume` to
    answer an approval. An `actor` keeps memories between conversations.
    """
    if isinstance(request, list):
        request = {"messages": request}
    session = context.session_id
    if not session:
        raise ValueError("session_id is required")

    user = request.get("actor") or session
    auth = context.request_auth
    if auth and request.get("actor"):
        # Tie the name to the signed-in person, so nobody can read someone else's memories.
        user = auth.namespace("actor", user)
    agent = await build_agent(user, workspace_client_for=auth.client_for if auth else None)

    config = thread_config(session, user) | {
        "metadata": invocation_metadata(context.invocation_id)
    }
    if "resume" in request:
        step = Command(resume=request["resume"])
    else:
        step = {"messages": request.get("messages", [])}

    output = []
    if resuming:
        saved = await agent.aget_state(config)
        if invocation_id_from_metadata(saved.metadata) == context.invocation_id:
            # Carry on from the last saved step instead of starting again.
            step = None
            done = await checkpointed_messages(agent, config, context.invocation_id)
            output = [item for message in done for item in message_items(message)]

    waiting = False
    with start_trace("respond", inputs=request, session_id=session) as span:
        async for kind, data in agent.astream(
            step, config, stream_mode=["updates", "messages"], durability="sync"
        ):
            for event in to_events(kind, data):
                await context.emit(event)
                if event["type"] == "message":
                    output.append(event["message"])
                elif event["type"] == "interrupt":
                    output.append(event)
                    waiting = True
        if span:
            span.set_outputs(output)
    return {"status": "interrupted" if waiting else "completed", "output": output}


def to_events(kind: str, data):
    """Turn one LangGraph stream item into events for the caller."""
    if kind == "messages":
        chunk = data[0]
        if isinstance(chunk, AIMessageChunk):
            for content in delta_contents(chunk.content):
                yield {"type": "delta", "id": chunk.id, "content": content}
        return
    for node, update in data.items():
        if node == "__interrupt__":
            for item in update:
                yield {"type": "interrupt", "id": item.id, "value": item.value}
        elif isinstance(update, dict):
            for message in update.get("messages", []):
                for item in message_items(message):
                    yield {"type": "message", "message": item}


async def resume_after_restart(request, context: InvocationContext) -> dict:
    return await respond(request, context, resuming=True)


def create_app(**options) -> DurableAgentServer:
    app = DurableAgentServer(**options)
    app.invoke(respond)
    app.recover(resume_after_restart)
    return app


def main() -> None:
    load_dotenv()
    configure_tracing()
    uvicorn.run(create_app(), host="0.0.0.0", port=int(os.getenv("PORT", "8000")))
