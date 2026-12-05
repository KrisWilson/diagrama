//! Compact DSL reference printed by `diagrama spec` (~500 tokens).
//! Designed to be pasted into an AI system prompt.

pub fn spec_text() -> String {
    r##"# diagrama — DSL reference (v1)

One statement per line. `#` or `//` comments. IDs: [A-Za-z_][A-Za-z0-9_]*.
Shapes follow the classic schemat blokowy: term/io/process/decision/connector + architecture shapes.

## Statements

title "My diagram"                 # optional heading
direction TB|LR                    # top-to-bottom (default) or left-to-right
theme light|dark                   # default light

<id> = term("START")               # stadium: start/end
<id> = io("input a, b")            # parallelogram: input/output
<id> = process("P = a*a")          # rectangle: operation
<id> = decision("a = 0?")          # diamond: condition
<id> = connector("1")              # circle: on-page connector
<id> = db("Postgres")              # cylinder: database
<id> = service("auth-api")         # rounded rect: service/component
<id> = cloud("Browser")            # cloud: external actor

# optional styling args (after the label):
<id> = process("x", fill="#ffe9a8", stroke="#8a5a00")

<id> -> <id>                       # solid arrow
<id> -> <id> "tak"                 # arrow with label
<id> --> <id> "async"              # dashed arrow

group "Backend" { api db }         # dashed container around nodes

## Example

title "Decyzja"
direction TB
s = term("START")
i = io("Wprowadz(a)")
p = process("P = a*a")
d = decision("czy a = 0?")
k = term("KONIEC")
s -> i
i -> p
p -> d
d -> k "nie"
d -> p "tak"

## Rules for agents

- Deterministic layout: same script -> byte-identical SVG. Iterate freely.
- Keep one decision per edge pair labeled ("tak"/"nie"); decisions need >=2 outgoing edges.
- No node is orphaned; every node should be reachable from a term/start.
- Use `diagrama eval --json` to inspect positions/diagnostics without rendering.
"##
    .to_string()
}