# Interoperability with ADK Python

These checks run against Google's ADK Python (`google-adk` 2.17.1,
`a2a-sdk` 1.4.1, A2A protocol 1.0). They need Python, so the Rust side is
`#[ignore]`d and CI runs them in the `adk-python` job.

- `tests/a2a_interop.rs`: adkit's A2A server and client against ADK Python's,
  in both directions.
- `tests/adk_python_compat.rs` with `check_adkit_json.py`: sessions, events
  (including graph routes and outputs) and an eval set written by adkit,
  loaded with ADK Python's own models. The other direction, ADK Python's JSON
  read by adkit, is `tests/event_json.rs` with fixtures written by ADK Python.

```sh
ADKIT_COMPAT_DIR=/tmp/adkit-json \
  cargo test --features eval,testing --test adk_python_compat -- --ignored
.venv/bin/python tests/interop/check_adkit_json.py /tmp/adkit-json
```

```sh
python -m venv .venv && .venv/bin/pip install "google-adk[a2a]==2.17.1" uvicorn

# Rust client -> ADK Python server
.venv/bin/python tests/interop/python_adk_server.py 8765 &
ADKIT_PYTHON_A2A_URL=http://127.0.0.1:8765 \
  cargo test --features a2a,testing --test a2a_interop rust_client -- --ignored

# ADK Python client -> Rust server (the test serves on port 8766 until called)
cargo test --features a2a,testing --test a2a_interop adk_python_client -- --ignored &
.venv/bin/python tests/interop/python_adk_client.py http://127.0.0.1:8766
```

The Python agents use no model, so no API key is needed.
