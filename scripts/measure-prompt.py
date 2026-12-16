"""Exercise the real desktop approval path against a loopback-only model.

Run from the repository root. No raw messages or tool arguments are logged.
The optional tiktoken encoder needs a local o200k_base vocabulary or a first
download. The default only counts characters and uses the standard library.
"""

import argparse
import http.server
import json
import os
from pathlib import Path
import subprocess
import tempfile
import threading

MARK = "MINDS_ROUNDTRIP"
RULE = "MINDS_PROJECT_RULE"
TEST = "commands::session::answers::live::runtime_denial_round_trip"
CONFIG = """providers:
  offline-local:
    api: openai-completions
    baseUrl: http://127.0.0.1:{port}/v1
    apiKey: offline-test-placeholder
    models:
      - id: local-placeholder
        name: Local test only
        input: [text]
        contextWindow: 65536
        maxTokens: 4096
"""


def build_test():
    output = subprocess.run(
        ["cargo", "test", "--locked", "-p", "minds-desktop", "--lib",
         "--no-run", "--message-format=json-render-diagnostics"],
        check=True, stdout=subprocess.PIPE, encoding="utf-8"
    )
    for line in output.stdout.splitlines():
        record = json.loads(line)
        if record.get("executable") and record["target"]["name"] == "minds_desktop_lib":
            return record["executable"]
    raise RuntimeError("Desktop test binary not found")


class Provider(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_POST(self):
        if self.path != "/v1/chat/completions":
            return self.send_error(404)
        req = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        messages = req["messages"]
        if getattr(self.server, "parallel", None) is not None:
            return self.parallel_reply(messages)
        first = MARK in str(messages) and not any(
            msg["role"] in ("assistant", "tool") for msg in messages
        )
        if first:
            system = "\n".join(str(m["content"]) for m in messages
                               if m["role"] in ("system", "developer"))
            payload = json.dumps(
                {"messages": messages, "tools": req.get("tools", [])},
                ensure_ascii=False, separators=(",", ":")
            )
            self.server.samples.append({
                "system": self.server.measure(system),
                "messages+tools": self.server.measure(payload),
                "raw": payload.count(MARK),
                "minds": "Minds ·" in system,
                "project": RULE in system,
                "registered": "minds_" in payload,
            })
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()
        self.chunk({"role": "assistant"})
        if first:
            args = {"path": "probe.txt", "content": "never written", "_i": "test"}
            self.chunk({"tool_calls": [{
                "index": 0, "id": "call_demo", "type": "function",
                "function": {"name": "write", "arguments": json.dumps(args)}
            }]})
            self.chunk({}, "tool_calls")
        else:
            self.chunk({"content": "OK"})
            self.chunk({}, "stop")
        self.wfile.write(b"data: [DONE]\n\n")

    def parallel_reply(self, messages):
        markers = [m for m in ("MINDS_LEFT", "MINDS_RIGHT") if m in str(messages)]
        if len(markers) != 1:
            return self.send_error(400)
        try:
            self.server.parallel.wait(timeout=15)
        except threading.BrokenBarrierError:
            return self.send_error(408)
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()
        self.chunk({"role": "assistant"})
        self.chunk({"content": markers[0]})
        self.chunk({}, "stop")
        self.wfile.write(b"data: [DONE]\n\n")

    def chunk(self, delta, reason=None):
        data = {
            "id": "demo", "object": "chat.completion.chunk", "created": 1234,
            "model": "local-placeholder",
            "choices": [{"index": 0, "delta": delta, "finish_reason": reason}]
        }
        self.wfile.write(("data: " + json.dumps(data) + "\n\n").encode())


def run(executable, omp, home, minds, project, measure, sessions=False):
    agent = home / ".omp" / "agent"
    agent.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, HOME=str(home), USERPROFILE=str(home),
               PI_CODING_AGENT_DIR=str(agent), OMP_AGENT_DIR=str(agent),
               OMP_CONFIG_DIR=str(agent), MINDS_SMOKE_OMP=str(omp))
    env.pop("MINDS_SMOKE_PROJECT", None)
    env.pop("MINDS_SMOKE_BASELINE", None)
    if project:
        env["MINDS_SMOKE_PROJECT"] = "1"
    if not minds:
        env["MINDS_SMOKE_BASELINE"] = "1"
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Provider) as server:
        server.measure = measure
        server.samples = []
        config = CONFIG.format(port=server.server_port)
        if sessions:
            server.parallel = threading.Barrier(2)
            config = config.replace("input: [text]", "reasoning: true\n        input: [text]")
        (agent / "models.yml").write_text(config, encoding="utf-8")
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            if sessions:
                for case in [
                    "commands::session::open::resume::tests::reconnect_keeps_confirmed_thinking_level",
                    "session::tests::parallel::two_engines_run_in_parallel_and_twenty_reopens_release_their_slots",
                ]:
                    check = subprocess.run(
                        [executable, case, "--exact", "--ignored"], env=env,
                        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=180
                    )
                    if check.returncode or b"1 passed" not in check.stdout:
                        raise RuntimeError(f"Isolated probe failed: {case} (exit {check.returncode})")
                    print(f"Passed {case}", flush=True)
                return
            result = subprocess.run(
                [executable, TEST, "--exact", "--ignored"], env=env,
                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=60
            )
        finally:
            server.shutdown()
            thread.join()
        if result.returncode or len(server.samples) != 1:
            raise RuntimeError(f"Denial probe failed, exit {result.returncode}, "
                               f"{len(server.samples)} initial requests")
        row = server.samples[0]
        if (row["raw"] != 1 or minds != row["minds"] or project != row["project"]
                or not row["registered"]):
            raise RuntimeError(f"Unexpected prompt composition {row}")
        return row


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--omp", required=True, type=Path, action="append")
    parser.add_argument("--sessions", action="store_true", help="Probe concurrent sessions, reconnect and slot cleanup")
    parser.add_argument("--tokens", action="store_true")
    parser.add_argument("--project", action="store_true", help="Include a fixture AGENTS.md")
    args = parser.parse_args()
    measure = len
    if args.tokens:
        import tiktoken
        enc = tiktoken.get_encoding("o200k_base")
        measure = lambda s: len(enc.encode_ordinary(s))
    executable = build_test()
    for path in args.omp:
        omp = path.resolve(strict=True)
        with tempfile.TemporaryDirectory(prefix="minds-omp-bench-") as home:
            if args.sessions:
                run(executable, omp, Path(home), True, False, measure, sessions=True)
                continue
            for minds in (True, False):
                row = run(executable, omp, Path(home), minds, args.project, measure)
                print(omp, "o200k_base" if args.tokens else "chars", row, flush=True)


if __name__ == "__main__":
    main()
