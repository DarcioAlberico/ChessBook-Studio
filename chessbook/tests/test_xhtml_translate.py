import pytest

from sigil_chess.core.comment_translate import (
    TranslationIntegrityError,
    TranslationReport,
    TranslationServiceError,
)
from sigil_chess.core.glossary import Rule
from sigil_chess.core.xhtml_translate import (
    chess_token_pattern,
    convert_notation,
    declare_language,
    declared_language,
    has_prose,
    in_source_script,
    parse_xhtml,
    prepare_document,
    script_language,
    serialize,
    took_effect,
    translate_documents,
    verify_markup,
)

DOC = """<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="en" lang="en">
<head>
  <title>Chapter 1 &amp; more</title>
  <style>p { margin: 0 }</style>
</head>
<body>
  <header class="cb-game-header">
    <p class="cb-player cb-white"><span class="cb-elo">2882</span><span class="cb-name">Magnus Carlsen</span></p>
    <p class="cb-annotator">Notes by Anish Giri</p>
  </header>
  <h2 class="cb-chapter-title">The open file</h2>
  <p class="cb-line cb-mainline"><span class="cb-movenum">12.</span><span class="cb-move" data-uci="g1f3">Nf3</span>
    <span class="cb-comment">Better was 12.Nf3!? Kg1 &amp; <i>very</i> strong.</span>
    <span class="cb-move" data-uci="b8c6">Nc6</span></p>
  <p class="cb-comment">After 14...Qxh7+ White wins <em>the exchange</em>, but Black gets play. (D)</p>
  <p>1.e4 e5 2.Nf3 <br/> 0-0</p>
  <figure class="cb-diagram" data-fen="x"><figcaption>Diagram</figcaption></figure>
  <pre>keep   this   as is</pre>
  <div><p>Nested <a href="a.xhtml#p">paragraph</a>.</p> tail text</div>
  <!-- a comment -->
  <h5 class="code" aria-hidden="true"><svg><metadata id="chessbook-snapshot">CBS2_1_2</metadata></svg></h5>
</body>
</html>
"""


def _service(text):
    replacements = [
        ("Chapter 1 & more", "Capítulo 1 & mais"),
        ("The open file", "A coluna aberta"),
        ("Better was", "Melhor era"),
        ("very", "muito"),
        ("strong", "forte"),
        ("After", "Depois de"),
        ("White wins", "as brancas ganham"),
        ("the exchange", "a qualidade"),
        ("but Black gets play", "mas as pretas obtêm jogo"),
        ("Nested", "Aninhado"),
        ("paragraph", "parágrafo"),
        ("tail text", "texto da cauda"),
    ]
    for before, after in replacements:
        text = text.replace(before, after)
    return text


# --------------------------------------------------------------------------
# Parser
# --------------------------------------------------------------------------


def test_parse_and_serialize_round_trip_byte_for_byte():
    assert serialize(parse_xhtml(DOC)) == DOC


def test_parser_tolerates_stray_closing_tags_and_void_elements():
    text = "<p>a</b> b<br>c<img src='x'>d</p>"
    root = parse_xhtml(text)
    assert serialize(root) == text
    paragraph = root.children[0]
    assert paragraph.tag == "p"
    assert [child.tag for child in paragraph.children if hasattr(child, "tag")] == ["br", "img"]


def test_attributes_are_decoded_and_classes_split():
    root = parse_xhtml('<p class="cb-comment  other" title="a &amp; b">x</p>')
    element = root.children[0]
    assert element.classes == {"cb-comment", "other"}
    assert element.attributes["title"] == "a & b"


# --------------------------------------------------------------------------
# Notation
# --------------------------------------------------------------------------


def test_chess_token_pattern_knows_the_source_language():
    russian = chess_token_pattern("ru")
    assert russian.findall("После 14...Фxh7+ Крg1 и 0-0-0! слово Кf3.") == ["14...", "Фxh7+", "Крg1", "0-0-0!", "Кf3"]
    assert russian.findall("Кто-то сказал") == []
    english = chess_token_pattern("en")
    assert english.findall("12.Nf3 Nc6 exd5 e8=Q# ♘f3 $14 [%eval 0.3]") == [
        "12.", "Nf3", "Nc6", "exd5", "e8=Q#", "♘f3", "$14", "[%eval 0.3]",
    ]
    assert english.findall("Sf3 is German") == []


def test_convert_notation_changes_letters_only():
    assert convert_notation("Кf3!?", "ru", "pt") == "Cf3!?"
    assert convert_notation("Крg1", "ru", "pt") == "Rg1"
    assert convert_notation("Фxh7+", "ru", "pt") == "Dxh7+"
    assert convert_notation("e8=Q#", "en", "pt") == "e8=D#"
    assert convert_notation("0-0-0!", "ru", "pt") == "0-0-0!"
    assert convert_notation("exd5", "en", "pt") == "exd5"
    assert convert_notation("12...", "en", "pt") == "12..."
    assert convert_notation("$14", "en", "pt") == "$14"
    # an English letter in a Russian book is a chess-font glyph: untouched
    assert convert_notation("Nf3", "ru", "pt") == "Nf3"
    assert convert_notation("Nf3", "en", "en") == "Nf3"


def test_has_prose_ignores_sentinels_numbers_and_symbols():
    assert has_prose("⟦0⟧ ⟦1⟧ ⟦2⟧") is False
    assert has_prose("1-0 (D) ±") is False
    assert has_prose("⟦0⟧ wins ⟦1⟧") is True
    assert has_prose("слово") is True


# --------------------------------------------------------------------------
# Units and translation
# --------------------------------------------------------------------------


def test_units_cover_prose_and_skip_headers_diagrams_and_code():
    document = prepare_document("c.xhtml", DOC, source="en")
    protected = [unit.protected for unit in document.units if has_prose(unit.protected)]

    assert protected == [
        "Chapter 1 & more",
        "The open file",
        "Better was ⟦0⟧⟦1⟧ ⟦2⟧ & ⟦3⟧very⟦4⟧ strong.",
        "After ⟦0⟧⟦1⟧ White wins ⟦2⟧the exchange⟦3⟧, but Black gets play. (D)",
        "⟦0⟧ tail text",
        "Nested ⟦0⟧paragraph⟦1⟧.",
    ]
    assert not any("Carlsen" in text or "Notes by" in text or "Diagram" in text for text in protected)


def test_translate_documents_rewrites_prose_and_keeps_everything_else():
    document = prepare_document("c.xhtml", DOC, source="en")
    calls = []

    def service(text):
        calls.append(text)
        return _service(text)

    results, report = translate_documents([document], service, source="en", target="pt")
    output = results["c.xhtml"]

    assert report.requests == 1
    assert report.failed == 0
    assert 'xml:lang="pt" lang="pt"' in output
    assert "<title>Capítulo 1 &amp; mais</title>" in output
    assert '<h2 class="cb-chapter-title">A coluna aberta</h2>' in output
    assert (
        '<span class="cb-comment">Melhor era 12.Cf3!? Rg1 &amp; <i>muito</i> forte.</span>'
        in output
    )
    assert "Depois de 14...Dxh7+ as brancas ganham <em>a qualidade</em>, mas as pretas obtêm jogo. (D)" in output
    # moves in cb-move spans are the layout's business, not the translator's
    assert '<span class="cb-move" data-uci="g1f3">Nf3</span>' in output
    # a line without prose is not sent but its notation is converted
    assert "<p>1.e4 e5 2.Cf3 <br/> 0-0</p>" in output
    assert "<pre>keep   this   as is</pre>" in output
    assert "<figcaption>Diagram</figcaption>" in output
    assert "Magnus Carlsen" in output and "Notes by Anish Giri" in output
    assert '<div><p>Aninhado <a href="a.xhtml#p">parágrafo</a>.</p> texto da cauda</div>' in output
    assert "<!-- a comment -->" in output and "CBS2_1_2" in output


def test_without_conversion_untouched_units_are_byte_identical():
    document = prepare_document("c.xhtml", DOC, source="en")
    results, _ = translate_documents([document], lambda text: text, source="en", target="pt", convert_notation=False)
    output = results["c.xhtml"]
    assert "<p>1.e4 e5 2.Nf3 <br/> 0-0</p>" in output
    # identity service: every prose unit "translated" to itself, structure kept
    assert '<span class="cb-comment">Better was 12.Nf3!? Kg1 &amp; <i>very</i> strong.</span>' in output


@pytest.mark.parametrize("marker", [
    '<span epub:type="pagebreak" id="p12" title="12"/>',
    '<a id="p12"/>',
    '<a id="p12"></a>',
])
def test_a_page_marker_does_not_keep_its_paragraph_from_being_translated(marker):
    text = f"<html><body><p>Nested {marker}<i>paragraph</i>.</p></body></html>"
    document = prepare_document("c.xhtml", text, source="en")
    results, report = translate_documents([document], _service, source="en", target="pt")
    assert (report.translated, report.failed) == (1, 0)
    assert f"<p>Aninhado {marker}<i>parágrafo</i>.</p>" in results["c.xhtml"]


@pytest.mark.parametrize("hint", ["<wbr>", "<wbr/>", '<wbr class="x" />', "<wbr></wbr>", "<WBR></WBR >"])
def test_a_line_break_hint_does_not_split_the_word_the_service_sees(hint):
    text = f"<html><body><p>Nested para{hint}graph.</p><p>1.e4 {hint}e5 2.Nf3</p></body></html>"
    document = prepare_document("c.xhtml", text, source="en")
    assert document.units[1].protected == "Nested paragraph."
    results, report = translate_documents([document], _service, source="en", target="pt")
    assert (report.translated, report.failed) == (1, 0)
    # the hint was for the old word; what is not translated keeps it
    assert f"<p>Aninhado parágrafo.</p><p>1.e4 {hint}e5 2.Cf3</p>" in results["c.xhtml"]


def test_an_unclosed_inline_tag_does_not_stop_the_translation():
    document = prepare_document("c.xhtml", "<p>Nested <b>paragraph</p>", source="en")
    results, report = translate_documents([document], _service, source="en", target="pt")
    assert report.failed == 0
    assert results["c.xhtml"] == "<p>Aninhado <b>parágrafo</p>"


def test_identical_units_across_documents_travel_once():
    a = prepare_document("a.xhtml", "<html><body><p>Diagram follows.</p></body></html>", source="en")
    b = prepare_document("b.xhtml", "<html><body><p>Diagram follows.</p><p>Diagram follows.</p></body></html>", source="en")
    calls = []

    def service(text):
        calls.append(text)
        return text.replace("Diagram follows.", "Segue o diagrama.")

    results, report = translate_documents([a, b], service, source="en", target="pt")

    assert len(calls) == 1 and "|||" not in calls[0]
    assert report.total == 1
    assert results["b.xhtml"].count("Segue o diagrama.") == 2


def test_broken_tag_order_fails_the_unit_and_keeps_the_original():
    document = prepare_document("c.xhtml", "<html><body><p>A <i>bold</i> claim <b>here</b>.</p></body></html>", source="en")
    cache = {}

    def service(text):
        # the service swapped the two pairs' closing tags: <i> ... </b> ... <b> ... </i>
        return text.replace("⟦1⟧", "X").replace("⟦3⟧", "⟦1⟧").replace("X", "⟦3⟧")

    results, report = translate_documents([document], service, source="en", target="pt", cache=cache)

    assert report.failed == 1
    assert "interleaved" in report.failures[0].reason
    assert "<p>A <i>bold</i> claim <b>here</b>.</p>" in results["c.xhtml"]
    assert cache == {}


def test_service_failure_leaves_the_unit_untranslated_and_reports():
    document = prepare_document("c.xhtml", "<html><body><p>One.</p><p>Two.</p></body></html>", source="en")
    attempts = []

    def service(text):
        attempts.append(text)
        if len(attempts) == 1:
            raise TranslationServiceError("HTTP 500")
        return text.replace("Two.", "Dois.")

    results, report = translate_documents(
        [document], service, source="en", target="pt", max_batch_chars=0, max_consecutive_failures=5
    )
    assert "<p>One.</p><p>Dois.</p>" in results["c.xhtml"]
    assert report.failed == 1


def test_abort_returns_partial_documents_instead_of_raising():
    document = prepare_document("c.xhtml", "<html><body><p>One.</p><p>Two.</p><p>Three.</p></body></html>", source="en")
    answered = []

    def service(text):
        if not answered:
            answered.append(text)
            return text.replace("One.", "Um.")
        raise TranslationServiceError("down")

    results, report = translate_documents(
        [document], service, source="en", target="pt", max_batch_chars=0, max_consecutive_failures=1
    )
    assert report.aborted is True
    assert "<p>Um.</p><p>Two.</p><p>Three.</p>" in results["c.xhtml"]


def test_glossary_rules_apply_around_the_service():
    document = prepare_document("c.xhtml", "<html><body><p>Play here (D)</p></body></html>", source="en")
    glossary = [Rule("(D)", "", "cleanup", 0, "*"), Rule("aqui", "AQUI", "automatic", 0, "pt")]
    seen = []

    def service(text):
        seen.append(text)
        return text.replace("Play here", "Jogue aqui")

    results, _ = translate_documents([document], service, source="en", target="pt", glossary=glossary)
    assert seen == ["Play here"]
    assert "<p>Jogue AQUI</p>" in results["c.xhtml"]


def test_long_units_are_cut_at_sentences_and_rejoined():
    sentence = "This sentence is long enough to matter. "
    document = prepare_document("c.xhtml", f"<html><body><p>{sentence * 8}</p></body></html>", source="en")
    calls = []

    def service(text):
        calls.append(text)
        return text.replace("This", "Esta")

    results, report = translate_documents([document], service, source="en", target="pt", max_batch_chars=120)
    assert report.requests > 1
    assert results["c.xhtml"].count("Esta sentence") == 8
    assert report.failed == 0


def test_units_outside_the_source_script_are_left_alone():
    assert in_source_script("Черные сдались", "ru") is True
    assert in_source_script("As pretas desistiram", "ru") is False
    assert in_source_script("As pretas desistiram", "en") is True
    assert in_source_script("Τα μαύρα", "el") is True

    document = prepare_document(
        "c.xhtml",
        "<html><body><p>Черные сдались.</p><p>As pretas desistiram.</p></body></html>",
        source="ru",
    )
    calls = []

    def service(text):
        calls.append(text)
        return text.replace("Черные сдались.", "As pretas desistiram.")

    results, report = translate_documents([document], service, source="ru", target="pt")
    assert calls == ["Черные сдались."]
    assert report.skipped == 1
    assert results["c.xhtml"].count("As pretas desistiram.") == 2


def test_failed_units_keep_their_source_untouched_and_language_stays():
    document = prepare_document(
        "c.xhtml",
        '<html lang="en"><body><p>After Nf3 White wins.</p><p>1.e4 e5 2.Nf3</p></body></html>',
        source="en",
    )

    def service(text):
        raise TranslationServiceError("down")

    results, report = translate_documents(
        [document], service, source="en", target="pt", max_batch_chars=0, max_consecutive_failures=1
    )
    output = results["c.xhtml"]
    assert report.aborted is True
    # the failed prose block is byte-identical, notation letters included
    assert "<p>After Nf3 White wins.</p>" in output
    # a bare line of moves still gets its letters converted
    assert "<p>1.e4 e5 2.Cf3</p>" in output
    # nothing was translated, so the document does not claim to be Portuguese
    assert '<html lang="en">' in output


def test_language_is_set_when_something_was_translated():
    document = prepare_document("c.xhtml", '<html lang="en"><body><p>One.</p></body></html>', source="en")
    results, report = translate_documents([document], lambda text: text.replace("One.", "Um."), source="en", target="pt")
    assert '<html lang="pt">' in results["c.xhtml"]
    assert report.translated == 1


@pytest.mark.parametrize("text", [
    "loose <p>open <b>twice <i>x</b> after",
    "<p>a <!-- note --> b</q></p> tail",
    "<p>only",
    "text",
    "",
    "<p a='1' b=2 c>x</p>",
])
def test_damaged_markup_still_comes_back_as_it_was(text):
    assert serialize(parse_xhtml(text)) == text


def test_what_follows_damaged_markup_stays_where_it_stood():
    paragraph = parse_xhtml("<p>a <!-- note --> b</q> tail").children[0]
    assert "".join(serialize(child) for child in paragraph.children) == "a <!-- note --> b</q> tail"


def test_a_regional_language_code_means_its_language():
    assert chess_token_pattern("pt-BR").fullmatch("Cf3")
    assert not chess_token_pattern("fr").fullmatch("Bf3x")
    assert in_source_script("Привет", "ru-RU")
    assert not in_source_script("Hello", "ru-RU")


@pytest.mark.parametrize(("token", "converted"), [
    ("Nf3!?", "Cf3!?"), ("Rxe8+", "Txe8+"), ("e8=Q", "e8=D"),
    ("0-0", "0-0"), ("O-O-O!", "O-O-O!"), ("12.", "12."), ("e4", "e4"),
    ("$14", "$14"), ("[%cal Ge2e4]", "[%cal Ge2e4]"), ("!?", "!?"), ("Zf3", "Zf3"),
])
def test_only_piece_letters_are_converted(token, converted):
    assert convert_notation(token, "en", "pt") == converted
    assert convert_notation(token, "en", "en") == token


def test_tags_have_to_nest_as_they_did():
    kinds = ["open", "open", "close", "close"]
    verify_markup("⟦0⟧a ⟦1⟧b⟦2⟧ c⟦3⟧", kinds)
    for order in ((0, 1, 3, 2), (1, 0, 2, 3), (2, 0, 1, 3), (0, 2, 1, 3), (3, 1, 2, 0)):
        with pytest.raises(TranslationIntegrityError):
            verify_markup(" x ".join(f"⟦{index}⟧" for index in order), kinds)


@pytest.mark.parametrize(("translated", "cached", "aborted", "expected"), [
    (1, 0, False, True), (0, 1, False, True), (0, 0, False, False), (3, 0, True, False),
])
def test_only_a_finished_run_that_translated_counts(translated, cached, aborted, expected):
    report = TranslationReport(total=3, translated=translated, cached=cached, aborted=aborted)
    assert took_effect(report) is expected


def test_the_language_of_a_book_is_read_guessed_and_changed():
    metadata = "<metadata><dc:language>en</dc:language></metadata>"
    assert declared_language(metadata) == "en"
    assert declared_language(declare_language(metadata, "pt")) == "pt"
    assert declare_language("<metadata/>", "pt") is None
    assert script_language(["<p>Белые начинают и выигрывают в три хода</p>"]) == "ru"
    assert script_language(["<p>White wins</p>"]) == ""
