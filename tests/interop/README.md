# A2A interoperability with ADK Python

`tests/a2a_interop.rs` checks that adkit's A2A server and client work with
Google's ADK Python (verified with `google-adk` 2.17.1 and `a2a-sdk` 1.4.1,
A2A protocol 1.0). Both tests are `#[ignore]`d because they need Python; CI
runs them in the `a2a-interop` job.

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
