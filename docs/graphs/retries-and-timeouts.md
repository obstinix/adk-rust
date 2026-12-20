# Retries and timeouts

## Retries

A node with a `RetryPolicy` runs again with the same input when it fails:

```rust
--8<-- "tests/snippets/graphs.rs:retry"
```

The delay before retry *n* is `initial_delay × backoff_factor^(n-1)`, capped
at `max_delay`, then moved randomly by up to `jitter` of itself. The
defaults match ADK: 5 attempts, 1 second, 60 second cap, factor 2, jitter
1.0.

- `NodeContext::attempt()` tells a node which attempt it is (1, 2, ...).
- Every error is retried except `Error::Workflow`, which reports a broken
  graph rule that a rerun would break again. `retry_if` changes that:

  ```rust
  RetryPolicy::new().retry_if(|e| matches!(e, adkit::Error::Timeout(_)))
  ```

- Events from a failed attempt have already been stored and stay in the
  history.

## Timeouts

`.timeout(node, duration)` fails an activation that runs longer than
`duration` with `Error::Timeout`. Combined with a retry policy, the timed-out
activation is retried.

## Timers

Delays and timeouts use the platform clock's `sleep`. Its default needs no
async runtime: one shared timer thread serves the whole process. Supply your
own `Clock` to use your runtime's timer.
