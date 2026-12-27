"""Provider routing through a fixture-only transport, with no network or desktop input."""
import argparse
import json
from pathlib import Path
import tempfile
from urllib.parse import quote

from citation import original, dialog, field, start, SOURCE, FILES, PREFS
from document import workspace, configure, wait_for

DOI = original.CITATION_DOI
PAPER = original.CITATION_METADATA.strip()
QUERY = original.CITATION_SEARCH
DOI_URL = f"https://doi.org/{DOI}"
CROSSREF = f"https://api.crossref.org/works/{DOI}/transform/application/x-bibtex"
SEARCH = ("https://api.crossref.org/works?query.bibliographic=" + quote(QUERY) +
          "&rows=10&select=DOI%2Ctitle%2Cauthor%2Cpublished%2Ccontainer-title")
ZBMATH = "https://api.zbmath.org/v1/document/_structured_search?DOI=" + quote(DOI, safe="") + "&results_per_page=3"
ZB_EXPORT = "https://zbmath.org/bibtex/06383667.bib"
ZB_PAPER = PAPER[:-1].rstrip() + ",\n  zbmath = {6383667}\n}"
PREPRINT = "2401.01234v2"
ARXIV = "https://export.arxiv.org/api/query?id_list=" + PREPRINT + "&max_results=1"
ATOM = (f"<feed><entry><id>http://arxiv.org/abs/{PREPRINT}</id><title>Atom &amp; Unicode α</title>"
        "<author><name>Jane Author</name></author><published>2024-01-22</published></entry></feed>")
SLOW = "10.5555/slow"
WRONG = "10.5555/wrong"


def response(text):
    return {"status": 200, "body": text if isinstance(text, str) else json.dumps(text)}


def routes():
    first = {"DOI": "10.5555/other", "title": ["First paper"], "author": [{"name": "Research Group"}]}
    chosen = {"DOI": DOI, "title": ["A deterministic metadata fixture"],
              "author": [{"given": "Alice", "family": "Example"}], "published": {"date-parts": [[2026]]},
              "container-title": ["Fixture Journal"]}
    return {
        "application/x-bibtex " + DOI_URL: {"status": 302, "redirect": CROSSREF},
        CROSSREF: response(PAPER),
        SEARCH: response({"message": {"items": [first, chosen, first]}}),
        ZBMATH: response({"result": [{"id": 123, "links": []},
                                     {"id": 6383667, "links": [{"type": "doi", "identifier": DOI}]}]}),
        ZB_EXPORT: response(ZB_PAPER),
        ARXIV: response(ATOM),
        "https://doi.org/" + SLOW: {"status": 200, "body": PAPER, "delay": True},
        "https://doi.org/" + WRONG: response(PAPER),
        "https://journals.example.org/article": response("<meta name='citation_doi' content='" + DOI +
                                                        "'><link type='application/x-bibtex' href='/citation.bib'>"),
        "https://journals.example.org/citation.bib": response(PAPER),
        "https://journals.example.org/metadata": response(
            "<meta name='citation_title' content='Notes &amp; corrections'>"
            "<meta name='citation_author' content='García, Alice'><meta name='citation_date' content='2016'>"),
    }


def lookup(s, query, phase="review"):
    field(s, "query", query)
    s.key("enter")
    return dialog(s, phase)


def provider(s, name):
    s.button("citation.source")
    assert s.menu_open("Source")
    s.button("menu.item." + name)
    assert s.post("citation")["fields"]["source"] == name


def check(opts):
    assert b"TTT_CITATION_FIXTURE" in opts.binary.read_bytes(), "Use make fixtures and pass --binary blood/out/ttt-fixtures"
    with tempfile.TemporaryDirectory() as folder:
        route = Path(folder) / "routes.json"
        route.write_text(json.dumps(routes()))
        with workspace("lookup.typ", SOURCE, opts, FILES, PREFS, env={"TTT_CITATION_FIXTURE": str(route)}) as s:
            start(s, True)
            state = lookup(s, DOI)
            assert state["provider"] == "Crossref BibTeX" and state["fields"]["bibtex"] == PAPER, state
            s.key("backspace")
            assert dialog(s, "query")["fields"]["query"] == DOI
            # The publisher now advertises an export for the same DOI.
            route.write_text(json.dumps({**routes(), DOI_URL: response(PAPER)}))
            provider(s, "Publisher")
            ranked = lookup(s, QUERY, "results")
            assert len(ranked["results"]) == 2 and ranked["results"][1]["doi"] == DOI, ranked
            if opts.capture:
                s.snapshot("Publisher search results")
            s.button("citation.paper_link.1")
            assert dialog(s, "results")["notice"].endswith(DOI_URL)
            s.button("citation.paper.1")
            state = dialog(s, "review")
            assert state["provider"] == "Publisher BibTeX" and state["fields"]["bibtex"] == PAPER, state
            s.button("citation.back")
            assert dialog(s, "results")["results"] == ranked["results"]
            provider(s, "zbMATH")
            assert dialog(s, "results")["results"] == ranked["results"]
            s.key("down")
            s.key("enter")
            state = dialog(s, "review")
            assert state["provider"] == "zbMATH BibTeX" and state["fields"]["bibtex"] == ZB_PAPER, state
            print("PASS DOI redirect, unique ranked papers, isolated link, Publisher, back, change source and verified zbMATH")
            s.button("citation.back")
            provider(s, "Automatic")
            state = lookup(s, "arXiv:" + PREPRINT)
            assert state["provider"] == "arXiv metadata" and PREPRINT in state["fields"]["bibtex"]
            s.key("backspace")
            state = lookup(s, "https://journals.example.org/article")
            assert state["provider"] == "Publisher BibTeX" and state["fields"]["bibtex"] == PAPER, state
            s.key("backspace")
            state = lookup(s, "https://journals.example.org/metadata")
            assert state["provider"] == "Publisher metadata" and state["fields"]["key"] == "garcia2016NotesCorrections", state
            print("PASS arXiv Atom fallback, publisher-linked BibTeX and embedded metadata")
            s.key("backspace")
            route.write_text(json.dumps(routes()))
            wrong = lookup(s, WRONG, "query")
            assert "different" in wrong["notice"], wrong
            field(s, "query", SLOW)
            s.key("enter")
            wait_for("cancellable work", lambda: s.focused("Looking up citation"))
            s.key("escape")
            assert "cancelled" in dialog(s, "query")["notice"]
            retry = lookup(s, DOI)
            assert retry["fields"]["bibtex"] == PAPER and retry["provider"] == "Crossref BibTeX"
            s.key("cmd+w")
            assert s.source() == SOURCE and (s.path.parent / "references.bib").read_text() == original.CITATION_EXISTING
            print("PASS wrong DOI rejection, cancellation, retry and no unreviewed writes")


if __name__ == "__main__":
    check(configure(argparse.ArgumentParser()))
