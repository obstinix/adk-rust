"""Regenerates the python_*.json event fixtures with ADK Python itself.

    python -m venv .venv && .venv/bin/pip install "google-adk==2.17.1"
    .venv/bin/python tests/fixtures/gen_event_fixtures.py   # from the repo root

Events are written as ADK stores them:
`Event.model_dump(mode="json", by_alias=True, exclude_none=True)`.
"""

import json

from google.adk.events import Event, EventActions
from google.adk.events.event import NodeInfo
from google.genai import types


def write(name, event):
    data = event.model_dump(mode="json", by_alias=True, exclude_none=True)
    with open(f"tests/fixtures/{name}", "w", encoding="utf-8") as f:
        json.dump(data, f, indent=2, sort_keys=True)
        f.write("\n")


model_call = Event(
    id="0b2c5f8e-2f43-4e2a-9d0c-1f6e1d2c3b4a",
    invocation_id="e-8d1f0b6a",
    author="weather_agent",
    timestamp=1766230000.123456,
    model_version="gemini-2.5-flash",
    finish_reason=types.FinishReason.STOP,
    usage_metadata=types.GenerateContentResponseUsageMetadata(
        prompt_token_count=42, candidates_token_count=7, total_token_count=49
    ),
    content=types.Content(
        role="model",
        parts=[
            types.Part(
                function_call=types.FunctionCall(
                    id="adk-6f1c2a", name="get_weather", args={"city": "Paris"}
                ),
                thought_signature=b"signature",
            )
        ],
    ),
)

tool_response = Event(
    id="7a9e1d2c-0000-4000-8000-000000000001",
    invocation_id="e-8d1f0b6a",
    author="weather_agent",
    timestamp=1766230001.5,
    branch="root.weather_agent",
    long_running_tool_ids={"adk-6f1c2a"},
    content=types.Content(
        role="user",
        parts=[
            types.Part(
                function_response=types.FunctionResponse(
                    id="adk-6f1c2a",
                    name="get_weather",
                    response={"temp_c": 21, "conditions": "sunny"},
                )
            )
        ],
    ),
    actions=EventActions(
        skip_summarization=True,
        state_delta={"last_city": "Paris", "user:units": "metric", "app:requests": 12},
        artifact_delta={"report.txt": 2},
        transfer_to_agent="summarizer",
        escalate=False,
    ),
)

graph_node = Event(
    id="3c1d7e00-0000-4000-8000-000000000002",
    invocation_id="e-8d1f0b6a",
    author="expenses",
    timestamp=1766230002.25,
    output={"amount": 250},
    node_info=NodeInfo(path="expenses/check"),
    actions=EventActions(route=["large", 7, True]),
)

write("python_model_function_call.json", model_call)
write("python_graph_node_output.json", graph_node)
write("python_tool_response_with_state.json", tool_response)
