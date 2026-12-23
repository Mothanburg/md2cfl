# Service Architecture & Request Flow

Run `md2cfl convert examples/example.md --strict` to generate this page and 6 attachments completely offline.

This page describes the **Query Service** *caching strategy*. Clients call `GET /items`; the ~~legacy endpoint~~ has been retired.

## Components

![Topology](images/topology.png)

[Download topology](images/topology.png) · [Jump to Query Steps](#query-steps)

| Component | Responsibility | Notes |
| :--- | :--- | ---: |
| API | **Validates** requests | `id \| name` |
| Cache | Stores query results | [HTTP Docs](https://developer.mozilla.org/en-US/docs/Web/HTTP) |

## Query Steps

1. Receive request
2. Check cache
   - Return immediately on hit
   - Read database on miss
     1. Populate cache
     2. Return result

> Database reads continue working if the cache is unavailable.
> Refill the cache once connectivity recovers.

### Sequence Diagram

```mermaid
sequenceDiagram
    participant C as Client
    participant A as API
    participant D as Database
    C->>A: GET /items
    A->>D: SELECT
    D-->>A: Rows
    A-->>C: 200 OK
```

### Cache Hit Ratio

With $N$ total requests and $H$ cache hits, the hit ratio is:

$$
R = \frac{H}{N} \times 100\%
$$

### Cache Decision

```mermaid
flowchart LR
    A[Request] --> B{Cache hit?}
    B -->|Yes| C[Return]
    B -->|No| D[Query database]
    D --> C
```

---

#### Sample Code

```rust
fn query() -> &'static str {
    // Markdown inside code blocks stays untouched
    "**ok**"
}
```

##### Return Value

```
**ok**
```

###### Remote Image Example

![Rust](https://www.rust-lang.org/logos/rust-logo-128x128.png)
