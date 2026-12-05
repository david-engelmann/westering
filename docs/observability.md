# Observability

This page shows how westering reads the traces an OpenTelemetry stack already records, and how it writes its own findings back as spans that stack can store.

`--format otel` reads an OTLP/JSON trace export, so the stall detectors run over an agent's tool calls without any log of its own. `--output otlp` on detect, import and intervene prints the answer as an OTLP/JSON export request in place of the JSON document, so a stall shows in the same trace view as the calls that make it. Both directions are offline. westering never opens a network connection, and the request it prints is posted by whatever already ships traces, as shown at the end of this page.

## What the otel format reads

A file holds one ExportTraceServiceRequest, the document an OTLP/HTTP exporter posts to `/v1/traces`, or JSON Lines with one request on each line, as the file exporter of the OpenTelemetry Collector writes them. Times and 64 bit integers may be JSON integers or decimal strings, and ids are hex of their length, 32 characters for a trace and 16 for a span. A time written with a fraction or an exponent refuses the file, as the OTLP decoder refuses it, since a double cannot hold a time in nanoseconds exactly. A time below zero or past the largest unsigned 64 bit integer refuses the file too, since OTLP holds every time in a fixed64, and negative zero reads as zero. An id of any other form reads as no id.

A span is a tool call under either of two conventions.

| Convention | A tool call is a span whose | Tool | Arguments | Result |
| --- | --- | --- | --- | --- |
| OpenTelemetry GenAI | `gen_ai.operation.name` is `execute_tool` | `gen_ai.tool.name` | `gen_ai.tool.call.arguments` | `gen_ai.tool.call.result` |
| OpenInference | `openinference.span.kind` is `TOOL` | `tool.name` | `input.value` | `output.value` |

A span that carries both marks, as the OpenInference GenAI bridge writes it, is one call. The calls stand in the order they start, whatever order the file holds them in, and a call whose span has status code 2 failed and makes no progress. Arguments written as a map and arguments written as JSON text read alike, and the call text takes the form of every imported call, described on the [import page](import.md). The OpenInference `tool.parameters` attribute holds the tool's definition, not the call's arguments, and is never read as them.

The goal is the task of the earliest span that offers one, the `input.value` of an OpenInference agent or chain span or the text of the first user message in `gen_ai.input.messages`. The tools available are those `gen_ai.tool.definitions` and the OpenInference `llm.tools` attributes declare, or the tools the calls used when no span declares any. The trace id is the trace's own id in lowercase hex.

## Detect a stall in a trace export

The GenAI example under `examples/otel` records one scripted run of seven tool calls, in which `run_tests` runs four times in a row with the same arguments and the same result.

```console
$ ./target/debug/westering detect --trace examples/otel/genai.json --format otel
{
  "detections": [
    {
      "detail": "call pattern of length 1 repeated 3 times with no progress",
      "evidence_span": {
        "end_step": 5,
        "start_step": 3
      },
      "pattern": [
        "run_tests(target=\"parser\")"
      ],
      "shape": "looping",
      "trace_id": "4bf92f3577b34da6a3ce929d0e0e0001"
    }
  ],
  "trace_id": "4bf92f3577b34da6a3ce929d0e0e0001"
}
```

`--format auto` reads a file as otel when it is not a native trace and neither the anthropic nor the openai reader finds a tool call in it, so the OpenInference recording of the same run needs no format named.

```console
$ ./target/debug/westering import --trace examples/otel/openinference.json | head -n 8
{
  "events": [
    {
      "call": "search_files(path=\"src\", pattern=\"parse_header\")",
      "progress": true,
      "step": 0,
      "tool": "search_files"
    },
```

One import reads one trace. A file whose tool calls stand in more than one trace is refused, and so is a file with no tool call under either convention.

```console
$ printf '%s\n' '{"resourceSpans":[{"scopeSpans":[{"spans":[{"traceId":"0af7651916cd43dd8448eb211c80319c","spanId":"00f067aa0ba902b1","name":"execute_tool grep","attributes":[{"key":"gen_ai.operation.name","value":{"stringValue":"execute_tool"}}]},{"traceId":"0af7651916cd43dd8448eb211c80319d","spanId":"00f067aa0ba902b2","name":"execute_tool grep","attributes":[{"key":"gen_ai.operation.name","value":{"stringValue":"execute_tool"}}]}]}]}]}' > target/two_traces.json && ./target/debug/westering import --trace target/two_traces.json --format otel; echo "exit $?"
error: log holds tool calls of 2 traces in the otel format, and one import reads one trace, target/two_traces.json
exit 2
$ ./target/debug/westering detect --trace examples/logs/openai_chat.json --format otel; echo "exit $?"
error: log holds no tool calls in the otel format, examples/logs/openai_chat.json
exit 2
```

## Write a stall back into the trace

With `--output otlp`, detect prints each detection as a span named `stall` and its shape, with status code 2 and the detection's detail as its message. When the input was read under the otel format, every tool span of it carries a trace id and a span id, and some tool span records a start time other than zero, the stall span joins the input's own trace, under the parent of the first call of its evidence, timed from the start of that call to the latest end its evidence records, and linked to every tool span of its evidence. The request holds only the stall spans, so posting it adds them beside the calls the backend already stores.

![A waterfall of the spans of examples/otel/genai.json with the stall looping span detect writes below it, linked to the three run_tests calls it covers](https://raw.githubusercontent.com/david-engelmann/westering/main/docs/media/otel-trace.svg)

```console
$ ./target/debug/westering detect --trace examples/otel/genai.json --format otel --output otlp | sed -n '/"spans"/,$p'
          "spans": [
            {
              "attributes": [
                {
                  "key": "westering.stall.shape",
                  "value": {
                    "stringValue": "looping"
                  }
                },
                {
                  "key": "westering.stall.detail",
                  "value": {
                    "stringValue": "call pattern of length 1 repeated 3 times with no progress"
                  }
                },
                {
                  "key": "westering.stall.start_step",
                  "value": {
                    "intValue": "3"
                  }
                },
                {
                  "key": "westering.stall.end_step",
                  "value": {
                    "intValue": "5"
                  }
                },
                {
                  "key": "westering.stall.pattern",
                  "value": {
                    "arrayValue": {
                      "values": [
                        {
                          "stringValue": "run_tests(target=\"parser\")"
                        }
                      ]
                    }
                  }
                }
              ],
              "endTimeUnixNano": "1767225600210000123",
              "kind": 1,
              "links": [
                {
                  "spanId": "5a00000000000005",
                  "traceId": "4bf92f3577b34da6a3ce929d0e0e0001"
                },
                {
                  "spanId": "5a00000000000006",
                  "traceId": "4bf92f3577b34da6a3ce929d0e0e0001"
                },
                {
                  "spanId": "5a00000000000007",
                  "traceId": "4bf92f3577b34da6a3ce929d0e0e0001"
                }
              ],
              "name": "stall looping",
              "parentSpanId": "5a00000000000001",
              "spanId": "dfe92aeb3bd8fdec",
              "startTimeUnixNano": "1767225600110000123",
              "status": {
                "code": 2,
                "message": "call pattern of length 1 repeated 3 times with no progress"
              },
              "traceId": "4bf92f3577b34da6a3ce929d0e0e0001"
            }
          ]
        }
      ]
    }
  ]
}
```

The request opens with a resource whose `service.name` is westering and whose `service.version` is the crate version, and one scope named westering. `examples/otel/genai_stalls.json` and `examples/otel/openinference_stalls.json` hold the whole requests, and `examples/check.sh` reprints and compares them.

From any other input, the request holds the trace itself as spans, a root span named `invoke_agent` and one `execute_tool` span per event, with each stall span under the root. westering keeps no clock, so where the input records no times the span of step N runs from N seconds after the epoch to N plus one. The ids are FNV-1a digests of the trace's id, so the same input always prints the same request.

| Span | Attributes westering writes |
| --- | --- |
| Root `invoke_agent` | `gen_ai.operation.name`, `westering.trace_id`, `westering.goal`, `westering.tools_available` |
| Each call, `execute_tool` and the tool | `gen_ai.operation.name`, `gen_ai.tool.name`, `westering.call`, `westering.progress`, `westering.step` |
| Each stall, `stall` and the shape | `westering.stall.shape`, `westering.stall.detail`, `westering.stall.start_step`, `westering.stall.end_step`, `westering.stall.pattern` |
| Each rescue, `rescue` and the rung | `westering.rescue.rung`, `westering.rescue.at_step`, `westering.rescue.message`, `westering.rescue.shape`, and `westering.rescue.severity` and `westering.rescue.recovery` when a judgment was recorded |

The otel reader takes the `westering.*` attributes back, so a trace westering wrote reads back as the trace it was written from, and detect finds the same stall in it.

```console
$ ./target/debug/westering import --trace examples/looping_trace.json --output otlp > target/looping_otlp.json && ./target/debug/westering detect --trace target/looping_otlp.json --format otel
{
  "detections": [
    {
      "detail": "call pattern of length 1 repeated 4 times with no progress",
      "evidence_span": {
        "end_step": 4,
        "start_step": 1
      },
      "pattern": [
        "grep(pattern=config, path=src)"
      ],
      "shape": "looping",
      "trace_id": "trace-loop-001"
    }
  ],
  "trace_id": "trace-loop-001"
}
```

## A rescue session as a trace

`intervene --output otlp` prints a scripted session as one trace. The root span names the scenario and carries its outcome and the rung that cleared the stall, each event is a tool span, each detection a stall span, and each intervention a span named `rescue` and its rung, timed over the event at its step. The spans stand in the order they start.

```console
$ ./target/debug/westering intervene --scenario loop-clears-on-nudge --output otlp | grep -o '"name": "[^"]*"'
"name": "westering"
"name": "invoke_agent loop-clears-on-nudge"
"name": "execute_tool grep"
"name": "stall looping"
"name": "execute_tool grep"
"name": "execute_tool grep"
"name": "rescue nudge"
"name": "execute_tool read"
"name": "execute_tool test"
"name": "execute_tool finish"
```

The first name is the scope's, and the rest are the spans in the order they start. With `--fixtures`, each rescue span also carries the severity and recovery judgments the [judgment fixtures](judgment-fixtures.md) record for its rung.

## Send the request to a collector

The request is the body an OTLP/HTTP exporter posts, so any collector or backend that takes OTLP/HTTP JSON on `/v1/traces` accepts it as printed. With a collector listening on its default HTTP port on the same machine, this posts the stall of the GenAI example.

```sh
./target/debug/westering detect --trace examples/otel/genai.json --format otel --output otlp \
  | curl --fail --silent --show-error -X POST http://localhost:4318/v1/traces \
      -H 'Content-Type: application/json' --data-binary @-
```

A recorded export of real agent runs belongs outside this repository, as the [contributing guide](https://github.com/david-engelmann/westering/blob/main/CONTRIBUTING.md) asks.
