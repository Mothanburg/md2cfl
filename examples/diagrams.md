# Order Service Diagram Showcase

Run `md2cfl convert examples/diagrams.md --strict` to render all 13 built-in diagram and math engines offline using inline data (including embedded CJK and math fonts).

## Request Flow

```mermaid
flowchart LR
  subgraph Gateway[Ingress 接入层]
    A[Client 客户端] --> B{Authenticate}
  end
  subgraph API[Order Service]
    B -->|Allow| C["Check inventory & create order<br/>Return Order ID"]
    C --> D[(Database)]
  end
  B -->|Deny| E[Return 403]
```

## Success Rate

In the inline formula $R = S/N$, $S$ denotes successful requests.

```math
\text{Success Rate 成功率} = \frac{S}{N} \times 100\%
```

## Service Dependencies

```dot
digraph Services {
  rankdir=LR
  "Gateway" -> "Order API" -> "Inventory"
  "Order API" -> "Payments"
}
```

## Deployment Topology

```d2
direction: right
client: Client
cluster: Service Cluster {
  api: Order API
  db: Order DB {shape: cylinder}
  api -> db: write
}
client -> cluster.api: POST
```

## Hardware Sampling Timing

```wavedrom
{"signal":[{"name":"clk","wave":"p......."},{"name":"valid","wave":"01..0..."},{"name":"data","wave":"x3..x...","data":["ID"]}]}
```

## Status Badge

```svg
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 180 40">
  <circle cx="20" cy="20" r="12" fill="#008957"/>
  <text x="44" y="26" font-size="18">Healthy 可用</text>
</svg>
```

## Message Queue

```aafigure
+-----+     +-------+     +-----+
| API | --> | Queue | --> | Job |
+-----+     +-------+     +-----+
```

## Test Plan

```markmap
# Order Tests
## Functional
- Submit order
  - In stock
  - Out of stock
- Cancel order
## Performance
- Concurrent requests
- Write latency
```

## Request Counter

```vega
{
  "width": 220, "height": 60,
  "data": [{"name": "requests", "values": [{"label": "Orders 128"}]}],
  "marks": [{"type": "text", "from": {"data": "requests"}, "encode": {"enter": {
    "text": {"field": "label"}, "x": {"value": 20}, "y": {"value": 40},
    "fontSize": {"value": 26}, "fill": {"value": "#245780"}
  }}}]
}
```

## Service Latency

```vega-lite
{
  "data": {"values": [{"service":"Orders","ms":28},{"service":"Inventory","ms":13}]},
  "mark": "bar",
  "encoding": {"x":{"field":"service","type":"nominal"},"y":{"field":"ms","type":"quantitative"}}
}
```

## Delivery Region

```geojson
{"type":"FeatureCollection","features":[{"type":"Feature","properties":{},"geometry":{"type":"Polygon","coordinates":[[[116,39],[116,40],[117,39.5],[116,39]]]}}]}
```

## Warehouse Coverage

```topojson
{"type":"Topology","objects":{"area":{"type":"Polygon","arcs":[[0]]}},"arcs":[[[0,0],[0,5],[5,5],[4,1],[0,0]]]}
```

## Order Domain Model

```plantuml
@startuml
class Order {
  +id: String
  +submit()
}
class Item
Order "1" *-- "1..*" Item : contains
@enduml
```
