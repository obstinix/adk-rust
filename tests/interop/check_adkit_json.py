"""Loads the JSON adkit writes (tests/adk_python_compat.rs) with ADK
Python's own models, and checks that nothing is lost on the way.

    ADKIT_COMPAT_DIR=/tmp/adkit-json cargo test --features eval,testing \
        --test adk_python_compat -- --ignored
    python tests/interop/check_adkit_json.py /tmp/adkit-json
"""

import pathlib
import sys

from google.adk.evaluation.eval_set import EvalSet
from google.adk.sessions import Session
from google.adk.tools.tool_confirmation import ToolConfirmation

root = pathlib.Path(sys.argv[1])


def load(name, model):
    return model.model_validate_json((root / name).read_text(encoding="utf-8"))


llm = load("llm_session.json", Session)
assert llm.app_name == "app" and llm.user_id == "u", (llm.app_name, llm.user_id)
calls = [p.function_call for e in llm.events for p in (e.content.parts if e.content else []) if p.function_call]
results = [p.function_response for e in llm.events for p in (e.content.parts if e.content else []) if p.function_response]
assert [c.name for c in calls] == ["get_weather"], calls
assert calls[0].args == {"city": "Paris"}, calls[0].args
assert results[0].response == {"temp_c": 21}, results[0].response
assert llm.events[-1].content.parts[0].text == "It is 21 °C in Paris.", llm.events[-1]
assert llm.state["last_reply"] == "It is 21 °C in Paris.", llm.state
assert any(e.actions.state_delta.get("last_reply") for e in llm.events)

confirmed = load("confirmation_session.json", Session)
parts = [(e, p) for e in confirmed.events for p in (e.content.parts if e.content else [])]
[(asked, question)] = [(e, p.function_call) for e, p in parts if p.function_call and p.function_call.name == "adk_request_confirmation"]
assert question.id in asked.long_running_tool_ids, asked
assert question.args["originalFunctionCall"]["name"] == "pay", question.args
assert not ToolConfirmation.model_validate(question.args["toolConfirmation"]).confirmed
[requested] = [e.actions.requested_tool_confirmations for e in confirmed.events if e.actions.requested_tool_confirmations]
assert list(requested) == [question.args["originalFunctionCall"]["id"]], requested
[answer] = [p.function_response for _, p in parts if p.function_response and p.function_response.id == question.id]
assert ToolConfirmation.model_validate(answer.response).confirmed, answer
assert any(p.function_response and p.function_response.response == {"paid": True} for _, p in parts)

graph = load("graph_session.json", Session)
routed = [e for e in graph.events if e.actions.route]
assert len(routed) == 1 and routed[0].actions.route == ["large"], routed
assert routed[0].output == {"amount": 250}, routed[0].output
assert routed[0].node_info.path == "expenses/check", routed[0].node_info
assert any(e.content and e.content.parts[0].text == "Needs approval." for e in graph.events)

evalset = load("evalset.json", EvalSet)
invocation = evalset.eval_cases[0].conversation[0]
assert [t.name for t in invocation.intermediate_data.tool_uses] == ["get_weather"], invocation
assert invocation.final_response.parts[0].text == "It is 21 °C in Paris.", invocation

print(f"OK: {len(llm.events)} + {len(confirmed.events)} + {len(graph.events)} events, 1 eval case read by ADK Python")
