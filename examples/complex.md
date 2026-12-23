<a id="top"></a>

# 双地域订单系统故障演练与恢复手册

**场景**　周五晚高峰，东区写入延迟从 35 ms 升至 820 ms。支付回调仍在到达，库存只剩 13 件。值班同学必须在不重复扣款的前提下切换写入地域，再把两个地域的流水合并。本文中的流水号、地理坐标和时间均为演练数据。

<nav aria-label="演练目录">
<ol>
<li><a href="#现场"><strong>一、现场</strong>与证据</a></li>
<li><a href="#%E6%8E%A5%E7%AE%A1">二、接管与租约</a></li>
<li><a href="#data-v2">三、数据契约</a>
  <ul><li><a href="#消息顺序">事件序列</a></li><li><a href="#核对表-1">第二轮核对</a></li></ul>
</li>
<li><a href="#roll&amp;back">四、恢复与回切</a></li>
</ol>
</nav>

[路径 A][走读] · [路径 B](#核对表) · [算法](#一致性预算) · <a href="#北仓%20A">北仓 A</a> · [工单模板](#工单模板) · [跳到最后的决议](#结论)

> [!IMPORTANT]
> 先确认账本的写入权，再决定是否重放。读副本可以落后，写租约不能同时有效。[^租约]
>
> - 只有一把租约，且签发序号必须递增。
> - 如果序号无法证明，转到 <a href="#人工复核"><em>人工复核</em></a>。
>   1. 冻结相关订单的发货。
>   2. 保留原始响应体和签收凭证。

## 现场

下表的“动作”可以直接跳到操作步骤。观测时间统一为 UTC+8，竖线表示两个条件取其一。

|阶段|采样点|告警表达式|动作|
|:---|:---:|---:|---|
|预警|20:02|`lag \| retries`|<a href="#拓扑"><strong>看入口</strong></a>|
|熔断|20:03|$p_{99}>500$|[停写](#停写)|
|接管|20:05|`epoch = 42`|<a href="#接管">签发租约</a>[^租约]|
|回切|20:30|差额为 0 \| 已隔离|[查验第二轮](#核对表-1)|

### 拓扑

<a href="#现场"><img src="images/topology.png" alt="点击返回现场 &amp; 证据" width="360"></a>

![可下载的原始拓扑图][拓扑原图]

[下载拓扑文件](images/%74opology.png) · <a href="./images/topology.png" title="留档">附件原件</a> · [查看另一个文档](example.md)

<figure id="北仓 A">
  <figcaption>北仓 A 的出库口，绿色表示只读模式可用。</figcaption>
  <img alt="出库口状态" height="18" src="data:image/svg+xml,%3Csvg%20viewBox%3D%270%200%2060%2020%27%3E%3Crect%20width%3D%2760%27%20height%3D%2720%27%20fill%3D%27green%27/%3E%3C/svg%3E">
</figure>

外部状态屏只保留地址。<img src="https://status.example.invalid/panel.png?region=east&amp;shift=2" alt="东区状态屏" width="160">

#### 入口决策

```mermaid
flowchart TB
  subgraph Ingress[公网入口]
    A[订单请求] --> B{已有幂等键}
    B -->|是| C[读取已提交结果]
    B -->|否| D[申请租约]
  end
  subgraph Ledger[账本写入]
    D --> E{签发序号有效}
    E -->|否| F[拒绝并记录审计]
    E -->|是| G[预留库存]
    G --> H{支付确认}
    H -->|成功| I["提交订单<br/>发送出库事件"]
    H -->|超时| J[写入待核对队列]
    J -. 重新查询 .-> H
  end
  C --> K[返回订单号]
  I --> K
```

#### 依赖与降级路径

~~~graphviz
digraph recovery {
  rankdir=LR
  node [shape=box, style=rounded]
  subgraph cluster_east {
    label="东区"
    east [label="原写库"]
    journal [label="事件日志"]
    east -> journal [label="顺序提交"]
  }
  subgraph cluster_west {
    label="西区"
    shadow [label="影子库"]
    audit [label="审计表"]
    shadow -> audit
  }
  journal -> shadow [label="重放"]
  audit -> east [label="核对", style=dashed, constraint=false]
}
~~~

#### 物理部署

```d2
direction: right
edge: 接入网关
east: 东区 {
  primary: 主账本 {shape: cylinder}
  stream: 追加日志
  primary -> stream: 提交
}
west: 西区 {
  verifier: 序号验证
  replica: 影子库 {shape: cylinder}
  verifier -> replica: 追加
}
edge -> east.primary: 正常写入
edge -> west.verifier: 切换后写入
east.stream -> west.verifier: 同步
```

### 停写

3. 确认网关进入维护模式。保留首个失败请求 `req(a[4])` 的跟踪号。

   > [!WARNING]
   > 不要直接把支付响应当成数据库已提交的凭证。
   >
   > ```mermaid
   > sequenceDiagram
   >     participant G as 网关
   >     participant L as 账本
   >     participant P as 支付
   >     G->>L: 预留订单
   >     L->>P: 扣款
   >     alt 回调早于超时
   >         P-->>L: 已扣款
   >         L-->>G: 已落库
   >     else 超时后才有回调
   >         L-->>G: 待核对
   >         P-->>L: 持久化异步回调
   >     end
   > ```

4. 核对网关实例。

   - [x] 东区禁止新写入。
   - [ ] 西区证书已刷新，双人确认后继续。
     - [x] 证书主体与地域一致。
     - [ ] 查询 [签发记录](#接管)。
   - 保留一条普通备注，不计入检查项。

5. 记录最后一个可见的偏移量。

   ```sql
   SELECT region, MAX(seq), COUNT(DISTINCT order_id)
     FROM ledger_events
    WHERE epoch <= 41 AND state <> 'ABORTED'
    GROUP BY region;
   ```

   若两地偏移不一致，使用 [重放窗口](#重放窗口) 限制补偿任务。

## 接管

### 消息顺序

<a name="wire-v1"></a>

时钟沿 3 发起申请，时钟沿 5 收到许可。直到有效位下降，旧主都不得重新开启写入。

```wavedrom
{
  "signal": [
    {"name":"clock","wave":"p........."},
    {"name":"request","wave":"0.1....0.."},
    {"name":"grant","wave":"0...1...0."},
    {"name":"epoch","wave":"x.3.4...x.","data":["41","42"]},
    {"name":"commit","wave":"0....10..."}
  ],
  "head":{"text":"Lease handoff"}
}
```

#### 队列分段

```svgbob
+----------+    +-----------+    +---------+
|  ingest  |--->|  reorder  |--->|  apply  |
+----------+    +-----------+    +---------+
                     |                |
                     v                v
                +-----------+    +---------+
                |   retry   |--->|  audit  |
                +-----------+    +---------+
```

#### 切换状态

```mermaid
stateDiagram-v2
    [*] --> Active
    Active --> Fenced: timeout
    Fenced --> CatchUp: grant
    CatchUp --> Verify: no gap
    Verify --> CatchUp: missing rows
    Verify --> Active: approved
    Fenced --> Manual: epoch conflict
    Manual --> [*]
```

### 一致性预算

正文用 $R = S/N$ 计算成功率。引用块中用另一种定界符校核同一数字 \(R = S/N\)，两处应指向同一图片。[^采样]

> 本窗口内完成数为 $S$，请求总数为 $N$。保留大于号的数学含义。
>
> \[
> R = \frac{S}{N} > 0.995
> \]
>
> 低于阈值立即转向 <a href="#roll&amp;back">恢复步骤</a>。

在两个不相交的分区上进行守恒检查。

\begin{align*}
N &= N_E + N_W \\
S &= S_E + S_W \\
L &= N - S
\end{align*}

$$
P = \begin{pmatrix}
0.97 & 0.03 \\
0.02 & 0.98
\end{pmatrix}
$$

```TeX display
\text{平均排队时间} = \frac{1}{T}\int_0^T q(t)\,dt
```

#### 核对表

|项目|原库|影子库|判据|
|:---|---:|---:|:---|
|余额|12500|12500|$B_E = B_W$|
|已扣款|180|179|[清查差额](#人工复核)|
|在途|0|1|<a href="#wire-v1">对照信号</a>|

<h2 id="data-v2">数据契约与版本演进</h2>

<details id="schema-detail">
<summary>展开查看字段、别名与兼容条件</summary>

字段名严格区分大小写。**旧字段** `id` 与新字段 `event_id` 不可同时缺失。

<table>
<thead><tr><th rowspan="2">字段</th><th colspan="2">约束</th></tr>
<tr><th>接入层</th><th>账本</th></tr></thead>
<tbody>
<tr><td><code>key</code></td><td>A &amp; B</td><td><a href="#data-v2"><b>不可变</b></a></td></tr>
<tr><td>重试</td><td>&lt; 5 次</td><td><ul><li>退避</li><li><a href="#人工复核">转人工</a></li></ul></td></tr>
<tr><td>来源</td><td colspan="2"><img src="images/topology.png" alt="复用拓扑" width="90"></td></tr>
</tbody>
</table>

> [!TIP]
> 用 <kbd>Ctrl</kbd> + <kbd>F</kbd> 查找 `event_id`，再查对应的 [核对表](#核对表)。

</details>

### 领域模型

```plantuml
@startuml
class Order {
  +orderId: String
  +version: Long
  +freeze()
}
class Payment {
  +receipt: String
  +confirmed: Boolean
}
class Shipment
interface Journal {
  +append()
}
Order "1" *-- "0..*" Payment : 扣款
Order "1" o-- "0..1" Shipment : 发货
Order ..> Journal : 写入
@enduml
```

### 重放窗口

1. 从审计日志定位缺口。
2. 对同一分区的事件去重。

   ```MMD nested
   flowchart LR
     A[按序读取] --> B{序号连续}
     B -->|否| C[挂起并请求补齐]
     B -->|是| D[提交游标]
     C --> A
   ```

3. 重新检查所有分区。参见 [完整的**输出样例**][样例]。

#### 核对表

这张表与第一轮同名。应由 <a href="#核对表-1">第二轮链接</a> 直接定位。

|分区|起始|结束|结果|
|---|---:|---:|---|
|A|12001|12008|**8** 条齐全|
|B|923|927|~~4~~ **5** 条，含补录|
|C|500|500|`payload = a \| b`|

### 受影响区域

#### 仓库边界与配送点

```geojson
{
  "type":"FeatureCollection",
  "features":[
    {"type":"Feature","properties":{"name":"东区"},"geometry":{"type":"Polygon","coordinates":[[[120,30],[120,31],[121,31],[121,30],[120,30]]]}},
    {"type":"Feature","properties":{"name":"西区"},"geometry":{"type":"Polygon","coordinates":[[[118,30],[118,31],[119,31],[119,30],[118,30]]]}},
    {"type":"Feature","properties":{"name":"中转点"},"geometry":{"type":"Point","coordinates":[119.5,30.5]}}
  ]
}
```

#### 线路与库区共享边界

```topojson
{
  "type":"Topology",
  "objects":{
    "west":{"type":"Polygon","arcs":[[0,1]]},
    "east":{"type":"Polygon","arcs":[[2,-2]]},
    "depot":{"type":"Point","coordinates":[119.5,30.5]}
  },
  "arcs":[
    [[120,30],[119,30],[119,31],[120,31]],
    [[120,31],[120,30]],
    [[120,30],[121,30],[121,31],[120,31]]
  ]
}
```

### 指标对比

#### 两区延迟与阈值

```vega-lite
{
  "width":410, "height":190,
  "data":{"values":[
    {"t":0,"region":"东区","ms":35},{"t":2,"region":"东区","ms":540},
    {"t":3,"region":"东区","ms":820},{"t":6,"region":"东区","ms":70},
    {"t":0,"region":"西区","ms":24},{"t":2,"region":"西区","ms":34},
    {"t":3,"region":"西区","ms":58},{"t":6,"region":"西区","ms":46}
  ]},
  "layer":[
    {"mark":{"type":"line","point":true},"encoding":{
      "x":{"field":"t","type":"quantitative","title":"经过分钟"},
      "y":{"field":"ms","type":"quantitative","title":"延迟 (ms)"},
      "color":{"field":"region","type":"nominal","title":"地域"}
    }},
    {"mark":{"type":"rule","color":"#ba2828","strokeDash":[6,3]},"encoding":{"y":{"datum":500}}}
  ]
}
```

#### 待核对队列

```vega
{
  "width":360,"height":150,"padding":8,
  "data":[{"name":"events","values":[{"stage":"停写","n":36},{"stage":"接管","n":13},{"stage":"核对","n":1}]}],
  "scales":[
    {"name":"x","type":"band","domain":{"data":"events","field":"stage"},"range":"width","padding":0.3},
    {"name":"y","type":"linear","domain":[0,40],"range":"height"}
  ],
  "axes":[{"orient":"bottom","scale":"x"},{"orient":"left","scale":"y","title":"待核对笔数"}],
  "marks":[
    {"type":"rect","from":{"data":"events"},"encode":{"enter":{
      "x":{"scale":"x","field":"stage"},"width":{"scale":"x","band":1},
      "y":{"scale":"y","field":"n"},"y2":{"scale":"y","value":0},"fill":{"value":"#317a87"}
    }}},
    {"type":"text","from":{"data":"events"},"encode":{"enter":{
      "text":{"field":"n"},"x":{"scale":"x","field":"stage","band":0.5},
      "y":{"scale":"y","field":"n","offset":-4},"align":{"value":"center"}
    }}}
  ]
}
```

<a id="roll&amp;back"></a>

## 恢复与回切

### 人工复核

> [!CAUTION]
> 缺少一条回执时，停止自动回切。先找出晚到的支付通知，再比较订单版本。

<dl>
<dt>晚到回调</dt><dd>保留到达时间和原始发送时间。详见 <a href="#消息顺序">消息顺序</a>。</dd>
<dt>冲突版本</dt><dd>冻结出库并分派给两名复核人。</dd>
</dl>

#### 复核分工

```markmap
# 恢复评审
## 财务
- **扣款**
  - 重复扣款
  - 晚到回调
- 退款
## 仓储
- 已发货
  - 拦截
  - 人工签收
- 待出库
## 平台
- 锁定写入权
- 验证 `epoch`
- 恢复流量
```

#### 进度与审批

```mermaid
gantt
    title 恢复阶段
    dateFormat YYYY-MM-DD
    section 数据
    补齐账本 :done, a, 2026-05-01, 2d
    全量校验 :active, b, after a, 2d
    section 流量
    回切评审 :milestone, c, after b, 0d
    逐步开放 :d, after c, 3d
```

#### 最终状态灯

```svg
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 300 64" width="100%">
  <defs>
    <linearGradient id="safe"><stop stop-color="#074c39"/><stop offset="1" stop-color="#2d8671"/></linearGradient>
    <clipPath id="crop"><rect width="300" height="64" rx="10"/></clipPath>
  </defs>
  <g clip-path="url(#crop)">
    <rect width="300" height="64" fill="url(#safe)"/>
    <path d="M18 32 L30 44 L50 20" fill="none" stroke="white" stroke-width="5"/>
    <text x="70" y="40" fill="white" font-size="21">账本与库存已核对</text>
  </g>
</svg>
```

### 工单模板

下面是工单中被引用的原文。所有围栏和伪链接必须原样留存，尤其是 XML 的结束标记。

`````markdown
### 这里不生成标题
<a href="#never-resolve">伪跳转</a>
![伪图片](never-open.png)
```mermaid
not a diagram
```
$not_math$ \[not_math\]
<line><![CDATA[库存 < 3 & 异常]]></line>
`````

行内日志 ``[链接](#never-resolve) `字符` $x$`` 与 `\(x^2\)` 均属于证据。

    raw <node> & ]]> <img src="never-open.png">
    \begin{align}a & = b\end{align}

<!-- <a id="phantom"></a> ![](never-open.png) -->
<div class="review" style="display:none" onclick="forbiddenEvent()">
  <strong>审计结论可见</strong>，<a href="#top" onfocus="forbiddenFocus()">回到开头</a>。
  <script>forbiddenScript()</script>
  <ac:structured-macro ac:name="untrusted"><p>forbiddenMacro</p></ac:structured-macro>
</div>

### 回切前复查

- [x] 附件和原始流水分别归档。
- [x] 补录窗口有两份独立签名。
- [ ] 观察两个结算周期后关闭演练。[^采样]
- [ ] 审计记录已按 [记录格式](#schema-detail) 复核。

#### 接口兼容

##### 字段归一化

###### 最后一次读回

由复核人再次执行 <a href="#数据契约与版本演进"><strong>契约检查</strong></a>。延迟阈值仍为 $p_{99}>500$。

## 结论

签发序号 42 已收敛。状态仍为 *观察中*。如再次发现重复扣款，按 [停写步骤](#停写) 处理。

[返回目录](#top) · [第一轮核对](#核对表) · [第二轮核对](#核对表-1) · [外部查询][状态查询]

[走读]: #入口决策 "按调用路径阅读"
[样例]: example.md "其他示例作为附件"
[拓扑原图]: images/topology.png "原始拓扑"
[状态查询]: https://example.invalid/report/region(east)?start=20&end=23 "仅作链接"

[^租约]: 切换期间不得复用旧序号。参见 <a href="#wire-v1">握手时序</a>。

    第二次转移写入权时也要经过同样的流程，不能跳过 [签发步骤](#接管)。

[^采样]: 采样期包含两个地区的所有成功请求和重试。重复计数的请求必须归并。

    > 计数以订单为准。参见 [预算](#一致性预算)。
