from collections import Counter

from sigil_chess.core.glossary import SEED_RULES, rules_for
from sigil_chess.core.translation_qa import (
    eval_symbols,
    quality_warnings,
    suspect_terms,
)


def test_no_warnings_for_a_good_translation():
    assert quality_warnings(
        "After Rf6!? White has a check on the file. +/-",
        "Depois de Rf6!? as brancas têm um xeque na coluna. +/-",
        source="en",
        target="pt",
        suggestions=rules_for(SEED_RULES, kind="suggestion", target="pt"),
    ) == []


def test_generic_warnings_empty_equal_braces_and_proportion():
    assert quality_warnings("Text", "") == ["Tradução vazia."]
    assert quality_warnings("", "") == []
    assert quality_warnings("Same text", "same TEXT") == ["Tradução igual ao original."]
    assert "Contém chaves { } que quebram o comentário PGN." in quality_warnings("a", "b {c}")

    long_original = "This is a reasonably long comment about the position. " * 2
    assert quality_warnings(long_original, "curta") == ["Tradução muito curta em relação ao original."]
    assert quality_warnings(long_original, "x" * 400) == ["Tradução muito longa em relação ao original."]
    # short originals do not get proportion warnings
    assert quality_warnings("Diagram", "D") == []


def test_near_identical_needs_both_ratios_and_a_long_original():
    original = "is about equal, Z. Hracek-G. Jones, Porto Carras 2011, and quite drawish."
    changed = original.replace("is about equal", "é quase igual").replace("quite drawish", "bem empatado")
    assert "Tradução quase idêntica ao original." not in quality_warnings(original, changed)

    barely = original.replace("is", "iz")
    assert "Tradução quase idêntica ao original." in quality_warnings(original, barely)


def test_eval_symbols_count_longest_first():
    assert eval_symbols("Rf6!? +/- and ?! ±") == Counter({"!?": 1, "+/-": 1, "?!": 1, "±": 1})
    assert eval_symbols("+/") == Counter()


def test_symbol_and_nag_warnings_compare_multisets():
    warnings = quality_warnings("Rf6!? $1 wins +-", "Rf6 $1 $2 ganha")
    assert "Símbolo de avaliação do original ausente na tradução: !?, +-" in warnings
    assert "NAG na tradução que não está no original: $2" in warnings


def test_replacement_char_and_batch_separator_leaks():
    assert "Contém U+FFFD: bytes perdidos na leitura do arquivo de origem." in quality_warnings("a�b", "ab")
    assert "Contém o separador de lote (|||): sinal de desalinhamento." in quality_warnings("a", "a ||| b")


def test_suspect_terms_need_both_sides_and_a_target():
    assert suspect_terms("a check", "um cheque", target="pt") == [("check", "cheque")]
    assert suspect_terms("checks", "cheques bancários", target="pt") == [("check", "cheque")]
    assert suspect_terms("a bank", "um cheque", target="pt") == []
    assert suspect_terms("a check", "um cheque", target="it") == []
    assert suspect_terms("a check", "um cheque") == []
    # a plural 's' is accepted, a free suffix is not
    assert suspect_terms("temporary", "ritmo", target="pt") == []
    assert suspect_terms("a tempo", "o ritmo", target="pt") == [("tempo", "ritmo")]


def test_untranslated_seed_terms_are_reported_once_per_term():
    warnings = quality_warnings(
        "White plays the rook to the file.",
        "White joga o rook para a file.",
        target="pt",
        suggestions=rules_for(SEED_RULES, kind="suggestion", target="pt"),
    )
    assert warnings == ["Sugestão do glossário: 'White' → 'as brancas', 'rook' → 'torre', 'file' → 'coluna'"]
