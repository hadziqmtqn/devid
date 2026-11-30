"""W1 question 9: do a daemon's children end when the daemon is killed?

    python job_daemon.py <nginx folder> <php-cgi.exe> <pids.json>

Stands in for the daemon: it puts itself in a kill-on-close job before it starts anything, so
every child and grandchild is in the job, then starts nginx (master and worker, on its own
config and port 8091), php-cgi with PHP_FCGI_CHILDREN=2 (a parent and two children, in a job of
their own nested in ours), and a sleeping process. It writes every pid to pids.json and waits to
be killed. The caller kills it with `taskkill /F` and checks that none of those pids remain.
"""

import json
import os
import pathlib
import subprocess
import sys
import time

import psutil

import winjob

NGINX, PHP_CGI, OUT = pathlib.Path(sys.argv[1]), sys.argv[2], sys.argv[3]

job = winjob.kill_on_close_job()
winjob.add_self(job)

prefix = pathlib.Path(os.environ.get("W1_ROOT", r"C:\w1")) / "jobtest"
(prefix / "logs").mkdir(parents=True, exist_ok=True)
(prefix / "temp").mkdir(parents=True, exist_ok=True)
conf = prefix / "nginx.conf"
conf.write_text(
    "worker_processes 1;\n"
    f"error_log {prefix.as_posix()}/logs/error.log;\n"
    f"pid {prefix.as_posix()}/logs/nginx.pid;\n"
    "events { worker_connections 64; }\n"
    "http {\n"
    f"  client_body_temp_path {prefix.as_posix()}/temp/body;\n"
    f"  proxy_temp_path {prefix.as_posix()}/temp/proxy;\n"
    f"  fastcgi_temp_path {prefix.as_posix()}/temp/fastcgi;\n"
    f"  uwsgi_temp_path {prefix.as_posix()}/temp/uwsgi;\n"
    f"  scgi_temp_path {prefix.as_posix()}/temp/scgi;\n"
    f"  access_log {prefix.as_posix()}/logs/access.log;\n"
    "  server { listen 127.0.0.1:8091; return 200 'job'; }\n"
    "}\n",
    encoding="utf-8",
)
quiet = {"stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL, "creationflags": subprocess.CREATE_NO_WINDOW}
started = [
    subprocess.Popen([str(NGINX / "nginx.exe"), "-p", f"{prefix.as_posix()}/", "-c", conf.as_posix()], cwd=NGINX, **quiet),
    subprocess.Popen(
        [PHP_CGI, "-n", "-b", "127.0.0.1:8092"],
        env={**os.environ, "PHP_FCGI_CHILDREN": "2", "PHP_FCGI_MAX_REQUESTS": "0"},
        **quiet,
    ),
    subprocess.Popen([sys.executable, "-c", "import time; time.sleep(600)"], **quiet),
]
time.sleep(3)
pids = sorted(p.pid for p in psutil.Process().children(recursive=True))
with open(OUT, "w", encoding="utf-8") as f:
    json.dump({"daemon": os.getpid(), "children": pids, "in_job": sorted(winjob.job_pids(job))}, f)
while True:
    time.sleep(60)
