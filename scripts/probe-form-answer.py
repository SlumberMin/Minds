"""Drive a real `omp --mode rpc-ui` session and answer one UI request.

Verification helper, not part of the app: it exists to prove that the answer
shape Minds sends is the shape the runtime accepts. Reads the form request,
answers it with the first option, and reports whether the turn then completes.

Usage: python scripts/probe-form-answer.py [--cancel]
"""

import json
import os
import subprocess
import sys
import threading
import time

MODEL = os.environ.get("MINDS_PROBE_MODEL", "cc-switch-open-code-go/deepseek-v4.1-flash")


def main() -> int:
    cancel = "--cancel" in sys.argv
    omp = os.path.join(os.path.expanduser("~"), ".bun", "bin", "omp.exe")
    if not os.path.exists(omp):
        omp = "omp"

    proc = subprocess.Popen(
        [omp, "--mode", "rpc-ui", "--no-title", "--approval-mode", "always-ask", "--model", MODEL],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        text=True,
        encoding="utf-8",
        bufsize=1,
    )

    state = {"answered": False, "completed": False, "form": None}

    def send(payload: dict) -> None:
        proc.stdin.write(json.dumps(payload) + "\n")
        proc.stdin.flush()

    def reader() -> None:
        for line in proc.stdout:
            line = line.strip()
            if not line:
                continue
            try:
                frame = json.loads(line)
            except json.JSONDecodeError:
                continue
            kind = frame.get("type")
            if kind == "extension_ui_request" and frame.get("method") == "form":
                state["form"] = frame
                request_id = frame.get("id")
                if cancel:
                    answer = {"type": "extension_ui_response", "id": request_id, "cancelled": True}
                else:
                    # The data shape Minds submits: control name -> value.
                    answer = {
                        "type": "extension_ui_response",
                        "id": request_id,
                        "data": {"platform": "windows"},
                    }
                print(f"answering form {request_id} with {answer['data'] if not cancel else 'cancel'}")
                send(answer)
                state["answered"] = True
            elif kind == "prompt_result":
                print(f"prompt_result: status={frame.get('status')}")
                state["completed"] = True
            elif kind == "extension_error":
                print(f"extension_error: {frame.get('error')}")

    thread = threading.Thread(target=reader, daemon=True)
    thread.start()

    send(
        {
            "id": "p1",
            "type": "prompt",
            "message": "Call the ask tool once asking which platform to target, offering Windows and macOS. Nothing else.",
        }
    )

    deadline = time.time() + 150
    while time.time() < deadline and not state["completed"]:
        time.sleep(0.5)

    try:
        send({"id": "p2", "type": "abort"})
    except Exception:
        pass
    time.sleep(1)
    proc.terminate()
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()

    print(f"answered={state['answered']} completed={state['completed']}")
    return 0 if state["answered"] and state["completed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
