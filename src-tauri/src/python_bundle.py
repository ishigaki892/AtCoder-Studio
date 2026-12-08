# Finds the user's own modules that main.py imports, and embeds them into main.py.
# The design notes are in python_bundle.rs. ASCII only, because this text is passed with -c.
# The user's code is never executed here: only ast, PathFinder.find_spec and compile are used.
import ast
import codecs
import io
import json
import os
import re
import site
import sys
import tokenize
from importlib.machinery import PathFinder, SourceFileLoader
from importlib.util import decode_source

INSTALL = '''def _acd_install(sources):
    import sys
    from importlib.machinery import ModuleSpec

    class Finder:
        def find_spec(self, name, path=None, target=None):
            if name in sources:
                return ModuleSpec(name, self, origin="<%s>" % name, is_package=sources[name][0])

        def create_module(self, spec):
            return None

        def exec_module(self, module):
            name = module.__spec__.name
            module.__file__ = "<%s>" % name
            exec(compile(sources[name][1], module.__file__, "exec", dont_inherit=True), module.__dict__)

    sys.meta_path.insert(0, Finder())


'''


class Failure(Exception):
    pass


def position(status, error, file):
    return {
        "status": status,
        "file": file,
        "kind": type(error).__name__,
        "line": getattr(error, "lineno", None) or 0,
        "column": getattr(error, "offset", None) or 0,
        "message": getattr(error, "msg", None) or str(error),
    }


def exported(tree):
    # the strings of __all__, for "from package import *"
    names = []
    for node in tree.body:
        targets = node.targets if isinstance(node, ast.Assign) else [getattr(node, "target", None)]
        if any(isinstance(t, ast.Name) and t.id == "__all__" for t in targets) and node.value:
            names += [c.value for c in ast.walk(node.value) if isinstance(c, ast.Constant) and isinstance(c.value, str)]
    return names


class Finder:
    def __init__(self, data):
        self.places = [(os.path.abspath(data["dir"]), "")]
        if data["library"]:
            self.places.append((os.path.abspath(data["library"]), data["library_name"] + "/"))
        self.paths = [path for path, _ in self.places]
        self.roots = [os.path.realpath(path) for path in self.paths]
        self.judge = set(data["judge"])
        self.standard = set(sys.stdlib_module_names) | set(sys.builtin_module_names)
        self.limit = data["limit"]
        self.found = {}  # full name -> module, or None when it is not embedded
        self.modules = []
        self.skipped = []
        self.missing = []

    def under(self, path, root):
        root = os.path.normcase(root).rstrip(os.sep) + os.sep
        return os.path.normcase(path).startswith(root)

    def display(self, path):
        for place, prefix in self.places:
            if self.under(path, place):
                return prefix + path[len(place.rstrip(os.sep)) + 1 :].replace(os.sep, "/")
        return os.path.basename(path)

    def skip(self, name, reason, path, importer):
        if not any(item["name"] == name for item in self.skipped):
            file = self.display(path) if path else None
            self.skipped.append({"name": name, "reason": reason, "file": file, "from": importer})

    def find_top(self, name):
        spec = PathFinder.find_spec(name, self.paths)
        if spec is not None and spec.loader is None:
            # As in a real run, a folder without __init__.py loses to a regular module anywhere later on the path
            installed = PathFinder.find_spec(name, sys.path + [site.getusersitepackages()])
            if installed is not None and installed.loader is not None:
                return None
        return spec

    def load(self, name, importer):
        if name in self.found:
            return self.found[name]
        self.found[name] = None
        parent, _, tail = name.rpartition(".")
        if parent:
            owner = self.load(parent, importer)
            if owner is None or owner["paths"] is None:
                return None
            # only the last part: a dotted name would look for the parent in sys.modules
            spec = PathFinder.find_spec(tail, owner["paths"])
        else:
            spec = self.find_top(name)
            if name in self.standard or name in self.judge:
                if spec is not None and name not in sys.builtin_module_names:
                    path = spec.origin or list(spec.submodule_search_locations)[0]
                    self.skip(name, "standard" if name in self.standard else "judge", path, importer)
                return None
            if spec is None:
                self.missing.append({"name": name, "from": importer})
        if spec is None:
            return None
        module = {"name": name, "package": True, "text": "", "path": None, "tree": None, "all": []}
        if spec.loader is None:
            module["paths"] = list(spec.submodule_search_locations)
            module["file"] = self.display(module["paths"][0]) + "/"
        elif not isinstance(spec.loader, SourceFileLoader):
            return self.skip(name, "binary", spec.origin, importer)
        elif not any(self.under(os.path.realpath(spec.origin), root) for root in self.roots):
            return self.skip(name, "outside", spec.origin, importer)
        else:
            module["path"] = spec.origin
            module["file"] = self.display(spec.origin)
            module["package"] = spec.submodule_search_locations is not None
            module["paths"] = list(spec.submodule_search_locations) if module["package"] else None
            self.read(module)
        self.found[name] = module
        self.modules.append(module)
        return module

    def read(self, module):
        file = module["file"]
        try:
            with open(module["path"], "rb") as stream:
                data = stream.read(self.limit + 1)
        except OSError as error:
            raise Failure({"status": "unreadable", "file": file, "message": error.strerror or ""})
        if len(data) > self.limit:
            raise Failure({"status": "too_large", "file": file})
        try:
            text = decode_source(data)
            compile(text, file, "exec", dont_inherit=True)
            module["tree"] = ast.parse(text, file)
        except (SyntaxError, ValueError, LookupError) as error:
            raise Failure(position("module_error", error, file))
        module["text"] = text
        module["all"] = exported(module["tree"])

    def need(self, name, importer):
        module = self.load(name, importer)
        if module is None and self.found.get(name.partition(".")[0]) is not None:
            parts = name.split(".")
            parents = [".".join(parts[:end]) for end in range(1, len(parts) + 1)]
            if not any(item["name"] in parents for item in self.skipped):
                self.skip(name, "missing", None, importer)
        return module

    def scan(self, tree, package, importer):
        # package: None for main.py, "" for a top-level module that is not a package
        for node in ast.walk(tree):
            if isinstance(node, ast.Import):
                for alias in node.names:
                    self.need(alias.name, importer)
            elif isinstance(node, ast.ImportFrom):
                base = node.module
                if node.level:
                    if package is None:
                        self.skip(".", "relative", None, importer)
                        continue
                    parts = package.split(".") if package else []
                    if node.level > len(parts):
                        continue
                    parts = parts[: len(parts) - node.level + 1]
                    base = ".".join(parts + ([node.module] if node.module else []))
                module = self.need(base, importer)
                if module is not None and module["package"]:
                    for alias in node.names:
                        for name in module["all"] if alias.name == "*" else [alias.name]:
                            self.load(base + "." + name, importer)

    def run(self, tree):
        self.scan(tree, None, None)
        for module in self.modules:  # grows while scanning
            if module["tree"] is not None:
                name = module["name"]
                package = name if module["package"] else name.rpartition(".")[0]
                self.scan(module["tree"], package, module["file"])


def leading(tree):
    # how many statements must stay before the embedded part: the docstring and "from __future__"
    body, count = tree.body, 0
    if body and isinstance(body[0], ast.Expr) and isinstance(body[0].value, ast.Constant):
        count = int(isinstance(body[0].value.value, str))
    while count < len(body) and isinstance(body[count], ast.ImportFrom) and body[count].module == "__future__":
        count += 1
    return count


def insertion(lines, count):
    # the place after `count` simple statements: (line, column), both counted from 0
    depth, semicolon = 0, False
    for token in tokenize.generate_tokens(iter(lines).__next__):
        row, column = token.start
        if token.type in (tokenize.COMMENT, tokenize.NL):
            continue
        if count == 0:
            if token.type == tokenize.NEWLINE:
                return row, 0
            return row - 1, column if semicolon else 0
        if token.type == tokenize.NEWLINE:
            count -= 1
            if count == 0:
                return row, 0
        elif token.type == tokenize.OP:
            depth += (token.string in "([{") - (token.string in ")]}")
            if token.string == ";" and depth == 0:
                count -= 1
                semicolon = count == 0


def literal(text, newline):
    # the readable form first; only a form that gives back exactly the same text is used
    for form in ("r'''" + text + "'''", 'r"""' + text + '"""', repr(text), ascii(text)):
        form = form.replace("\n", newline)
        try:
            if ast.literal_eval(ast.parse(form.encode("utf-8"), mode="eval")) == text:
                return form
        except (SyntaxError, ValueError):
            pass
    raise ValueError("cannot write a module as a string")


def embed(source, tree, modules, data):
    mark = chr(0xFEFF) if source.startswith(chr(0xFEFF)) else ""
    source = source[len(mark) :]
    at = source.find("\n")
    newline = "\r\n" if at > 0 and source[at - 1] == "\r" else "\n"
    names = data["separator"].join(m["name"] for m in modules if "." not in m["name"])
    block = [data["begin"].replace("{}", names), "\n", INSTALL, "_acd_install({\n"]
    block = [part.replace("\n", newline) for part in block]
    for module in modules:
        block += ["    # ", module["file"], newline, "    ", repr(module["name"]), ": (", repr(module["package"]), ", "]
        block += [literal(module["text"], newline), "),", newline]
    block += ["})", newline, "del _acd_install", newline, data["end"], newline]
    lines = list(io.StringIO(source, newline=""))
    row, column = insertion([re.sub("\r\n?$", "\n", line) for line in lines], leading(tree))
    before = "".join(lines[:row]) + lines[row][:column]
    after = lines[row][column:] + "".join(lines[row + 1 :])
    result = mark + before + (newline if column else "") + "".join(block) + after
    # read the finished file as Python will, and compare every module with its source
    for node in ast.parse(result.encode("utf-8")).body:
        call = node.value if isinstance(node, ast.Expr) else None
        if isinstance(call, ast.Call) and getattr(call.func, "id", None) == "_acd_install":
            if ast.literal_eval(call.args[0]) == {m["name"]: (m["package"], m["text"]) for m in modules}:
                return result
            break
    raise ValueError("the embedded modules differ from their sources")


def answer(data):
    source, file = data["source"], data["file"]
    raw = source.encode("utf-8")
    if data["mode"] == "check":
        try:
            compile(raw, file, "exec", dont_inherit=True)
        except (SyntaxError, ValueError) as error:
            return position("error", error, file)
        return {"status": "ok"}
    try:
        encoding = tokenize.detect_encoding(io.BytesIO(raw).readline)[0]
        compile(raw, file, "exec", dont_inherit=True)
        tree = ast.parse(raw, file)
    except (SyntaxError, ValueError) as error:
        return position("main_error", error, file)
    finder = Finder(data)
    try:
        finder.run(tree)
    except Failure as failure:
        return failure.args[0]
    modules = finder.modules
    if modules and codecs.lookup(encoding).name not in ("utf-8", "utf-8-sig"):
        return {"status": "encoding", "message": encoding}
    return {
        "status": "ok",
        "source": embed(source, tree, modules, data) if modules else None,
        "modules": [{"name": m["name"], "file": m["file"], "path": m["path"]} for m in modules],
        "skipped": finder.skipped,
        "missing": finder.missing,
    }


# bytes in and ASCII out, so that the language settings of the computer do not matter
sys.stdout.buffer.write(json.dumps(answer(json.loads(sys.stdin.buffer.read().decode("utf-8")))).encode("ascii"))
