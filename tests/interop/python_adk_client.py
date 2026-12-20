"""Calls an adkit agent served over A2A with ADK Python's RemoteA2aAgent.

    cargo test --features a2a,testing --test a2a_interop adk_python_client -- --ignored &
    python tests/interop/python_adk_client.py http://127.0.0.1:8766

Exits with status 0 when the reply, the tool call and the tool result arrive.
"""

import asyncio
import sys

from google.adk.agents.remote_a2a_agent import RemoteA2aAgent
from google.adk.runners import InMemoryRunner
from google.genai import types


async def main(url):
    agent = RemoteA2aAgent(name="weather", agent_card=f"{url}/.well-known/agent-card.json")
    runner = InMemoryRunner(agent=agent, app_name="py_client")
    session = await runner.session_service.create_session(app_name="py_client", user_id="u")
    message = types.Content(role="user", parts=[types.Part(text="Weather in Paris?")])
    texts, calls, responses = [], [], []
    async for event in runner.run_async(user_id="u", session_id=session.id, new_message=message):
        for part in (event.content.parts if event.content else []) or []:
            if part.text and not part.thought:
                texts.append(part.text)
            if part.function_call:
                calls.append(part.function_call.name)
            if part.function_response:
                responses.append(part.function_response.response)
        print(event.model_dump_json(exclude_none=True)[:300])
    assert "It is clear in Paris." in texts, texts
    assert calls == ["get_weather"], calls
    assert responses and responses[0].get("sky") == "clear", responses
    print("OK")


asyncio.run(main(sys.argv[1] if len(sys.argv) > 1 else "http://127.0.0.1:8766"))
