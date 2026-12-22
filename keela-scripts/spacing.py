"""Repository code spacing; literals and existing blank lines remain intact."""

import ast
import sys
import tokenize
from io import StringIO
from pathlib import Path


IGNORED = {"target", ".git"}
LINE_LIMIT = 100


def is_block_statement(statement):
    return isinstance(
        statement,
        (
            ast.AsyncFor,
            ast.AsyncFunctionDef,
            ast.AsyncWith,
            ast.ClassDef,
            ast.For,
            ast.FunctionDef,
            ast.If,
            ast.Match,
            ast.Try,
            getattr(ast, "TryStar", ast.Try),
            ast.While,
            ast.With,
        ),
    )


def python_phase(statement):
    if isinstance(statement, ast.Assert):
        return "assert"

    if isinstance(statement, ast.Expr) and isinstance(statement.value, ast.Call):
        function = statement.value.func

        if isinstance(function, ast.Attribute) and function.attr.startswith("assert"):
            return "assert"

    if isinstance(statement, (ast.Assign, ast.AnnAssign)):
        return "setup"

    return "action"


def separates_python(previous, current):
    if is_block_statement(previous) or is_block_statement(current):
        return True

    if any(statement.end_lineno > statement.lineno for statement in (previous, current)):
        return True

    return python_phase(previous) != python_phase(current)


def format_python(source):
    tree = ast.parse(source)
    lines = source.splitlines()
    boundaries = {}

    for number, line in enumerate(lines, 1):
        if len(line) > LINE_LIMIT:
            raise ValueError(f"line {number} exceeds the {LINE_LIMIT}-column limit.")

    def visit(node):
        for value in vars(node).values():
            if isinstance(value, list):
                statements = [item for item in value if isinstance(item, ast.stmt)]
                top_level = isinstance(node, ast.Module)

                for previous, current in zip(statements, statements[1:]):
                    if not separates_python(previous, current):
                        continue

                    definitions = (ast.AsyncFunctionDef, ast.ClassDef, ast.FunctionDef)

                    blank_lines = 2 if top_level and any(
                        isinstance(statement, definitions) for statement in (previous, current)
                    ) else 1

                    after_line = previous.end_lineno or previous.lineno
                    boundaries[after_line] = max(boundaries.get(after_line, 0), blank_lines)

                for item in value:
                    if isinstance(item, ast.AST):
                        visit(item)

            elif isinstance(value, ast.AST):
                visit(value)

    visit(tree)

    for token in tokenize.generate_tokens(StringIO(source).readline):
        if token.type == tokenize.INDENT:
            if "\t" in token.string or len(token.string) % 4:
                raise ValueError("Python indentation must use four spaces per level.")

    for after_line, blank_lines in sorted(boundaries.items(), reverse=True):
        index = after_line
        existing = 0

        while index + existing < len(lines) and not lines[index + existing].strip():
            existing += 1

        if existing < blank_lines:
            lines[index:index] = [""] * (blank_lines - existing)

    return "\n".join(lines).rstrip() + "\n"


def candidates(root, names):
    """The Python files to space: NAMES relative to ROOT, or every one."""

    if names:
        paths = (root / name for name in names)
    else:
        paths = root.rglob("*.py")

    return sorted(
        path
        for path in paths
        if path.suffix == ".py"
        and path.is_file()
        and not any(part in IGNORED for part in path.relative_to(root).parts)
    )


def main():
    root = Path(sys.argv[1])
    check_only = sys.argv[2] == "true"
    status = 0

    paths = candidates(root, sys.argv[3:])

    for path in paths:
        original = path.read_bytes().decode('utf-8')

        try:
            formatted = format_python(original)
        except (SyntaxError, tokenize.TokenError, ValueError) as error:
            print(f"[ERROR] {path.relative_to(root)}: {error}", file=sys.stderr)

            status = 1

            continue

        if formatted == original:
            continue

        if check_only:
            warning = f"[WARN] Code spacing needs formatting: {path.relative_to(root)}"

            print(warning, file=sys.stderr)

            status = 1
        else:
            path.write_bytes(formatted.encode('utf-8'))
            print(f"[FIXED] {path.relative_to(root)}")

    return status


if __name__ == "__main__":
    raise SystemExit(main())
