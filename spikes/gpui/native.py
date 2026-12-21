"""Run only lab binaries on synthetic inputs, with a per-case timeout."""
import subprocess, sys


kind = sys.argv[1]
binary = {"lab": "target/lab/release/pod-lab", "ref": "target/reference/release/pod-reference"}[kind]
for count in sys.argv[2:]:
    print(kind, count, flush=True)
    job = subprocess.Popen(["/usr/bin/time", "-l", binary, count, "--bench"],
                           stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, start_new_session=True)
    try:
        log, _ = job.communicate(timeout=90)
    except subprocess.TimeoutExpired:
        import os, signal
        os.killpg(job.pid, signal.SIGTERM)
        print("TIMEOUT", flush=True)
        log, _ = job.communicate()
    print(log[:2400], flush=True)
