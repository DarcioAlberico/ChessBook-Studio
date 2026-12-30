"""Runs a replacement function of the user on what a search found.

The request comes in as JSON and the answer goes out as JSON. What the function
prints goes to the other output, where it is in nobody's way.
"""

import json
import re
import sys
import traceback


class Text:
    def __init__(self, text):
        self.text = text
        self.data = text.encode("utf-8")

    def place(self, at):
        """Where a byte is, counted in letters."""
        return len(self.data[:at].decode("utf-8"))


class Match:
    """What was found, as Python's own match has it."""

    pos = 0

    def __init__(self, text, spans, names):
        self._text = text
        self._spans = spans
        self._names = names
        self.string = text.text
        self.endpos = len(text.text)

    def _span(self, group):
        place = self._names.get(group) if isinstance(group, str) else group
        if place is None or not 0 <= place < len(self._spans):
            raise IndexError("no such group")
        return self._spans[place]

    def _one(self, group, default=None):
        span = self._span(group)
        if span is None:
            return default
        return self._text.data[span[0]:span[1]].decode("utf-8")

    def group(self, *groups):
        if len(groups) > 1:
            return tuple(self._one(group) for group in groups)
        return self._one(groups[0] if groups else 0)

    def __getitem__(self, group):
        return self._one(group)

    def groups(self, default=None):
        return tuple(self._one(group, default) for group in range(1, len(self._spans)))

    def groupdict(self, default=None):
        return {name: self._one(name, default) for name in self._names}

    def span(self, group=0):
        span = self._span(group)
        return (-1, -1) if span is None else (self._text.place(span[0]), self._text.place(span[1]))

    def start(self, group=0):
        return self.span(group)[0]

    def end(self, group=0):
        return self.span(group)[1]

    @property
    def lastindex(self):
        there = [place for place, span in enumerate(self._spans) if place and span]
        return there[-1] if there else None

    def expand(self, template):
        signs = {"n": "\n", "r": "\r", "t": "\t", "\\": "\\"}

        def one(found):
            name = found.group(1) or found.group(2)
            if name is None:
                return signs.get(found.group(3), found.group(0))
            return self._one(int(name) if name.isdigit() else name, "")

        return re.sub(r"\\(?:(\d{1,2})|g<(\w+)>|(.))", one, template, flags=re.S)


def why(error):
    """What went wrong, and in which line of the function."""
    said = "%s: %s" % (type(error).__name__, error)
    lines = [at.lineno for at in traceback.extract_tb(error.__traceback__)
             if at.filename == "<string>"]
    return "%s (line %d)" % (said, lines[-1]) if lines else said


def answer(request):
    from functionsearch import FunctionSearch

    name = request["name"]
    search = FunctionSearch(request["metadata"], name, {name: request["code"]})
    if search.replace is None:
        raise NameError("the code has no function called replace")
    files = []
    for file in request["files"]:
        text = Text(file["text"])
        new = []
        for spans in file["found"]:
            search.number += 1
            match = Match(text, spans, request["names"])
            done = search.replace(
                match, search.number, file["path"], search.metadataxml, search.funcData)
            new.append("" if done is None else str(done))
        files.append(new)
    return files


def main():
    request = json.loads(sys.stdin.buffer.read().decode("utf-8"))
    out = sys.stdout
    sys.stdout = sys.stderr
    try:
        reply = {"files": answer(request)}
    except Exception as error:
        reply = {"error": why(error)}
    out.write(json.dumps(reply))
    out.flush()


main()
