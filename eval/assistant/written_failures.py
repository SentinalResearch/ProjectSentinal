"""Failure output written by hand in the style of tools that are not installed here.

Not captured from a real run, unlike failures.py; used for training only, never
for a score. The line starting with `>` is the proof, `+` lines are also accepted.
Blocks: command / output / sentence, separated by `==`.
"""

import random
import re

from noise import NAMES, WORDS

BLOCKS = r"""
npm install {w}-{n}
npm error code E404
> npm error 404 Not Found - GET https://registry.npmjs.org/{w}-{n} - Not found
npm error 404
npm error 404  '{w}-{n}@*' is not in this registry.
npm error A complete log of this run can be found in: /home/user/.npm/_logs/2026-0{d}-1{d}T10_0{d}_1{d}_000Z-debug-0.log
== The package {w}-{n} is not in the npm registry.
##
npm run build
> {w}@1.{d}.0 build
%tsc -p . && vite build
%
> src/{n}.ts({k},{d}): error TS2339: Property '{w}' does not exist on type 'Props'.
npm error Lifecycle script `build` failed with error:
npm error code 2
== The property {w} does not exist on type Props in src/{n}.ts.
##
npm ci
npm error code EUSAGE
npm error
> npm error `npm ci` can only install packages when your package.json and package-lock.json are in sync.
+ npm error Missing: {w}-kit@{d}.{d}.0 from lock file
== package.json and package-lock.json are not in sync.
##
vite build
vite v7.{d}.2 building for production...
transforming...
✓ {k} modules transformed.
✗ Build failed in {d}.21s
error during build:
> [vite]: Rollup failed to resolve import "{w}-{n}" from "/home/user/work/src/{n}.tsx".
This is most likely unintended because it can break your application at runtime.
== The import {w}-{n} cannot be found.
##
npx vitest run
 RUN  v4.{d}.0 /home/user/work
 ❯ src/{n}.test.ts (3 tests | 1 failed)
   × {n} > returns the {w}
 FAIL  src/{n}.test.ts > {n} > returns the {w}
> AssertionError: expected {k} to be 7{d} // Object.is equality
 Test Files  1 failed | {d} passed
== The test for {w} got {k} where 7{d} was expected.
##
pip install {w}=={d}.9{d}
> ERROR: Could not find a version that satisfies the requirement {w}=={d}.9{d} (from versions: 0.1, 0.{d})
+ ERROR: No matching distribution found for {w}=={d}.9{d}
== There is no version {d}.9{d} of {w}.
##
pip install {w}
Collecting {w}
  Building wheel for {w} (pyproject.toml): finished with status 'error'
  error: subprocess-exited-with-error
  × Building wheel for {w} (pyproject.toml) did not run successfully.
> fatal error: Python.h: No such file or directory
  ERROR: Failed building wheel for {w}
== The Python header file Python.h is missing.
##
uv sync
Resolved {k} packages in {d}ms
  × No solution found when resolving dependencies:
> ╰─▶ Because {w}=={d}.0 depends on python>=3.13 and your project requires python 3.11, {w}=={d}.0 cannot be used.
== {w} needs a newer Python than the project uses.
##
conda install {w}
Solving environment: failed
> PackagesNotFoundError: The following packages are not available from current channels:
+   - {w}
== The package {w} is not in the current conda channels.
##
sudo apt install {w}{n}
Reading package lists... Done
Building dependency tree... Done
> E: Unable to locate package {w}{n}
== apt cannot find the package {w}{n}.
##
sudo apt upgrade
> E: Could not get lock /var/lib/dpkg/lock-frontend. It is held by process {k}{k} (unattended-upgr)
E: Unable to acquire the dpkg frontend lock, is another process using it?
== Another program, process {k}{k}, is holding the package lock.
##
ssh {n}@{w}-host
> {n}@{w}-host: Permission denied (publickey,password).
== The remote computer refused the login.
##
ssh {w}-host
@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@
> @    WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED!     @
@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@
+ Offending ED25519 key in /home/user/.ssh/known_hosts:{k}
+ Host key verification failed.
== The remote computer's key changed, so ssh refused to connect.
##
scp {w}.tar {n}-host:
> ssh: Could not resolve hostname {n}-host: Name or service not known
scp: Connection closed
== The name {n}-host cannot be found on the network.
##
rsync -a {w}/ host:{w}/
> rsync: [receiver] write failed on "/data/{w}/{n}.bin": No space left on device (28)
rsync error: error in file IO (code 11) at receiver.c(380) [receiver=3.2.7]
== The disk on the receiving side is full.
##
git push origin main
To git@host:{n}/{w}.git
> ! [rejected]        main -> main (fetch first)
+ error: failed to push some refs to 'git@host:{n}/{w}.git'
+ hint: Updates were rejected because the remote contains work that you do not have locally.
== The remote has newer commits that are not here yet.
##
git merge {n}
Auto-merging src/{w}.rs
> CONFLICT (content): Merge conflict in src/{w}.rs
Automatic merge failed; fix conflicts and then commit the result.
== There is a merge conflict in src/{w}.rs.
##
git pull
Updating a{k}..b{k}
> error: Your local changes to the following files would be overwritten by merge:
+ 	src/{w}.py
Please commit your changes or stash them before you merge.
Aborting
== Local changes to src/{w}.py would be overwritten.
##
cargo build
   Compiling {w}-{n} v0.{d}.0 (/home/user/work)
> error[E0277]: the trait bound `{W}: Clone` is not satisfied
  --> src/{n}.rs:{k}:{d}
warning: `{w}-{n}` (lib) generated {d} warnings
error: could not compile `{w}-{n}` (lib) due to 1 previous error; {d} warnings emitted
== The type {W} does not implement Clone.
##
cargo build
    Updating crates.io index
> error: failed to select a version for the requirement `{w} = "^{d}{d}.0"`
candidate versions found which didn't match: 0.{d}.0
location searched: crates.io index
== No version of {w} matches the one asked for.
##
cargo test
running {k} tests
test {w}::adds ... ok
test {w}::{n} ... FAILED
failures:
---- {w}::{n} stdout ----
thread '{w}::{n}' panicked at src/{w}.rs:{k}:9:
> assertion `left == right` failed: {w} differ
  left: {d}
 right: 9{d}
test result: FAILED. {k} passed; 1 failed; 0 ignored
error: test failed, to rerun pass `--lib`
== The test {n} failed because {w} differ: {d} against 9{d}.
##
pytest
============================= test session starts ==============================
collected {k} items
tests/test_{w}.py ..F.....                                              [100%]
=================================== FAILURES ===================================
_________________________________ test_{n} __________________________________
    def test_{n}():
        assert {n}({d}) == {k}
> E       assert {d} == {k}
E        +  where {d} = {n}({d})
+ FAILED tests/test_{w}.py::test_{n} - assert {d} == {k}
========================= 1 failed, 7 passed in 0.{k}s =========================
== The test test_{n} got {d} where {k} was expected.
##
pytest tests/
============================= test session starts ==============================
collected 0 items / 1 error
==================================== ERRORS ====================================
_____________________ ERROR collecting tests/test_{w}.py ______________________
ImportError while importing test module '/home/user/work/tests/test_{w}.py'.
> E   ModuleNotFoundError: No module named '{w}_{n}'
=========================== short test summary info ============================
ERROR tests/test_{w}.py
!!!!!!!!!!!!!!!!!!!! Interrupted: 1 error during collection !!!!!!!!!!!!!!!!!!!!
== The Python module {w}_{n} is not installed.
##
cmake -B build
-- The C compiler identification is GNU 13.{d}.0
-- Detecting C compile features - done
> CMake Error at CMakeLists.txt:{k} (find_package):
+   By not providing "Find{W}.cmake" in CMAKE_MODULE_PATH this project has asked CMake to find a package configuration file provided by "{W}", but CMake did not find one.
-- Configuring incomplete, errors occurred!
== CMake cannot find the package {W}.
##
kubectl get pods -n {w}
> The connection to the server 10.0.{d}.{k}:6443 was refused - did you specify the right host or port?
== The Kubernetes server refused the connection.
##
kubectl apply -f {w}.yaml
> error: error validating "{w}.yaml": error validating data: ValidationError(Deployment.spec): unknown field "{n}" in io.k8s.api.apps.v1.DeploymentSpec
== The file {w}.yaml has an unknown field, {n}.
##
terraform apply
╷
> │ Error: Reference to undeclared resource
│
│   on main.tf line {k}, in resource "aws_instance" "{n}":
+ │ A managed resource "aws_subnet" "{w}" has not been declared in the root module.
╵
== The Terraform file uses the subnet {w}, which is not declared.
##
ansible-playbook {n}.yml
PLAY [all] *********************************************************************
TASK [Gathering Facts] *********************************************************
> fatal: [{w}-{d}]: UNREACHABLE! => {{"changed": false, "msg": "Failed to connect to the host via ssh", "unreachable": true}}
PLAY RECAP *********************************************************************
{w}-{d} : ok=0 changed=0 unreachable=1 failed=0
== The host {w}-{d} could not be reached over ssh.
##
psql -d {w}
> psql: error: connection to server on socket "/var/run/postgresql/.s.PGSQL.5432" failed: FATAL:  database "{w}" does not exist
== The database {w} does not exist.
##
psql -f {n}.sql
SET
BEGIN
> psql:{n}.sql:{k}: ERROR:  duplicate key value violates unique constraint "{w}_pkey"
DETAIL:  Key (id)=({k}) already exists.
ROLLBACK
== A row with id {k} already exists in {w}.
##
gradle assembleDebug
> Task :app:compileDebugKotlin FAILED
> e: file:///home/user/work/app/src/{W}.kt:{k}:{d} Unresolved reference '{n}'.
FAILURE: Build failed with an exception.
BUILD FAILED in {d}s
== {n} is used in {W}.kt but never defined.
##
javac {W}.java
> {W}.java:{k}: error: cannot find symbol
        {n}.run();
        ^
+   symbol:   variable {n}
1 error
== The variable {n} is not defined in {W}.java.
##
java -jar {w}.jar
Starting {w} service
> Exception in thread "main" java.lang.NullPointerException: Cannot invoke "String.length()" because "{n}" is null
	at com.example.{W}.main({W}.java:{k})
== The value {n} was null.
##
java -Xmx{d}g -jar {w}.jar
{k} {w} loaded
> java.lang.OutOfMemoryError: Java heap space
	at java.base/java.util.Arrays.copyOf(Arrays.java:3537)
== Java ran out of heap memory.
##
swift build
Building for debugging...
> /home/user/work/Sources/{W}/{n}.swift:{k}:{d}: error: cannot convert value of type 'String' to expected argument type 'Int'
error: emit-module command failed with exit code 1
== Text was given where a whole number was expected in {n}.swift.
##
vllm serve {n}/{w}-7b
INFO 12-0{d} 10:{k}:01 api_server.py: vLLM API server
> ValueError: The model's max seq len (3{k}68) is larger than the maximum number of tokens that can be stored in KV cache (1{k}20). Try increasing `gpu_memory_utilization` or decreasing `max_model_len` when initializing the engine.
RuntimeError: Engine core initialization failed. See root cause above.
== The model's maximum length does not fit in the GPU memory set aside for it.
##
llama-server -m {w}.gguf
build: 7{k}2 with cc 13.3.0
> gguf_init_from_file: failed to open GGUF file '{w}.gguf' (No such file or directory)
llama_model_load: error loading model: llama_model_loader: failed to load model from {w}.gguf
main: exiting due to model loading error
== The model file {w}.gguf does not exist.
##
hf download {n}/{w}
> huggingface_hub.errors.GatedRepoError: 403 Client Error. Access to model {n}/{w} is restricted and you are not in the authorized list.
== Access to the model {n}/{w} is restricted.
##
hf download {n}/{w}-{k}b
> huggingface_hub.errors.RepositoryNotFoundError: 401 Client Error. Repository Not Found for url: https://huggingface.co/api/models/{n}/{w}-{k}b.
Please make sure you specified the correct `repo_id` and `repo_type`.
== The model {n}/{w}-{k}b was not found.
##
torchrun --nproc_per_node 2 train.py
[rank0]: Loading {w}
[rank1]: Loading {w}
[rank1]: Traceback (most recent call last):
[rank1]:   File "/home/user/work/train.py", line {k}, in <module>
> [rank1]: torch.OutOfMemoryError: CUDA out of memory. Tried to allocate {k}.00 MiB. GPU 1 has a total capacity of 15.46 GiB
E1226 torch/distributed/elastic/multiprocessing/api.py:882] failed (exitcode: 1) local_rank: 1 (pid: {k}{k}) of binary: python
torch.distributed.elastic.multiprocessing.errors.ChildFailedError:
== GPU 1 ran out of memory.
##
accelerate launch {n}.py
> ImportError: Using `load_in_4bit` requires bitsandbytes: `pip install -U bitsandbytes`
subprocess.CalledProcessError: Command '['python', '{n}.py']' returned non-zero exit status 1.
== The package bitsandbytes is needed but not installed.
##
python3 {n}.py
Loading {w}: 100%|██████████| {k}/{k}
> Killed
== The system killed the program.
##
curl -fsS https://{w}.example/{n}
> curl: (22) The requested URL returned error: 404
== The address does not exist on the server.
##
curl -sS https://{w}.example/{n}
> curl: (60) SSL certificate problem: certificate has expired
More details here: https://curl.se/docs/sslcerts.html
== The server's certificate has expired.
##
wget https://{w}-{n}.example/x.zip
--2026-0{d}-1{d} 10:{k}:00--  https://{w}-{n}.example/x.zip
> Resolving {w}-{n}.example... failed: Name or service not known.
+ wget: unable to resolve host address '{w}-{n}.example'
== The name {w}-{n}.example cannot be found.
##
ffmpeg -i {w}.mov {n}.mp4
ffmpeg version 7.{d} Copyright (c) 2000-2025 the FFmpeg developers
+ [mov,mp4,m4a,3gp,3g2,mj2 @ 0x55] moov atom not found
> [in#0 @ 0x55] Error opening input: Invalid data found when processing input
Error opening input file {w}.mov.
== The video file {w}.mov is damaged or incomplete.
##
systemctl start {n}
> Job for {n}.service failed because the control process exited with error code.
See "systemctl status {n}.service" and "journalctl -xeu {n}.service" for details.
== The service {n} failed to start.
##
nginx -t
> nginx: [emerg] unknown directive "{w}" in /etc/nginx/conf.d/{n}.conf:{k}
nginx: configuration file /etc/nginx/nginx.conf test failed
== The nginx file {n}.conf has an unknown directive, {w}.
##
uvicorn {n}:app --port 80{k}
INFO:     Started server process [{k}{k}]
INFO:     Waiting for application startup.
INFO:     Application startup complete.
> ERROR:    [Errno 98] error while attempting to bind on address ('127.0.0.1', 80{k}): address already in use
INFO:     Waiting for application shutdown.
== Port 80{k} is already in use.
##
aws s3 cp {w}.csv s3://{n}-{w}/
> upload failed: ./{w}.csv to s3://{n}-{w}/{w}.csv An error occurred (AccessDenied) when calling the PutObject operation: Access Denied
== The storage bucket {n}-{w} refused the upload.
##
sbatch {n}.sh
> sbatch: error: Batch job submission failed: Requested node configuration is not available
== No node in the cluster matches what the job asked for.
##
R -f {n}.R
> library({w})
> Error in library({w}) : there is no package called '{w}'
Execution halted
== The R package {w} is not installed.
##
composer install
Loading composer repositories with package information
Your requirements could not be resolved to an installable set of packages.
  Problem 1
> - {n}/{w} v{d}.0 requires php ^8.4 -> your php version (8.{d}.1) does not satisfy that requirement.
== The package {n}/{w} needs a different PHP version.
##
clang++ {n}.cpp
In file included from {n}.cpp:1:
> {n}.cpp:{k}:{d}: error: no member named '{w}' in namespace 'std'
{k} | std::{w} x;
1 error generated.
== {w} does not exist in the std namespace.
##
bash deploy.sh
==> building {w}
==> uploading {n}
> deploy: {w} is locked by {n} since 10:{k}, stopping
== {w} is locked by {n}.
##
./{n}.sh
checking {w}... ok
checking disk... ok
> checking licence... expired on 2026-0{d}-1{d}
{n} stopped
== The licence expired on 2026-0{d}-1{d}.
##
just {n}
> error: Justfile does not contain recipe `{n}`
== The Justfile has no recipe called {n}.
##
make {n}
gcc -O2 -c {w}.c -o {w}.o
{w}.c: In function 'main':
> {w}.c:{k}:{d}: error: too few arguments to function '{n}'
{w}.c:3:5: note: declared here
make: *** [Makefile:{d}: {w}.o] Error 1
== The function {n} is called with too few arguments in {w}.c.
"""


def make(index, seed):
    """One filled-in block, shaped like a row from run_failures.py."""
    r = random.Random(f"written-{index}-{seed}")
    values = {"w": r.choice(WORDS), "n": r.choice(NAMES), "k": r.randint(12, 97), "d": r.randint(1, 8)}
    values["W"] = values["w"].title()
    text = BLOCKS.strip("\n").split("\n##\n")[index]
    fill = lambda s: re.sub(r"\{([wnkdW])\}", lambda m: str(values[m[1]]), s).replace("{{", "{").replace("}}", "}")  # noqa: E731
    body, why = fill(text).split("\n== ")
    command, *raw = body.split("\n")
    marks = [i for i, line in enumerate(raw) if line.startswith("> ")]
    proof = marks[-1]  # an earlier `>` line is the tool's own output
    lines = [line[2:] if i == proof or line.startswith("+ ") else ("> " + line[1:] if line.startswith("%") and line[1:] else line.removeprefix("%")) for i, line in enumerate(raw)]
    accept = sorted({proof, *(i for i, line in enumerate(raw) if line.startswith("+ "))})
    return {"family": f"written-{index}", "heldout": False, "seed": seed, "command": command, "code": 1, "lines": lines, "proof": proof, "accept": accept, "why": why}


COUNT = len(BLOCKS.strip("\n").split("\n##\n"))
