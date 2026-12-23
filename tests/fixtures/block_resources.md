```svg
<svg viewBox="0 0 20 10"><image href="file:///tmp/pic.png"/></svg>
```

```svg
<svg viewBox="0 0 20 10"><style>@import "https://example.org";</style></svg>
```

```svg
<svg viewBox="0 0 20 10"><script>bad()</script></svg>
```

```d2
a.icon: https://example.org/x.png
```

```d2
...@file.d2
```

```graphviz
digraph { a[image="https://example.org/image.png"] }
```

```mermaid
flowchart LR
 A@{ img: "https://example.org/pic.png" } --> B
```

```vega-lite
{"data":{"url":"https://example.org/data.json"},"mark":"point"}
```

```vega
{"data":[{"url":"file:///tmp/data"}]}
```

```plantuml
!includeurl https://example.org/a.puml
Alice -> Bob
```
