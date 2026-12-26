"""Programs that really fail, each with a planted mistake.

A family writes files into a throwaway folder and returns
(command, proof regex, sentence, accepted extra regexes). The program is then
run and the proof line is looked up in what it really printed; a run whose
output lacks the proof is dropped. HELDOUT families are never trained on.
"""

import random

from noise import NAMES, WORDS

FAMILIES, HELDOUT = {}, set()


def family(name, tool, heldout=False):
    def add(fn):
        FAMILIES[name] = (tool, fn)
        if heldout:
            HELDOUT.add(name)
        return fn
    return add


def pick(r):
    return r.choice(WORDS), r.choice(NAMES), r.randint(2, 97)


def py(d, r, body, w, n):
    """A Python file, sometimes with the failing line a few calls deep."""
    f = f"{n}.py"
    if r.random() < 0.6:
        inner = "\n".join("    " + line for line in body.splitlines())
        fn = r.choice([f"load_{w}", f"run_{n}", "main", "step"])
        body = f"def {fn}():\n{inner}\n\ndef start():\n    {fn}()\n\nstart()"
    (d / f).write_text(body + "\n")
    return r.choice([f"python3 {f}", f"python3 {f} --{w} {r.randint(1, 64)}", f"python3 -u {f}"])


def python_family(name, build, heldout=False):
    @family("py-" + name, "python3", heldout)
    def make(r, d):
        w, n, k = pick(r)
        code, proof, why, *extra = build(r, w, n, k)
        return py(d, r, code, w, n), proof, why, extra
    return make


python_family("key", lambda r, w, n, k: (f"cfg = {{'{w}': {k}}}\nx = cfg['{n}_{w}']", rf"^KeyError: '{n}_{w}'", f"The key '{n}_{w}' does not exist."))
python_family("module", lambda r, w, n, k: (f"import {w}_{n}_kit", r"^ModuleNotFoundError", f"The Python module '{w}_{n}_kit' is not installed."))
python_family("file", lambda r, w, n, k: (f"open('data/{w}_{k}.csv').read()", r"^FileNotFoundError", f"The file data/{w}_{k}.csv does not exist."))
python_family("value", lambda r, w, n, k: (f"int('{w}')", r"^ValueError", f"'{w}' was given where a whole number was expected."))
python_family("type", lambda r, w, n, k: (f"total = '{w}' + {k}", r"^TypeError", "The code joins text with a number."))
python_family("none", lambda r, w, n, k: (f"{w} = None\n{w}.{n}()", r"^AttributeError", f"The code called {n} on a value that is None."))
python_family("name", lambda r, w, n, k: (f"print({w}_{n})", r"^NameError", f"The name '{w}_{n}' is used but never defined."))
python_family("index", lambda r, w, n, k: (f"{w} = list(range({k}))\n{w}[{k + 5}]", r"^IndexError", "The code read past the end of a list."))
python_family("zero", lambda r, w, n, k: (f"rate = {k} / len([])", r"^ZeroDivisionError", "The code divided by zero."))
python_family("assert", lambda r, w, n, k: (f"assert {k} == {k + 1}, '{w} count does not match'", r"^AssertionError", f"A check failed: {w} count does not match."))
python_family("exit", lambda r, w, n, k: (f"import sys\nsys.exit('{n}: no {w} found in the input folder')", rf"^{n}: no {w} found", f"{n} found no {w} in the input folder."))
python_family("runtime", lambda r, w, n, k: (f"raise RuntimeError('{n} failed for {w} {k}: shape ({k}, 3) expected')", r"^RuntimeError", f"{n} failed for {w} {k} because shape ({k}, 3) was expected."))
python_family("custom", lambda r, w, n, k: (f"class {w.title()}Problem(Exception): pass\nraise {w.title()}Problem('expected {k} {w}, got {k - 1}')", rf"{w.title()}Problem: ", f"It expected {k} {w} but got {k - 1}."))
python_family("chained", lambda r, w, n, k: (f"try:\n    int('{w}')\nexcept ValueError as e:\n    raise RuntimeError('could not parse {w} on row {k}') from e", r"^RuntimeError: could", f"The {w} value on row {k} could not be parsed.", r"^ValueError"))
python_family("json", lambda r, w, n, k: (f"import json\njson.loads('{{\"{w}\": {k},}}')", r"JSONDecodeError", "The JSON text is not valid."))
python_family("syntax", lambda r, w, n, k: (r.choice([f"if {k} > 1\n    print('{w}')", f"{w} = [1, 2", f"def {n}(:\n    pass"]), r"^SyntaxError|SyntaxError:", "The Python file has a syntax error."))
python_family("refused", lambda r, w, n, k: (f"import socket\nsocket.create_connection(('127.0.0.1', {r.randint(2, 900)}), 1)", r"^ConnectionRefusedError", "Nothing was listening on the address it tried to reach."))
python_family("port", lambda r, w, n, k: (f"import socket\na = socket.socket(); a.bind(('127.0.0.1', 0)); a.listen()\nb = socket.socket(); b.bind(a.getsockname())", r"^OSError", "The port is already in use."))
python_family("argparse", lambda r, w, n, k: (f"import argparse\np = argparse.ArgumentParser(prog='{n}')\np.add_argument('--{w}'); p.add_argument('--{n}-dir', required=True)\np.parse_args([])", rf"error: the following", f"The required option --{n}-dir is missing."))
python_family("recursion", lambda r, w, n, k: (f"def f(x): return f(x + 1)\nf({k})", r"^RecursionError", "A function kept calling itself without end."))
python_family("unicode", lambda r, w, n, k: (f"bytes([{r.randint(128, 191)}, {k}]).decode('utf-8')", r"^UnicodeDecodeError", "The data is not valid UTF-8 text."))
python_family("subprocess", lambda r, w, n, k: (f"import subprocess\nsubprocess.run(['false', '{w}'], check=True)", r"CalledProcessError", "A program it started ended with an error."))
python_family("enum", lambda r, w, n, k: (f"modes = ('{w}', '{n}')\nmode = 'fast{k}'\nif mode not in modes: raise ValueError(f'unknown mode {{mode!r}}; choose from {{modes}}')", r"^ValueError", f"The mode 'fast{k}' is not one of the allowed ones."))
python_family("unittest", lambda r, w, n, k: (f"import unittest\nclass T(unittest.TestCase):\n    def test_{w}(self): self.assertEqual({k}, {k + 2})\n    def test_ok(self): pass\nok = unittest.TextTestRunner().run(unittest.defaultTestLoader.loadTestsFromTestCase(T)).wasSuccessful()\nraise SystemExit(0 if ok else 1)", r"^AssertionError", f"The test test_{w} got {k} where {k + 2} was expected.", r"^FAIL:"))
python_family("group", lambda r, w, n, k: (f"raise ExceptionGroup('{n}', [ValueError('bad {w} {k}')])", r"ValueError: bad", f"A bad {w} value, {k}, stopped it.", r"ExceptionGroup:"), heldout=True)
python_family("sqlite", lambda r, w, n, k: (f"import sqlite3\nsqlite3.connect(':memory:').execute('select * from {w}')", r"OperationalError", f"The database has no table named {w}."), heldout=True)
python_family("ssl", lambda r, w, n, k: (f"import tomllib\ntomllib.loads('{w} = ')", r"TOMLDecodeError", "The TOML text is not valid."), heldout=True)


def shell(name, build, heldout=False, tool="bash"):
    @family("sh-" + name, tool, heldout)
    def make(r, d):
        w, n, k = pick(r)
        code, proof, why, *extra = build(r, w, n, k, d)
        if r.random() < 0.5:
            (d / f"{n}.sh").write_text(code + "\n")
            return f"bash {n}.sh", proof, why, extra
        return code, proof, why, extra
    return make


shell("notfound", lambda r, w, n, k, d: (f"{n}{w} --all", r"not found", f"The command {n}{w} is not installed or not on the path."))
shell("missing", lambda r, w, n, k, d: (r.choice(["cat", "cp", "mv", "ls", "head"]) + f" {w}/{n}.txt" + " .", r"No such file", f"{w}/{n}.txt does not exist."))
shell("perm", lambda r, w, n, k, d: (f"touch {n}.sh.x; chmod 000 {n}.sh.x; ./{n}.sh.x", r"[Pp]ermission denied", f"{n}.sh.x may not be run by this user."))
shell("tar", lambda r, w, n, k, d: (f"echo {w} > {w}.tgz; tar xzf {w}.tgz", r"not in gzip format|Unrecognized archive", f"{w}.tgz is not a gzip archive.", r"^tar:"))
shell("unbound", lambda r, w, n, k, d: (f"set -u; echo \"${w.upper()}_DIR/{n}\"", r"unbound variable", f"The variable {w.upper()}_DIR is not set."))
shell("git-repo", lambda r, w, n, k, d: ("GIT_CEILING_DIRECTORIES=\"$PWD/..\" git status", r"^fatal: ", "This folder is not a git repository."), tool="git")
shell("git-ref", lambda r, w, n, k, d: (f"git init -q . 2>/dev/null; git checkout {n}-{w}", r"did not match", f"There is no branch or file named {n}-{w}."), tool="git")
shell("git-remote", lambda r, w, n, k, d: (f"git init -q . 2>/dev/null; git fetch {w}", r"does not appear", f"The git remote '{w}' does not exist.", r"^fatal: "), tool="git")
shell("make-rule", lambda r, w, n, k, d: ((d / "Makefile").write_text(f"all: {w}.o\n\techo ok\n") and "make", r"No rule to make", f"make does not know how to create {w}.o."), tool="make")
shell("make-cmd", lambda r, w, n, k, d: ((d / "Makefile").write_text(f"{n}:\n\t@echo building {w}\n\t@cat {w}.in\n") and f"make {n}", r"No such file", f"{w}.in does not exist.", r"\*\*\*"), tool="make")
shell("gcc-undeclared", lambda r, w, n, k, d: ((d / f"{n}.c").write_text(f"int main(void) {{ return {w}_{k}; }}\n") and f"gcc {n}.c -o {n}", r"error:", f"{w}_{k} is used in {n}.c but never declared."), tool="gcc")
shell("gcc-link", lambda r, w, n, k, d: ((d / f"{n}.c").write_text(f"int {w}(void);\nint main(void) {{ return {w}(); }}\n") and f"gcc {n}.c -o {n}", rf"undefined reference|\"_{w}\"", f"The function {w} is declared but not found when linking."), tool="gcc")
shell("gcc-header", lambda r, w, n, k, d: ((d / f"{n}.c").write_text(f"#include <{w}/{n}.h>\nint main(void) {{ return 0; }}\n") and f"gcc -c {n}.c", r"fatal error|file not found", f"The header {w}/{n}.h cannot be found."), tool="gcc")
shell("segv", lambda r, w, n, k, d: ((d / f"{n}.c").write_text("int main(void) { volatile int *p = 0; return *p; }\n") and f"gcc {n}.c -o {n} && bash -c './{n}; exit $?'", r"[Ss]egmentation fault", "The program crashed by touching memory it may not use."), tool="gcc")
shell("own", lambda r, w, n, k, d: (f"echo '[1/2] {n} ready'; echo '[2/2] {w}: refused, quota of {k} GB is used up'; exit 1", r"refused, quota", f"The quota of {k} GB is used up."))
shell("own2", lambda r, w, n, k, d: (f"echo '{n}: {w} server answered 503, giving up after {k} tries'; exit 3", r"giving up", f"The {w} server answered 503 and it gave up after {k} tries."))
shell("own3", lambda r, w, n, k, d: (f"echo 'licence for {w} expired {k} days ago' >&2; exit 2", r"expired", f"The licence for {w} expired {k} days ago."))
shell("curl", lambda r, w, n, k, d: (f"curl -sS http://127.0.0.1:{r.randint(2, 900)}/{w}", r"curl: ", "The server could not be reached."), tool="curl")
shell("jq", lambda r, w, n, k, d: (f"echo '{{\"{w}\": }}' | jq .", r"jq: |parse error", "The JSON text is not valid."), heldout=True, tool="jq")
shell("awk", lambda r, w, n, k, d: (f"awk 'BEGIN {{ print {w}( }}'", r"syntax error|missing \)", "The awk program has a syntax error."), heldout=True, tool="awk")
shell("perl", lambda r, w, n, k, d: (f"perl -e 'use {w.title()}::{n.title()};'", r"^Can't locate", f"The Perl module {w.title()}::{n.title()} is not installed."), heldout=True, tool="perl")
shell("docker", lambda r, w, n, k, d: (f"docker run --rm --pull never {w}/{n}:{k}", r"No such image|Unable to find", f"The image {w}/{n}:{k} is not on this Machine."), heldout=True, tool="docker")


def compiled(name, tool, ext, build, run, heldout=False):
    @family(name, tool, heldout)
    def make(r, d):
        w, n, k = pick(r)
        code, proof, why, *extra = build(r, w, n, k)
        (d / f"{n}.{ext}").write_text(code + "\n")
        return run.format(f=f"{n}.{ext}", n=n), proof, why, extra
    return make


NODE = "node {f}"
compiled("js-undefined", "node", "js", lambda r, w, n, k: (f"const {w} = undefined;\nconsole.log({w}.{n});", r"^TypeError", f"The code read {n} from a value that is undefined."), NODE)
compiled("js-reference", "node", "js", lambda r, w, n, k: (f"function {n}() {{ return {w}Total + {k}; }}\n{n}();", r"^ReferenceError", f"{w}Total is used but never defined."), NODE)
compiled("js-module", "node", "js", lambda r, w, n, k: (f"require('./{w}/{n}');", r"Error: Cannot find module", f"The module ./{w}/{n} cannot be found."), NODE)
compiled("js-throw", "node", "js", lambda r, w, n, k: (f"async function {n}() {{ throw new Error('{w} timed out after {k} s'); }}\n{n}();", r"Error: .* timed out", f"{w} timed out after {k} s."), NODE)
compiled("js-syntax", "node", "js", lambda r, w, n, k: (f"const {w} = [1, 2;\n", r"^SyntaxError", "The JavaScript file has a syntax error."), NODE)
compiled("js-file", "node", "js", lambda r, w, n, k: (f"require('fs').readFileSync('{w}/{n}.json');", r"Error: ENOENT", f"The file {w}/{n}.json does not exist."), NODE)
RUST = "rustc --edition 2021 {f}"
DETAIL = r"expected .*found|not found in this scope|value used here|borrowed here|value borrowed"
compiled("rs-type", "rustc", "rs", lambda r, w, n, k: (f"fn main() {{ let {w}: String = {k}; println!(\"{{}}\", {w}); }}", r"^error\[E0308", "A number was given where a String was expected.", DETAIL), RUST)
compiled("rs-name", "rustc", "rs", lambda r, w, n, k: (f"fn main() {{ println!(\"{{}}\", {w}_{n}); }}", r"^error\[E0425", f"{w}_{n} is used but never defined.", DETAIL), RUST)
compiled("rs-moved", "rustc", "rs", lambda r, w, n, k: (f"fn main() {{ let {w} = vec![{k}]; let b = {w}; println!(\"{{:?}} {{:?}}\", {w}, b); }}", r"^error\[E0382", f"{w} is used after it was moved.", DETAIL), RUST)
compiled("rs-panic", "rustc", "rs", lambda r, w, n, k: (f"fn main() {{ let r: Result<u8, String> = Err(\"no {w} left\".into()); r.unwrap(); }}", r"called `Result::unwrap", f"The program stopped because there were no {w} left.", r"panicked at"), RUST + " && ./{n}")
compiled("go-type", "go", "go", lambda r, w, n, k: (f"package main\nfunc main() {{ var {w} int = \"{n}\"; _ = {w} }}", r"cannot use", "Text was given where a number was expected."), "go run {f}", True)
compiled("go-panic", "go", "go", lambda r, w, n, k: (f"package main\nfunc main() {{ var m map[string]int; m[\"{w}\"] = {k} }}", r"^panic: ", "The code wrote to a map that was never created."), "go run {f}", True)
compiled("ruby", "ruby", "rb", lambda r, w, n, k: (f"def {n}(x)\n  x.fetch(:{w})\nend\n{n}({{}})", r"key not found", f"The key :{w} does not exist."), "ruby {f}", True)


def torch_family(name, build):
    """Real PyTorch errors; `torchpy` is a wrapper for a Python that has torch."""
    @family("pt-" + name, "torchpy")
    def make(r, d):
        w, n, k = pick(r)
        code, proof, why = build(r, w, n, k)
        py(d, r, "import torch\n" + code, w, n)
        return f"torchpy {n}.py", proof, why, []
    return make


torch_family("oom", lambda r, w, n, k: (f"x = torch.empty({r.randint(40, 900)}, 1024, 1024, 1024, dtype=torch.{r.choice(['uint8', 'float16', 'float32'])}, device='cuda')", r"OutOfMemoryError", "The GPU does not have enough free memory."))
torch_family("shape", lambda r, w, n, k: (f"torch.randn({k}, {k + 1}) @ torch.randn({k + 3}, {k})", r"^RuntimeError", f"Two matrices with sizes {k}x{k + 1} and {k + 3}x{k} cannot be multiplied."))
torch_family("layer", lambda r, w, n, k: (f"torch.nn.Linear({k}, 8)(torch.randn(4, {k + 2}))", r"^RuntimeError", f"The layer expects {k} inputs but got {k + 2}."))
torch_family("add", lambda r, w, n, k: (f"torch.ones({k}) + torch.ones({k + 1})", r"^RuntimeError", f"Tensors of size {k} and {k + 1} cannot be combined."))
torch_family("dtype", lambda r, w, n, k: (f"torch.randn({k}, 4) @ torch.ones(4, 2, dtype=torch.long)", r"^RuntimeError", "Two tensors have different number types."))
torch_family("device", lambda r, w, n, k: (f"torch.ones({k}, device='cuda') + torch.ones({k})[torch.arange({k})].to('cuda:0').cpu()", r"^RuntimeError", "Some tensors are on the GPU and others on the CPU."))
torch_family("ordinal", lambda r, w, n, k: (f"torch.ones({k}, device='cuda:{r.randint(4, 9)}')", r"invalid device ordinal|^RuntimeError|^torch\\.", "The GPU number it asked for does not exist."))
torch_family("target", lambda r, w, n, k: (f"torch.nn.functional.cross_entropy(torch.randn(3, {k}), torch.tensor([0, 1, {k + 4}]))", r"^IndexError", f"The label {k + 4} is out of range."))
torch_family("grad", lambda r, w, n, k: (f"torch.ones({k}).sum().backward()", r"^RuntimeError", "The tensor does not track gradients, so backward cannot run."))
torch_family("state", lambda r, w, n, k: (f"torch.nn.Linear({k}, 2).load_state_dict({{'{w}': torch.ones(1)}})", r"^RuntimeError", "The saved weights do not match the model."))
torch_family("ckpt", lambda r, w, n, k: (f"open('{w}.pt', 'wb').write(b'x' * {k})\ntorch.load('{w}.pt')", r"Error: ", f"The checkpoint file {w}.pt cannot be read."))
torch_family("missing", lambda r, w, n, k: (f"torch.load('runs/{w}/step_{k}.pt')", r"^FileNotFoundError", f"The checkpoint runs/{w}/step_{k}.pt does not exist."))
torch_family("nan", lambda r, w, n, k: (f"loss = torch.tensor(float('nan'))\nif torch.isnan(loss): raise ValueError('loss is nan at step {k * 10}')", r"^ValueError", f"The loss became nan at step {k * 10}."))


def make(name, seed, folder):
    """Write one failure into `folder`; the same name and seed give the same program."""
    return FAMILIES[name][1](random.Random(f"{name}-{seed}"), folder)
