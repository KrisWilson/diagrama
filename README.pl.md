# diagrama

**Mały silnik diagramów w czystym Ruse, zbudowany z myślą o agentach AI.**
Jeden deklaracyjny DSL na wejściu → deterministyczny układ hierarchiczny → czysty SVG
na wyjściu. Te same trzy powierzchnie, które Forma daje agentom 3D: **CLI, interaktywny
viewer web, serwer MCP**.

![Diagram przepływu żądań HTTP wygenerowany przez diagrama](assets/http_diagram.png)

*Diagram na górze powstaje z 23 linii DSL — pełne źródło poniżej.*

English version: [README.md](README.md)

## Dlaczego diagrama?

- **Zero zależności.** Parser, silnik układu, renderer SVG, JSON, serwer HTTP i MCP
  JSON-RPC — wszystko ręcznie na `std`. Jeden mały, szybki binariak.
- **Determinizm.** Ten sam skrypt → identyczny SVG bajt po bajcie. Agent może
  renderować, porównywać i weryfikować zmiany.
- **AI-first.** `diagrama spec` oddaje całą referencję DSL w ~500 tokenach;
  diagnostyka jest precyzyjna, z numerami linii.
- **Klasyczna polska legenda schematu blokowego 1:1** — start/koniec (stadium),
  wejście/wyjście (rownoleglegram), proces (prostokąt), decyzja (romb z *tak/nie*),
  łącznik (kołeczko) — plus kształty architektoniczne (serwis, baza, chmura, grupy).
- **Czytelne napisy w każdym rendererze.** Krawędzie są rysowane w dwóch przejściach
  (najpierw wszystkie linie, potem poświata + tekst), więc napis nigdy nie jest
  przecinany linią.

## Quickstart

```sh
cargo build --release

# render skryptu do SVG
./target/release/diagrama eval examples/classic.dgm --out schemat.svg

# interaktywny viewer: pan/zoom, klikalne węzły, edytor na żywo
./target/release/diagrama serve --port 8080

# serwer MCP nad stdio dla agentów AI
./target/release/diagrama mcp
```

## Przykład: przepływ żądań serwera HTTP

Diagram na górze opisuje prawdziwy moduł Pythona — `socketserver.ThreadingTCPServer`
z JSON API (`/api/status`, pięć endpointów konfiguracyjnych) i plikami statycznymi.
Skrypt DSL, który go tworzy:

```text
title "HTTP server — obsługa zapytania"
direction TB
start = term("START: zapytanie na :http_port")
srv = service("ThreadTCPServer\n(daemon thread, serve_forever)")
hand = process("Handler: do_GET / do_POST")
api = decision("path zaczyna się od /api?")
static = process("pliki statyczne (root_path)\nprzez super().do_GET()")
endp = decision("endpoint?")
st = io("/api/status\nGET: {status: ok, datetime}\nPOST: 401")
cf = io("/api/{server, reservedIP, arch_file,\narch_folder, specificBoot}")
nf = term("404")
load = process("GET: load_yaml_for_http -> JSON\nPOST: save_config_from_post")
done = io("200 {job: done} lub 500 {job: błąd}")
start -> srv
srv -> hand
hand -> api
api -> static "nie"
api -> endp "tak"
endp -> st "status"
endp -> cf "konfiguracja"
endp -> nf "inny"
cf -> load
load -> done
```

Render:

```sh
./target/release/diagrama eval examples/http_server.dgm --out http_diagram.svg
```

Pozostałe przykłady:

| Przykład | Co pokazuje |
|---|---|
| [`examples/classic.dgm`](examples/classic.dgm) | klasyczny schemat blokowy z powrotem *tak* |
| [`examples/architecture.dgm`](examples/architecture.dgm) | architektura LR: chmura, serwisy, baza, grupa |
| [`examples/docker_compose.dgm`](examples/docker_compose.dgm) | stack Docker Compose: boot server + Zabbix (sieci, wolumeny, porty, healthchecki) |

![classic flowchart](assets/classic.png)
![architecture](assets/architecture.png)
![docker compose](assets/docker_compose.png)

## DSL w 60 sekund

Jedna instrukcja na linię, komentarze `#` lub `//`.

| Kształt | Składnia | Legenda |
|---|---|---|
| `term` | `start = term("START")` | stadium — start/koniec |
| `io` | `u = io("login, hasło")` | rownoleglegram — wejście/wyjście |
| `process` | `p = process("P = a*a")` | prostokąt — operacja |
| `decision` | `d = decision("a = 0?")` | romb — warunek |
| `connector` | `c = connector("1")` | kółko — łącznik na stronie |
| `db` / `service` / `cloud` | `db("Postgres")` | kształty architektoniczne |

- krawędzie: `a -> b "etykieta"`, przerywana: `a --> b`
- opcje: `p = process("x", fill="#ffe9a8", stroke="#8a5a00")`
- `direction TB|LR`, `theme light|dark`, `title "..."`
- grupy: `group "Backend" { auth core }`
- słowa kluczowe i kształty przyjmują też polskie aliasy w parserze

Pełna referencja: **`diagrama spec`** (~500 tokenów — to agent czyta najpierw).

## Jak to działa

```
skrypt DSL ─▶ parse ─▶ layout ─▶ render
             (AST)   (Sugiyama) (stringi SVG)
```

- **parse** — instrukcje linia-po-linii do modelu grafu; błędy mają numery linii.
- **layout** — deterministyczny układ hierarchiczny: DFS dla krawędzi powrotnych,
  warstwy longest-path (Kahn), przejścia barycentrum ograniczające przecięcia,
  miękkie centrowanie, ortogonalne trasy; krawędzie powrotne jadą osobnym kanałem;
  TB/LR bez transpozycji współrzędnych (figury zachowują orientację).
- **render** — czyste budowanie stringów SVG, motywy light/dark; krawędzie w dwóch
  przejściach dla czytelności etykiet; każdy węzeł to `<g data-id data-shape>` z tooltipem.

JSON, serwer HTTP i serwer MCP — ręcznie na `std`, dzięki czemu binariak jest mały
a powierzchnia zależności pusta.

## Serwer MCP

`diagrama mcp` mówi JSON-RPC 2.0 przez stdio i wystawia trzy miniaturowe narzędzia:

| Narzędzie | Zwraca |
|---|---|
| `eval {script, format?}` | SVG (domyślnie) lub JSON grafu + diagnostyka |
| `inspect {script}` | statystyki struktury + diagnostyka, bez SVG |
| `spec {}` | kompaktowa referencja DSL |

Konfiguracja dla klienta MCP:

```json
{
  "mcpServers": {
    "diagrama": {
      "command": "/ścieżka/do/target/release/diagrama",
      "args": ["mcp"]
    }
  }
}
```

Typowa pętla agenta: `spec` → pisze skrypt → `eval` → poprawki wg diagnostyki →
`inspect` po pozycje bez renderu.

## Viewer web

`diagrama serve` wkłada viewer (pan/zoom, kliknięcie węzła, edytor z live-renderem
pod Ctrl+Enter) i wystawia API:

- `GET /api/spec` — referencja DSL,
- `GET /api/state` — bieżący skrypt + SVG + graf JSON + diagnostyka,
- `POST /api/eval {"script": "..."}` — render na żądanie.

## Struktura projektu

```
src/
  parse.rs    DSL -> model grafu
  graph.rs    model, lint, wykrywanie cykli
  layout.rs   deterministyczny układ hierarchiczny
  render.rs   model -> SVG + projekcja JSON
  json.rs     własny JSON (parse + serializacja)
  codegen.rs  kod Rust -> diagram (deps / calls / flow)
  serve.rs    serwer HTTP + viewer (include_str!)
  mcp.rs      MCP nad stdio
  spec.rs     kompaktowa referencja DSL
tests/        11 testów integracyjnych
examples/     classic / architecture / http_server
viewer/       interaktywny viewer
assets/       wyrenderowane podglądy
```

`codegen` to bonus dla agentów: `diagrama codegen DIR --mode deps|calls|flow` zamienia
kod Rust w diagram (zależności modułów, graf wywołań albo przepływ sterowania funkcji
z rombami *tak/nie*).

## Testy

```sh
cargo test
```

11 testów integracyjnych: roundtrip JSON, parser, determinizm renderu, poprawność
SVG, raportowanie cykli, ścieżki błędów, codegen, rozmiar spec.

## Licencja

MIT — [LICENSE](LICENSE).