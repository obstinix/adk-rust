"""Serves a model-free ADK Python agent over A2A, for interop tests.

    pip install "google-adk[a2a]" uvicorn
    python tests/interop/python_adk_server.py 8765
    ADKIT_PYTHON_A2A_URL=http://localhost:8765 cargo test --features a2a,testing --test a2a_interop -- --ignored

The agent records each message it receives, replies with a tool call, the
tool's result and a text that echoes the message and counts the turns.
"""

import sys

import uvicorn
from google.adk.a2a.utils.agent_to_a2a import to_a2a
from google.adk.agents import BaseAgent
from google.adk.events import Event
from google.genai import types


class EchoAgent(BaseAgent):
    async def _run_async_impl(self, ctx):
        text = "".join(p.text or "" for p in (ctx.user_content.parts or []))
        turns = sum(1 for e in ctx.session.events if e.author == "user")
        call = types.FunctionCall(id="call-1", name="lookup", args={"query": text})
        yield Event(author=self.name, invocation_id=ctx.invocation_id,
                    content=types.Content(role="model", parts=[types.Part(function_call=call)]))
        response = types.FunctionResponse(id="call-1", name="lookup", response={"found": True})
        yield Event(author=self.name, invocation_id=ctx.invocation_id,
                    content=types.Content(role="user", parts=[types.Part(function_response=response)]))
        yield Event(author=self.name, invocation_id=ctx.invocation_id,
                    content=types.Content(role="model",
                                          parts=[types.Part(text=f"echo #{turns}: {text}")]))


port = int(sys.argv[1]) if len(sys.argv) > 1 else 8765
app = to_a2a(EchoAgent(name="echo", description="Echoes messages."), port=port)
uvicorn.run(app, host="127.0.0.1", port=port, log_level="warning")
