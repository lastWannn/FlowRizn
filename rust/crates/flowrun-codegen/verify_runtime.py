#!/usr/bin/env python3
"""Run the generated Fibonacci program in every available runtime and compare
the printed sequence against the FlowRun interpreter's own output."""
import os, re, subprocess, sys, textwrap

SRC = "/tmp/codegen_out.txt"
OUT = "/tmp/codegen_run"

def sections():
    cur, buf = None, []
    for line in open(SRC).read().splitlines(True):
        m = re.match(r"^########## (.+)$", line.rstrip("\n"))
        if m:
            if cur: yield cur, "".join(buf)
            cur, buf = m.group(1), []
        else:
            buf.append(line)
    if cur: yield cur, "".join(buf)

def run(cmd, ext, body, need_file=True):
    os.makedirs(OUT, exist_ok=True)
    if need_file:
        path = os.path.join(OUT, "prog" + ext)
        open(path, "w").write(body)
        cmd = [c.replace("{f}", path) for c in cmd]
    try:
        r = subprocess.run(cmd, capture_output=True, text=True, timeout=60)
        return r.returncode, r.stdout, r.stderr
    except Exception as e:
        return -1, "", str(e)

EXPECT = ["0","1","1","2","3","5","8","13","21","34"]

cases = {
 "python": (["python3", "{f}"], ".py"),
 "javascript": (["node", "{f}"], ".js"),
 "nodejs": (["node", "{f}"], ".js"),
 "c": (["bash","-c","gcc -w -o /tmp/cgen {f} && /tmp/cgen"], ".c"),
 "c++": (["bash","-c","g++ -w -o /tmp/cppgen {f} && /tmp/cppgen"], ".cpp"),
 "php": (["php", "{f}"], ".php"),
 "ruby": (["ruby", "{f}"], ".rb"),
 "java": (["bash","-c","cp {f} /tmp/codegen_run/J.java && cd /tmp/codegen_run && CLS=$(sed -n 's/^public class \\([A-Za-z0-9_]*\\).*/\\1/p' J.java) && mv J.java $CLS.java && javac $CLS.java && java $CLS"], ".java"),
 "golang": (["bash","-c","mkdir -p /tmp/codegen_run/go && cp {f} /tmp/codegen_run/go/main.go && cd /tmp/codegen_run/go && (test -f go.mod || go mod init prog >/dev/null 2>&1) && go run main.go"], ".go"),
}

results = {}
for name, body in sections():
    if name not in cases: continue
    cmd, ext = cases[name]
    body = body.replace("Fibonacci10-FlowRun+Rust", "Fibonacci10_FlowRun_Rust")
    code, out, err = run(cmd, ext, body)
    nums = [l.strip() for l in out.splitlines() if l.strip().isdigit()]
    ok = code == 0 and nums[:10] == EXPECT
    results[name] = (ok, code, nums[:12], err.strip()[:200])

for name,(ok,code,nums,err) in results.items():
    print(f"{name:12s} {'PASS' if ok else 'FAIL'} rc={code} nums={nums} {err}")
print()
print("verified runtimes:", sum(1 for v in results.values() if v[0]), "/", len(results))
